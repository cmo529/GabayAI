use laravel::db;
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::{audit::AuditEntry, user_sessions};
use crate::http::handlers::sessions;
use crate::models::{AuditCategory, AuditSeverity, PasswordResetToken, User};

#[laravel::input]
#[validate(anyone)]
pub struct ResetPasswordInput {
    #[validate(required)]
    pub token: String,
    #[validate(required, password, confirmed)]
    pub password: Password,
}

pub async fn create(Params(token): Params<String>) -> laravel::Result<Page> {
    let trimmed = token.trim().to_owned();
    let now = laravel::now().timestamp();
    let token_hash = PasswordResetToken::hash_token(&trimmed);

    let record = if trimmed.is_empty() {
        None
    } else {
        PasswordResetToken::query()
            .filter(PasswordResetToken::token_hash.eq(&token_hash))
            .with(PasswordResetToken::user)
            .first()
            .await?
    };

    let mut valid = false;
    let mut email: Option<String> = None;
    let mut expires_at = None;
    let mut invalid_reason = Some("This password reset link is invalid or has expired.".to_owned());

    if let Some(token_row) = record {
        let user_opt = token_row.user.try_loaded();
        if token_row.used_at.is_some() {
            invalid_reason = Some("This password reset link has already been used.".to_owned());
        } else if token_row.expires_at <= now {
            invalid_reason =
                Some("This password reset link has expired. Ask an administrator for a new one.".to_owned());
        } else if let Some(target_user) = user_opt {
            if target_user.is_suspended() {
                invalid_reason = Some("This account has been suspended. Please contact an administrator.".to_owned());
            } else {
                valid = true;
                email = Some(target_user.email.clone());
                expires_at = Some(token_row.expires_at);
                invalid_reason = None;
            }
        }
    }

    Ok(inertia::render(
        "Auth/ResetPassword",
        props! {
            valid,
            token => trimmed,
            email,
            expires_at,
            invalid_reason,
        },
    ))
}

pub async fn store(input: ValidRequest<ResetPasswordInput>) -> laravel::Result<Redirect> {
    let token_hash = PasswordResetToken::hash_token(&input.token);
    let now = laravel::now().timestamp();
    let password_hash = hash::make(&input.password).await?;

    let target_user = db::transaction(async |_| {
        let Some(mut token_row) = PasswordResetToken::query()
            .filter(
                PasswordResetToken::token_hash.eq(&token_hash)
                    & PasswordResetToken::used_at.is_null()
                    & PasswordResetToken::expires_at.gt(now),
            )
            .first()
            .await?
        else {
            return Ok::<Option<User>, laravel::Error>(None);
        };

        let Some(mut target) = User::find(token_row.user_id).await? else {
            return Ok(None);
        };

        if target.is_suspended() {
            return Ok(None);
        }

        update!(target {
            password: password_hash,
        })
        .await?;

        update!(token_row { used_at: Some(now) }).await?;

        user_sessions::revoke_all_for_user(target.id).await?;

        Ok(Some(target))
    })
    .await?;

    let Some(target) = target_user else {
        invalid!(token => "This password reset link is invalid or has expired.");
    };

    AuditEntry::new(
        "auth.password_reset_completed",
        AuditCategory::Auth,
        format!("{} completed a one-time password reset", target.email),
    )
    .severity(AuditSeverity::Warning)
    .actor(&target)
    .target("user", target.id, format!("{} ({})", target.name, target.email))
    .request(input.request())
    .record()
    .await?;

    inertia::flash("toast", "Your password has been reset. You can now sign in.")?;

    Ok(redirect!(sessions::create))
}
