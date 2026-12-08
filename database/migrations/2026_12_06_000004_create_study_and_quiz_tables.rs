use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("flashcards", |table| {
            table.id();
            table.foreign_id("deck_id").constrained().cascade_on_delete();
            table.integer("source_chunk_index").default(0);
            table.text("front");
            table.text("back");
            table.text("hint").nullable();
            table.text("explanation").nullable();
            table.double("ease_factor").default(2.5);
            table.integer("interval_days").default(0);
            table.integer("repetitions").default(0);
            table.timestamp("next_review_at");
            table.timestamp("last_reviewed_at").nullable();
            table.timestamps();

            table.index(["deck_id", "next_review_at"]);
            table.index(["deck_id", "source_chunk_index"]);
        })
        .await?;

    tx.schema()
        .create("quiz_questions", |table| {
            table.id();
            table.foreign_id("deck_id").constrained().cascade_on_delete();
            table.integer("source_chunk_index").default(0);
            table.text("question");
            table.json("options");
            table.small_integer("correct_index");
            table.text("rationale");
            table.timestamps();

            table.index(["deck_id", "source_chunk_index"]);
        })
        .await?;

    tx.schema()
        .create("review_logs", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("deck_id").constrained().cascade_on_delete();
            table
                .foreign_id("flashcard_id")
                .constrained()
                .cascade_on_delete();
            table.string("rating").length(16);
            table.small_integer("rating_score");
            table.double("previous_ease_factor");
            table.double("new_ease_factor");
            table.integer("previous_interval_days");
            table.integer("new_interval_days");
            table.timestamp("reviewed_at");
            table.timestamps();

            table.index(["user_id", "reviewed_at"]);
            table.index(["flashcard_id", "reviewed_at"]);
        })
        .await
}
