use laravel::console::{Console, command};
use laravel::time::{Dates, ToSpan};

use crate::config::HorizonConfig;
use crate::models::{JobRun, QueueSnapshot};

/// Deletes job runs and snapshots older than `HORIZON_KEEP_HOURS`, and returns how many rows went.
pub async fn prune_records() -> laravel::Result<u64> {
    let hours = laravel::config().section::<HorizonConfig>().keep_hours.max(1);
    let before = laravel::now().minus(hours.hours()).timestamp();

    let runs = JobRun::query().filter(JobRun::finished_at.lt(before)).delete().await?;
    let snapshots = QueueSnapshot::query()
        .filter(QueueSnapshot::taken_at.lt(before))
        .delete()
        .await?;

    Ok(runs + snapshots)
}

/// Delete job runs and queue snapshots past their keep.
#[command("horizon:prune")]
pub async fn prune(console: &mut Console) -> laravel::Result<()> {
    console.line(format!("{} row(s) deleted.", prune_records().await?));

    Ok(())
}
