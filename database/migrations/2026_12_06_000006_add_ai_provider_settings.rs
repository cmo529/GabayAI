use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("user_settings", |table| {
            table.string("ai_provider").length(32).default("ollama");
            table.text("google_ai_api_key").nullable();
            table.string("google_ai_default_model").default("gemini-2.5-flash");
        })
        .await?;

    tx.schema()
        .alter("decks", |table| {
            table.string("ai_provider").length(32).default("ollama");
        })
        .await
}
