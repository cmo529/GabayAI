use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("starred_flashcards", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("flashcard_id")
                .constrained()
                .cascade_on_delete();
            table.timestamps();

            table
                .unique(["user_id", "flashcard_id"])
                .name("starred_flashcards_user_flashcard_unique");
            table.index(["user_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("starred_quiz_questions", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("quiz_question_id")
                .constrained()
                .cascade_on_delete();
            table.timestamps();

            table
                .unique(["user_id", "quiz_question_id"])
                .name("starred_quiz_questions_user_question_unique");
            table.index(["user_id", "created_at"]);
        })
        .await
}
