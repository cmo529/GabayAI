use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("decks", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("title");
            table.text("description").nullable();
            table.string("model_name");
            table.string("status").length(20).default("pending");
            table.integer("total_chunks").default(0);
            table.integer("completed_chunks").default(0);
            table.text("error_message").nullable();
            table.uuid("workflow_run_id").nullable();
            table.timestamps();

            table.index(["user_id", "created_at"]);
            table.index(["user_id", "status"]);
        })
        .await?;

    tx.schema()
        .create("sources", |table| {
            table.id();
            table.foreign_id("deck_id").constrained().cascade_on_delete();
            table.string("kind").length(16);
            table.string("original_filename").nullable();
            table.string("storage_path").nullable();
            table.long_text("raw_text").nullable();
            table.long_text("extracted_text").nullable();
            table.integer("char_count").default(0);
            table.timestamps();

            table.index(["deck_id"]);
        })
        .await
}
