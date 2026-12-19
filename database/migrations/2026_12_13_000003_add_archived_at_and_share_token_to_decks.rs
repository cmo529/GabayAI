use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("decks", |table| {
            table.timestamp("archived_at").nullable();
            table.string("share_token").length(64).nullable().unique();
            table.index(["user_id", "archived_at"]);
        })
        .await
}
