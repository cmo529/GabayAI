use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("decks", |table| {
            table.string("difficulty").length(24).default("standard");
            table.string("density").length(24).default("normal");
            table.string("output_language").length(60).default("English");
            table.text("custom_instructions").nullable();
        })
        .await
}
