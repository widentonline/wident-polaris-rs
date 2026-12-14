use laravel::db::Transaction;

/// A job retried from the dashboard runs its attempts again under the same ID: one attempt number
/// can have several runs, so the three columns find a job's runs rather than identify one.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("polaris_job_runs", |table| {
            table.drop_unique(["app", "job_id", "attempt"]);
            table.index(["app", "job_id", "attempt"]);
        })
        .await
}
