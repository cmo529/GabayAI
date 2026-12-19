use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_settings", |table| {
            table.id();
            table.string("scope").length(32).unique().default("global");
            table.string("ai_provider").length(32).default("ollama");
            table.string("ollama_base_url").default("http://localhost:11434");
            table.string("default_model").default("llama3.2");
            table.text("google_ai_api_key").nullable();
            table.string("google_ai_default_model").default("gemini-2.5-flash");
            table.timestamps();
        })
        .await?;

    tx.query(
        "INSERT INTO ai_settings (scope, ai_provider, ollama_base_url, default_model, google_ai_api_key, google_ai_default_model, created_at, updated_at) \
         SELECT 'global', us.ai_provider, us.ollama_base_url, us.default_model, us.google_ai_api_key, us.google_ai_default_model, us.created_at, us.updated_at \
         FROM user_settings us \
         LEFT JOIN users u ON u.id = us.user_id \
         ORDER BY CASE WHEN u.role = 'admin' THEN 0 ELSE 1 END ASC, us.updated_at DESC, us.id DESC \
         LIMIT 1",
    )
    .statement()
    .await?;

    tx.schema().drop_if_exists("user_settings").await
}
