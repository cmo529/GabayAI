use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("quiz_session_logs", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("deck_id").constrained().cascade_on_delete();
            table.integer("total_questions");
            table.integer("correct_count");
            table.integer("wrong_count");
            table.small_integer("score_percent");
            table.timestamp("completed_at");
            table.timestamps();

            table.index(["user_id", "deck_id", "completed_at"]);
            table.index(["user_id", "completed_at"]);
        })
        .await
}
