use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("deck_tag", |table| {
            table.foreign_id("deck_id").constrained().cascade_on_delete();
            table.foreign_id("tag_id").constrained().cascade_on_delete();

            table
                .unique(["deck_id", "tag_id"])
                .name("deck_tag_deck_id_tag_id_unique");
            table.index(["tag_id", "deck_id"]);
        })
        .await?;

    tx.query("INSERT INTO deck_tag (deck_id, tag_id) SELECT id, tag_id FROM decks WHERE tag_id IS NOT NULL")
        .statement()
        .await?;

    Ok(())
}
