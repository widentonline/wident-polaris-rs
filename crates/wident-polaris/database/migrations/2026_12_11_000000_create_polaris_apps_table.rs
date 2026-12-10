use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("polaris_apps", |table| {
            table.comment("The applications Polaris manages, as their last deploy registered them");
            table.id();
            table.string("name").length(64).unique();
            table.string("runtime").length(16);
            table.text("dir");
            table.text("command");
            table.text("config");
            table.timestamp("registered_at");
            table.timestamp("deployed_at");
        })
        .await
}
