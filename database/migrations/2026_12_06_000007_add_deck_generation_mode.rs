use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("decks", |table| {
            table.string("generation_mode").length(32).default("both");
        })
        .await
}
