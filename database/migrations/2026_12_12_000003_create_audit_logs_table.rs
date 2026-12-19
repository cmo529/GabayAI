use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audit_logs", |table| {
            table.id();
            table.foreign_id("actor_id").nullable().references("users").null_on_delete();
            table.string("actor_name").length(120).nullable();
            table.string("actor_email").length(255).nullable();
            table.string("action").length(64).index();
            table.string("category").length(32).index();
            table.string("severity").length(16).default("info").index();
            table.string("target_type").length(64).nullable();
            table.string("target_id").length(64).nullable();
            table.string("target_label").length(255).nullable();
            table.string("summary").length(500);
            table.json("metadata").nullable();
            table.string("ip_address").length(45).nullable();
            table.text("user_agent").nullable();
            table.timestamps();

            table.index(["created_at", "id"]);
            table.index(["actor_id", "created_at"]);
            table.index(["category", "created_at"]);
            table.index(["action", "created_at"]);
            table.index(["target_type", "target_id"]);
        })
        .await
}
