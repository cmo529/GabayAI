use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tags", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name").length(60);
            table.string("normalized_name").length(60);
            table.timestamps();

            table
                .unique(["user_id", "normalized_name"])
                .name("tags_user_id_normalized_name_unique");
            table.index(["user_id", "name"]);
        })
        .await?;

    tx.schema()
        .alter("decks", |table| {
            table.foreign_id("tag_id").nullable().constrained().null_on_delete();
            table.index(["user_id", "tag_id"]);
        })
        .await
}
