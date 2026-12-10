use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("horizon_job_runs", |table| {
            table.comment("One row per attempt of a queued job, as an application's connector reported it");
            table.id();
            table.string("app").length(64).comment("The application's name in horizon.toml");
            table.string("job_id").length(36).comment("The ID the dispatch returned, shared by every attempt");
            table.string("name").comment("The job's registered name");
            table.string("connection").length(64);
            table.string("queue");
            table.integer("attempt").unsigned();
            table.string("outcome").length(16).comment("succeeded | released | deleted | debounced | missing_models | retrying | failed");
            table.big_integer("duration_ms").unsigned();
            table.text("error").nullable().comment("The error of an attempt that failed the job for good");
            table.timestamp("finished_at");

            table.unique(["app", "job_id", "attempt"]);
            table.index("finished_at");
            table.index(["app", "finished_at"]);
            table.index(["app", "connection", "queue", "finished_at"]);
            table.index(["name", "finished_at"]);
            table.index(["outcome", "finished_at"]);
        })
        .await
}
