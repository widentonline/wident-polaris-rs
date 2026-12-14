use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("polaris_apps", |table| {
            table.string("environment").length(64).nullable();
        })
        .await
}
