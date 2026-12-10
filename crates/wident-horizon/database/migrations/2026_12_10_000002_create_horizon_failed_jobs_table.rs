use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("horizon_failed_jobs", |table| {
            table.comment("A copy of each application's failed jobs, from horizon:sync. The application keeps the originals");
            table.id();
            table.string("app").length(64);
            table.big_integer("failed_id").unsigned().comment("The row's ID in the application's failed jobs");
            table.string("job_id").length(36);
            table.string("name").comment("The job's name, from its payload");
            table.string("connection").length(64);
            table.string("queue");
            table.long_text("payload");
            table.long_text("error");
            table.timestamp("failed_at");

            table.unique(["app", "failed_id"]);
            table.index(["app", "failed_at"]);
            table.index(["job_id"]);
            table.index("failed_at");
        })
        .await
}
