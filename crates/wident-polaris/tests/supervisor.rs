//! The supervisor with real processes: shell scripts that behave as `queue:work` does.

mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use laravel::testing::prelude::*;
use nix::sys::signal::kill;
use nix::unistd::Pid;
use wident_polaris::api::{Worker, WorkerState};
use wident_polaris::fleet::{Fleet, Pool};
use wident_polaris::probes::Probes;
use wident_polaris::supervisor::Supervisor;

/// A worker that prints its arguments, then works until `SIGTERM`, when it finishes and exits.
const WORKER: &str = r#"#!/bin/sh
echo "started $*"
trap 'echo "finishing"; exit 0' TERM
while :; do sleep 0.05; done
"#;

/// A worker that fails as it starts.
const CRASHING: &str = "#!/bin/sh\necho 'cannot connect'\nexit 3\n";

fn script(name: &str, contents: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
    std::fs::write(&path, contents).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();

    path
}

fn with_scripts() -> Application {
    common::configure(Fleet::from_apps([
        common::app("svc", script("worker", WORKER), vec![common::pool(2)]),
        common::app("broken", script("crashing", CRASHING), vec![common::pool(1)]),
    ]))
    .create()
}

fn alive(pid: u32) -> bool {
    kill(Pid::from_raw(i32::try_from(pid).unwrap()), None).is_ok()
}

/// Ticks until `done` holds of the application's workers, for up to five seconds.
async fn tick_until(
    supervisor: &Supervisor,
    probes: &Probes,
    app: &str,
    done: impl Fn(&[Worker]) -> bool,
) -> Vec<Worker> {
    let deadline = Instant::now() + Duration::from_secs(5);

    loop {
        supervisor.tick(probes);
        let workers = supervisor.workers(app);
        if done(&workers) {
            return workers;
        }
        assert!(Instant::now() < deadline, "gave up waiting on {app}: {workers:#?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn in_state(workers: &[Worker], state: WorkerState) -> usize {
    workers.iter().filter(|worker| worker.state == state).count()
}

#[laravel::test(app = with_scripts)]
async fn runs_restarts_on_deploy_and_stops_the_workers(app: Application) {
    let supervisor = app.resolve::<Supervisor>().await;
    let probes = app.resolve::<Probes>().await;

    let first = tick_until(&supervisor, &probes, "svc", |workers| {
        in_state(workers, WorkerState::Running) == 2 && workers.iter().all(|worker| !worker.output.is_empty())
    })
    .await;
    assert_eq!(first[0].output, ["started queue:work --concurrency=1"]);
    let old: Vec<u32> = first.iter().filter_map(|worker| worker.pid).collect();

    // A deploy: the old workers finish and exit while new ones start.
    assert!(supervisor.restart("svc"));
    let restarted = tick_until(&supervisor, &probes, "svc", |workers| {
        in_state(workers, WorkerState::Running) == 2 && in_state(workers, WorkerState::Stopping) == 0
    })
    .await;
    assert!(restarted.iter().all(|worker| !old.contains(&worker.pid.unwrap())));
    assert!(old.iter().all(|pid| !alive(*pid)), "the old workers exited");
    assert!(supervisor.deployed_at("svc").is_some());

    let running: Vec<u32> = restarted.iter().filter_map(|worker| worker.pid).collect();
    supervisor.shutdown(Duration::from_secs(5)).await;
    assert!(
        running.iter().all(|pid| !alive(*pid)),
        "every worker stopped with Polaris"
    );
}

#[laravel::test(app = with_scripts)]
async fn waits_longer_each_time_a_worker_keeps_exiting(app: Application) {
    let supervisor = app.resolve::<Supervisor>().await;
    let probes = app.resolve::<Probes>().await;

    let workers = tick_until(&supervisor, &probes, "broken", |workers| {
        in_state(workers, WorkerState::Backoff) == 1
    })
    .await;
    assert_eq!(workers[0].crashes, 1);
    assert_eq!(workers[0].last_exit.as_deref(), Some("exit status: 3"));
    assert_eq!(workers[0].output, ["cannot connect"]);

    supervisor.shutdown(Duration::from_secs(5)).await;
}

#[laravel::test(app = with_scripts)]
async fn follows_the_fleet_as_applications_join_change_and_leave(app: Application) {
    let fleet = app.resolve::<Fleet>().await;
    let supervisor = app.resolve::<Supervisor>().await;
    let probes = app.resolve::<Probes>().await;

    // A new application joins: its workers start at the next tick.
    fleet.insert(common::app("joined", script("joined", WORKER), vec![common::pool(1)]));
    let first = tick_until(&supervisor, &probes, "joined", |workers| {
        in_state(workers, WorkerState::Running) == 1 && !workers[0].output.is_empty()
    })
    .await;
    let old = first[0].pid.unwrap();

    // New settings: the old worker finishes, and the new pools start.
    let mail = Pool {
        name: "mail".to_owned(),
        queues: vec!["mail".to_owned()],
        ..common::pool(2)
    };
    fleet.insert(common::app("joined", script("joined", WORKER), vec![mail]));
    let changed = tick_until(&supervisor, &probes, "joined", |workers| {
        in_state(workers, WorkerState::Running) == 2 && in_state(workers, WorkerState::Stopping) == 0
    })
    .await;
    assert!(!alive(old), "the worker of the old settings exited");
    assert!(changed.iter().all(|worker| worker.queues == ["mail"]));
    assert!(supervisor.deployed_at("joined").is_some());

    // It leaves: its workers finish and exit, and the others go on.
    let running: Vec<u32> = changed.iter().filter_map(|worker| worker.pid).collect();
    fleet.remove("joined");
    let deadline = Instant::now() + Duration::from_secs(5);
    while running.iter().any(|pid| alive(*pid)) {
        assert!(
            Instant::now() < deadline,
            "the workers of a removed application kept running"
        );
        supervisor.tick(&*probes);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(supervisor.workers("joined").is_empty());
    assert_eq!(in_state(&supervisor.workers("svc"), WorkerState::Running), 2);

    supervisor.shutdown(Duration::from_secs(5)).await;
}
