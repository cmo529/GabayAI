use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("scheduler").length(16).default("sm2");
            table.integer("daily_new_limit").nullable();
            table.integer("daily_review_limit").nullable();
        })
        .await?;

    tx.schema()
        .alter("flashcards", |table| {
            table.double("fsrs_stability").default(0.0);
            table.double("fsrs_difficulty").default(0.0);
            table.integer("fsrs_lapses").default(0);
        })
        .await?;

    tx.schema()
        .alter("flashcard_progress", |table| {
            table.double("fsrs_stability").default(0.0);
            table.double("fsrs_difficulty").default(0.0);
            table.integer("fsrs_lapses").default(0);
        })
        .await
}
