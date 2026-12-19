use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.timestamp("last_login_at").nullable();
            table.string("last_login_ip").length(45).nullable();
            table.timestamp("last_active_at").nullable();
            table.big_integer("login_count").default(0);
            table.index(["last_login_at"]);
            table.index(["last_active_at"]);
        })
        .await
}
