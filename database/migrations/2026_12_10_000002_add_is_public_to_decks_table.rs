use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("decks", |table| {
            table.boolean("is_public").default(false);
            table.index(["is_public", "created_at"]);
        })
        .await
}
