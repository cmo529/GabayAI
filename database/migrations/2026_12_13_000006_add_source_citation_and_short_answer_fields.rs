use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("flashcards", |table| {
            table.string("source_citation").length(120).nullable();
        })
        .await?;

    tx.schema()
        .alter("quiz_questions", |table| {
            table.string("source_citation").length(120).nullable();
            table.json("accepted_answers").default("[]");
        })
        .await
}
