use laravel::mail::Message;
use laravel::notification;
use laravel::slack;

use super::Recipient;

/// What changed for one application since Polaris last told: problems that began or still last,
/// and problems that are gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub app: String,
    /// Problems that began, or that last past `POLARIS_NOTIFY_REPEAT_MINUTES`.
    pub problems: Vec<String>,
    /// Problems Polaris told of that are gone.
    pub resolved: Vec<String>,
    /// Where the dashboard is.
    pub dashboard: String,
}

impl Alert {
    fn subject(&self) -> String {
        if self.problems.is_empty() {
            format!("[Polaris] {} is back to normal", self.app)
        } else {
            format!("[Polaris] {} needs a look", self.app)
        }
    }

    fn body(&self) -> String {
        let mut lines = Vec::new();
        if !self.problems.is_empty() {
            lines.push(format!("{} needs a look:", self.app));
            lines.extend(self.problems.iter().map(|problem| format!("- {problem}")));
        }
        if !self.resolved.is_empty() {
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push("Gone since the last notice:".to_owned());
            lines.extend(self.resolved.iter().map(|problem| format!("- {problem}")));
        }
        lines.push(String::new());
        lines.push(format!("Dashboard: {}", self.dashboard));

        lines.join("\n")
    }
}

#[notification]
impl Alert {
    fn mail(&self, _recipient: &Recipient) -> Message {
        Message::new().subject(self.subject()).text(self.body())
    }

    fn slack(&self, _recipient: &Recipient) -> slack::Message {
        slack::Message::new(self.subject()).section(slack::Section::new(self.body()))
    }
}
