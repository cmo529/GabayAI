use laravel::db::{self, col, values};

pub async fn revoke_all_for_user(user_id: u64) -> laravel::Result<u64> {
    let session_table = laravel::config().session.table.clone();
    let target_id_i64 = i64::try_from(user_id).unwrap_or(i64::MAX);

    let revoked_count = db::table(session_table.as_str())
        .filter(col("user_id").eq(target_id_i64))
        .delete()
        .await?;

    db::table("users")
        .filter(col("id").eq(user_id))
        .update(values! { remember_token: None::<String> })
        .await?;

    Ok(revoked_count)
}
