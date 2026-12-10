mod prune;
mod snapshot;

use laravel::schedule::{self, Schedule};
use laravel::time::ToSpan;

pub use prune::prune_records;
pub use snapshot::take_snapshots;

/// The package schedules its own upkeep: a snapshot of every watched queue each minute, for the
/// queue charts, and an hourly prune of what is older than `HORIZON_KEEP_HOURS`.
#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule
        .command("horizon:snapshot")
        .every_minute()
        .name("horizon-snapshot")
        .without_overlapping_for(5.minutes());
    schedule
        .command("horizon:prune")
        .hourly()
        .name("horizon-prune")
        .without_overlapping_for(30.minutes());
}
