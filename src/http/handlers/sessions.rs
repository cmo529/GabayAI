use laravel::auth::Auth;
use laravel::db::{self, col, values};
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::actions::audit::AuditEntry;
use crate::http::handlers::dashboard;
use crate::models::{AuditCategory, AuditSeverity, User};

#[laravel::input]
#[validate(anyone)]
pub struct LoginInput {
    #[transform(lowercase)]
    #[validate(required, email)]
    pub email: String,
    #[validate(required)]
    pub password: Password,
    #[serde(default)]
    pub remember: bool,
}

#[laravel::auth::page(login)]
pub async fn create() -> laravel::Result<Page> {
    let has_users = User::query().exists().await?;

    Ok(inertia::render(
        "Auth/Login",
        props! {
            has_users,
        },
    ))
}

pub async fn store(auth: Auth<User>, login: ValidRequest<LoginInput>) -> laravel::Result<Redirect> {
    let limit = Limit::per_minute(5);
    let key = format!("login:{}|{}", login.email.to_lowercase(), login.request().ip());

    rate_limit::check(&key, limit).await??;

    let user = match auth
        .attempt(&login.email, &login.password)
        .remember(login.remember)
        .await
    {
        Ok(user) => user,
        Err(error) => {
            rate_limit::hit(&key, limit).await?;
            let matched = User::first_where(User::email.eq(&login.email)).await.ok().flatten();
            let mut entry = AuditEntry::new(
                "auth.login_failed",
                AuditCategory::Auth,
                format!("Failed login attempt for {}", login.email),
            )
            .severity(AuditSeverity::Warning)
            .actor_email(&login.email)
            .request(login.request())
            .metadata(json!({ "email": login.email }));

            if let Some(target) = matched {
                entry = entry.target("user", target.id, format!("{} ({})", target.name, target.email));
            }
            entry.record().await?;

            return Err(error);
        }
    };

    rate_limit::clear(&key).await?;

    if user.is_suspended() {
        auth.logout().await?;
        AuditEntry::new(
            "auth.login_blocked_suspended",
            AuditCategory::Auth,
            format!("Blocked login for suspended account {}", user.email),
        )
        .severity(AuditSeverity::Warning)
        .actor(&user)
        .target("user", user.id, format!("{} ({})", user.name, user.email))
        .request(login.request())
        .record()
        .await?;

        invalid!(email => "This account has been suspended. Please contact an administrator.");
    }

    let now = laravel::now().timestamp();
    let ip = login.request().ip().to_string();
    db::table("users")
        .filter(col("id").eq(user.id))
        .update(values! {
            last_login_at: now,
            last_login_ip: ip,
            last_active_at: now,
            login_count: user.login_count.saturating_add(1),
        })
        .await?;

    AuditEntry::new("auth.login", AuditCategory::Auth, format!("{} signed in", user.email))
        .severity(AuditSeverity::Info)
        .actor(&user)
        .target("user", user.id, format!("{} ({})", user.name, user.email))
        .request(login.request())
        .metadata(json!({ "remember": login.remember }))
        .record()
        .await?;

    inertia::flash("toast", "Welcome back!")?;

    Ok(Redirect::intended(dashboard::show, ()))
}

pub async fn destroy(auth: Auth<User>, inertia: Inertia, request: Request) -> laravel::Result<Redirect> {
    let current_user = auth.user().await?;
    auth.logout().await?;

    if let Some(user) = current_user {
        AuditEntry::new("auth.logout", AuditCategory::Auth, format!("{} signed out", user.email))
            .severity(AuditSeverity::Info)
            .actor(&user)
            .target("user", user.id, format!("{} ({})", user.name, user.email))
            .request(&request)
            .record()
            .await?;
    }

    inertia.clear_history();
    inertia::flash("toast", "You have been signed out.")?;

    Ok(redirect!(create))
}
