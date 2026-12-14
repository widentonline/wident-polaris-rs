use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use laravel::container::Inject;
use laravel::notification;

use super::{Alert, Recipient};
use crate::config::PolarisConfig;
use crate::fleet::Fleet;
use crate::probes::Probes;
use crate::stats::{self, Problem};
use crate::supervisor::Supervisor;

/// Checks in a row a problem must be seen before Polaris tells of it, so a blip, such as the
/// moment a deploy restarts the workers, stays quiet.
const SEEN_BEFORE_TELLING: u32 = 2;

/// What Polaris remembers of each problem between two checks.
#[derive(Debug, Default)]
pub struct Notifier {
    known: Mutex<HashMap<(String, String), Known>>,
}

#[derive(Debug)]
struct Known {
    text: String,
    seen: u32,
    told_at: Option<Instant>,
}

impl Notifier {
    /// The alerts this check brings, one for each application with something to tell, and what
    /// Polaris now remembers. `repeat` is how long a problem that lasts waits to be told again.
    pub fn review(
        &self,
        problems: Vec<(String, Vec<Problem>)>,
        repeat: Duration,
        now: Instant,
    ) -> Vec<(String, Vec<String>, Vec<String>)> {
        let mut known = self.known.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut alerts: HashMap<String, (Vec<String>, Vec<String>)> = HashMap::new();
        let mut active = Vec::new();

        for (app, problems) in problems {
            for problem in problems.into_iter().filter(|problem| problem.notifies) {
                let key = (app.clone(), problem.key);
                let entry = known.entry(key.clone()).or_insert_with(|| Known {
                    text: problem.text.clone(),
                    seen: 0,
                    told_at: None,
                });
                entry.seen += 1;
                entry.text = problem.text;

                let due = entry.told_at.is_none_or(|told| now.duration_since(told) >= repeat);
                if entry.seen >= SEEN_BEFORE_TELLING && due {
                    entry.told_at = Some(now);
                    alerts.entry(app.clone()).or_default().0.push(entry.text.clone());
                }
                active.push(key);
            }
        }

        known.retain(|key, entry| {
            if active.contains(key) {
                return true;
            }
            if entry.told_at.is_some() {
                alerts.entry(key.0.clone()).or_default().1.push(entry.text.clone());
            }
            false
        });

        let mut alerts: Vec<_> = alerts
            .into_iter()
            .map(|(app, (problems, resolved))| (app, problems, resolved))
            .collect();
        alerts.sort_by(|a, b| a.0.cmp(&b.0));
        alerts
    }
}

/// Once a minute: tells the recipients of what began, lasts or ended since the last check.
pub async fn check(
    fleet: Inject<Fleet>,
    probes: Inject<Probes>,
    supervisor: Inject<Supervisor>,
    notifier: Inject<Notifier>,
) -> laravel::Result<()> {
    notify(&fleet, &probes, &supervisor, &notifier).await
}

/// One check: what [`check`] does each minute.
pub async fn notify(
    fleet: &Fleet,
    probes: &Probes,
    supervisor: &Supervisor,
    notifier: &Notifier,
) -> laravel::Result<()> {
    let config = laravel::config().section::<PolarisConfig>().clone();
    let recipients = Recipient::configured(&config);
    if recipients.is_empty() {
        return Ok(());
    }

    let (_, problems) = stats::fleet_with_problems(fleet, probes, supervisor).await?;
    let repeat = Duration::from_secs(config.notify_repeat_minutes.max(1) * 60);
    let dashboard = config.connect_url();

    for (app, problems, resolved) in notifier.review(problems, repeat, Instant::now()) {
        let alert = Alert {
            app: app.clone(),
            problems,
            resolved,
            dashboard: dashboard.clone(),
        };
        if let Err(error) = notification::to(recipients.as_slice()).send(alert).await {
            tracing::warn!(target: "wident_polaris", %app, %error, "Could not send a notification");
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(key: &str, text: &str) -> Problem {
        Problem {
            key: key.to_owned(),
            text: text.to_owned(),
            notifies: true,
        }
    }

    fn shop(problems: Vec<Problem>) -> Vec<(String, Vec<Problem>)> {
        vec![("shop".to_owned(), problems)]
    }

    #[test]
    fn tells_of_a_problem_that_lasts_again_once_it_is_due_and_once_it_is_gone() {
        let notifier = Notifier::default();
        let hour = Duration::from_secs(3600);
        let start = Instant::now();
        let wait = |text: &str| shop(vec![problem("wait:database:mail", text)]);

        assert!(
            notifier.review(wait("waited 6 minutes"), hour, start).is_empty(),
            "a blip stays quiet"
        );
        assert_eq!(
            notifier.review(wait("waited 7 minutes"), hour, start + Duration::from_secs(60)),
            [("shop".to_owned(), vec!["waited 7 minutes".to_owned()], vec![])]
        );
        assert!(
            notifier
                .review(wait("waited 8 minutes"), hour, start + Duration::from_secs(120))
                .is_empty()
        );
        assert_eq!(
            notifier.review(wait("waited 70 minutes"), hour, start + Duration::from_secs(3700)),
            [("shop".to_owned(), vec!["waited 70 minutes".to_owned()], vec![])],
            "told again an hour on"
        );
        assert_eq!(
            notifier.review(shop(vec![]), hour, start + Duration::from_secs(3760)),
            [("shop".to_owned(), vec![], vec!["waited 70 minutes".to_owned()])]
        );
        assert!(
            notifier
                .review(shop(vec![]), hour, start + Duration::from_secs(3820))
                .is_empty()
        );
    }

    #[test]
    fn keeps_quiet_of_what_it_never_told_and_of_what_does_not_notify() {
        let notifier = Notifier::default();
        let hour = Duration::from_secs(3600);
        let now = Instant::now();
        let errors = Problem {
            notifies: false,
            ..problem("errors", "3 error(s) in the last hour")
        };

        notifier.review(shop(vec![problem("workers", "No worker runs")]), hour, now);
        assert!(
            notifier.review(shop(vec![]), hour, now).is_empty(),
            "gone before it was told: nothing to take back"
        );
        for _ in 0..3 {
            assert!(notifier.review(shop(vec![errors.clone()]), hour, now).is_empty());
        }
    }
}
