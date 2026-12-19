use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.timestamp("suspended_at").nullable();
            table.string("suspended_reason").length(255).nullable();
            table.index(["suspended_at"]);
        })
        .await?;

    tx.schema()
        .create("password_reset_tokens", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("created_by_user_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("token_hash").length(64).unique();
            table.timestamp("expires_at").index();
            table.timestamp("used_at").nullable();
            table.timestamps();

            table.index(["user_id", "expires_at"]);
        })
        .await
}
