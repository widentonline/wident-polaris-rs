use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("polaris_job_runs", |table| {
            table
                .json("tags")
                .default("[]")
                .comment("What the job is about, such as App\\Models\\Order:42, as its connector tagged it");
            table
                .boolean("silenced")
                .default(false)
                .comment("A run that succeeded of a job polaris.toml silences");
            table.index(["silenced", "finished_at"]);
        })
        .await
}
