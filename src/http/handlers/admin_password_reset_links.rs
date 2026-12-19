use laravel::db::{self, col, values};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str as laravel_str;
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::AuditEntry;
use crate::models::{AuditCategory, AuditSeverity, PasswordResetToken, User, UserPolicy};

#[derive(Serialize)]
pub struct PasswordResetLinkResponse {
    pub user_id: u64,
    pub user_name: String,
    pub user_email: String,
    pub reset_path: String,
    pub reset_url: String,
    pub expires_at: Timestamp,
}

pub async fn store(
    Authenticated(actor): Authenticated<User>,
    target: User,
    request: Request,
) -> laravel::Result<Json<PasswordResetLinkResponse>> {
    actor.authorize(UserPolicy::create_reset_link, &target).await?;

    let raw_token = laravel_str::random(48);
    let token_hash = PasswordResetToken::hash_token(&raw_token);
    let now = laravel::now();
    let now_ts = now.timestamp();
    let expires_at = now.plus(24.hours()).timestamp();

    let record = db::transaction(async |_| {
        db::table("password_reset_tokens")
            .filter(col("user_id").eq(target.id) & col("used_at").is_null())
            .update(values! { used_at: now_ts })
            .await?;

        create!(PasswordResetToken {
            user: &target,
            created_by_user_id: Some(actor.id),
            token_hash: &token_hash,
            expires_at,
        })
        .await
    })
    .await?;

    AuditEntry::new(
        "admin.password_reset_link_created",
        AuditCategory::Admin,
        format!(
            "{} generated a one-time password reset link for {}",
            actor.email, target.email
        ),
    )
    .severity(AuditSeverity::Warning)
    .actor(&actor)
    .target("user", target.id, format!("{} ({})", target.name, target.email))
    .request(&request)
    .metadata(json!({
        "token_id": record.id,
        "expires_at": expires_at,
    }))
    .record()
    .await?;

    let reset_path = format!("/reset-password/{raw_token}");
    let base_url = laravel::config().app.url.trim().trim_end_matches('/').to_owned();
    let reset_url = if base_url.is_empty() {
        reset_path.clone()
    } else {
        format!("{base_url}{reset_path}")
    };

    Ok(Json(PasswordResetLinkResponse {
        user_id: target.id,
        user_name: target.name,
        user_email: target.email,
        reset_path,
        reset_url,
        expires_at,
    }))
}
