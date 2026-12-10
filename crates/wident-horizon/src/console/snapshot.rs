use laravel::console::{Console, command};
use laravel::model::create;

use crate::config::HorizonConfig;
use crate::models::QueueSnapshot;
use crate::queues;

/// Writes the sizes of every watched queue whose driver can count its jobs, and returns how many.
pub async fn take_snapshots() -> laravel::Result<u64> {
    let taken_at = laravel::now().timestamp();
    let mut taken = 0;

    for watched in queues::watched().await? {
        let Some(sizes) = queues::sizes(&watched).await else {
            continue;
        };

        create!(QueueSnapshot {
            connection: &watched.connection,
            queue: &watched.queue,
            pending: sizes.pending,
            delayed: sizes.delayed,
            reserved: sizes.reserved,
            wait_seconds: sizes.wait_seconds,
            taken_at,
        })
        .await?;
        taken += 1;
    }

    Ok(taken)
}

/// Record the sizes of the watched queues for the dashboard's charts.
#[command("horizon:snapshot")]
pub async fn snapshot(console: &mut Console) -> laravel::Result<()> {
    if !laravel::config().section::<HorizonConfig>().enabled {
        console.info("Horizon is switched off.");
        return Ok(());
    }

    console.line(format!("{} queue(s) recorded.", take_snapshots().await?));

    Ok(())
}
