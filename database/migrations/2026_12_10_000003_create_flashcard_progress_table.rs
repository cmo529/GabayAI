use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("flashcard_progress", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("deck_id").constrained().cascade_on_delete();
            table.foreign_id("flashcard_id").constrained().cascade_on_delete();
            table.double("ease_factor").default(2.5);
            table.integer("interval_days").default(0);
            table.integer("repetitions").default(0);
            table.timestamp("next_review_at");
            table.timestamp("last_reviewed_at").nullable();
            table.timestamps();

            table
                .unique(["user_id", "flashcard_id"])
                .name("flashcard_progress_user_flashcard_unique");
            table.index(["user_id", "deck_id", "next_review_at"]);
        })
        .await
}
