use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("horizon_queue_snapshots", |table| {
            table.comment("A queue's sizes at one moment, from the probe Horizon runs each minute");
            table.id();
            table.string("app").length(64);
            table.string("connection").length(64);
            table.string("queue");
            table.big_integer("pending").unsigned();
            table.big_integer("delayed").unsigned();
            table.big_integer("reserved").unsigned();
            table.big_integer("wait_seconds").unsigned().nullable().comment("How long the oldest pending job had waited");
            table.timestamp("taken_at");

            table.index(["app", "connection", "queue", "taken_at"]);
            table.index("taken_at");
        })
        .await
}
