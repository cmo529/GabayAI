use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::actions::audit::AuditEntry;
use crate::models::{AuditCategory, AuditSeverity, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePasswordInput {
    #[validate(required, current_password)]
    pub current_password: Password,
    #[validate(required, password, confirmed)]
    pub password: Password,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    auth: Auth<User>,
    input: ValidRequest<UpdatePasswordInput>,
) -> laravel::Result<Redirect> {
    auth.update_password(&input.password).await?;

    AuditEntry::new(
        "account.password_updated",
        AuditCategory::Account,
        format!("{} updated their password", user.email),
    )
    .severity(AuditSeverity::Warning)
    .actor(&user)
    .target("user", user.id, format!("{} ({})", user.name, user.email))
    .request(input.request())
    .record()
    .await?;

    inertia::flash("toast", "Password updated. Other devices have been signed out.")?;

    Ok(Redirect::back())
}
