use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("deck_bookmarks", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("deck_id").constrained().cascade_on_delete();
            table.timestamps();

            table
                .unique(["user_id", "deck_id"])
                .name("deck_bookmarks_user_deck_unique");
            table.index(["user_id", "created_at"]);
        })
        .await
}
