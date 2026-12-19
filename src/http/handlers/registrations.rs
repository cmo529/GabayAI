use laravel::auth::Auth;
use laravel::db;
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::audit::AuditEntry;
use crate::http::handlers::dashboard;
use crate::models::{AuditCategory, AuditSeverity, User, UserRole};

#[laravel::input]
#[validate(anyone)]
pub struct RegisterInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    pub email: String,
    #[validate(required, password, confirmed)]
    pub password: Password,
}

pub async fn create() -> laravel::Result<Page> {
    let is_first_user = !User::query().exists().await?;

    Ok(inertia::render(
        "Auth/Register",
        props! {
            is_first_user,
        },
    ))
}

pub async fn store(auth: Auth<User>, form: ValidRequest<RegisterInput>) -> laravel::Result<Redirect> {
    let password = hash::make(&form.password).await?;
    let now = laravel::now().timestamp();
    let ip = form.request().ip().to_string();

    let (user, is_first_user) = db::transaction_with_attempts(5, async |_| {
        let is_first_user = !User::query().exists().await?;
        let role = if is_first_user { UserRole::Admin } else { UserRole::User };

        let user = create!(User {
            name: form.name.trim(),
            email: &form.email,
            role,
            email_verified_at: Some(now),
            last_login_at: Some(now),
            last_login_ip: Some(ip.clone()),
            last_active_at: Some(now),
            login_count: 1,
            password: &password,
        })
        .await?;

        Ok::<_, laravel::Error>((user, is_first_user))
    })
    .await?;

    auth.login(&user).await?;

    AuditEntry::new(
        "auth.register",
        AuditCategory::Auth,
        format!("Registered new {} account ({})", user.role.label(), user.email),
    )
    .severity(AuditSeverity::Info)
    .actor(&user)
    .target("user", user.id, format!("{} ({})", user.name, user.email))
    .request(form.request())
    .metadata(json!({
        "role": user.role,
        "is_first_user": is_first_user,
    }))
    .record()
    .await?;

    let message = if is_first_user {
        "Welcome! Your admin account has been created."
    } else {
        "Account created. Welcome to GabayAI!"
    };
    inertia::flash("toast", message)?;

    Ok(redirect!(dashboard::show))
}
