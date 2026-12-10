use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("polaris_api_tokens", |table| {
            table.comment("The tokens the desktop app signs in with, made with token:create. Only their SHA-256 is kept");
            table.id();
            table.string("name");
            table.string("token_hash").length(64).unique();
            table.timestamp("last_used_at").nullable();
            table.timestamps();
        })
        .await
}
