use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("horizon_batches", |table| {
            table.comment("A copy of each application's recent job batches, from horizon:sync");
            table.id();
            table.string("app").length(64);
            table.string("batch_id").length(36);
            table.string("name").nullable();
            table.big_integer("total_jobs").unsigned();
            table.big_integer("pending_jobs").unsigned();
            table.big_integer("failed_jobs").unsigned();
            table.timestamp("created_at");
            table.timestamp("cancelled_at").nullable();
            table.timestamp("finished_at").nullable();

            table.unique(["app", "batch_id"]);
            table.index(["app", "created_at"]);
            table.index("created_at");
        })
        .await
}
