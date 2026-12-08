use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("quiz_questions", |table| {
            table.string("question_type").length(32).default("single_choice");
            table.json("correct_indices").default("[]");
            table.json("matching_pairs").default("[]");
        })
        .await?;

    tx.query(
        "UPDATE quiz_questions SET correct_indices = '[' || correct_index || ']' \
         WHERE question_type = 'single_choice' AND correct_indices = '[]'",
    )
    .statement()
    .await?;

    Ok(())
}
