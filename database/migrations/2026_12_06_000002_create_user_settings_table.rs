use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("user_settings", |table| {
            table.id();
            table
                .foreign_id("user_id")
                .unique()
                .constrained()
                .cascade_on_delete();
            table.string("ollama_base_url").default("http://localhost:11434");
            table.string("default_model").default("llama3.2");
            table.timestamps();
        })
        .await
}
