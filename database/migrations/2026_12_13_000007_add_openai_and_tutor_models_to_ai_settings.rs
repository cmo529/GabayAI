use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("ai_settings", |table| {
            table.string("ollama_tutor_model").default("");
            table.string("google_ai_tutor_model").default("");
            table.string("openai_base_url").default("https://api.openai.com/v1");
            table.text("openai_api_key").nullable();
            table.string("openai_default_model").default("gpt-4o-mini");
            table.string("openai_tutor_model").default("");
        })
        .await
}
