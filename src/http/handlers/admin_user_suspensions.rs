use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::actions::{audit::AuditEntry, user_sessions};
use crate::models::{AuditCategory, AuditSeverity, User, UserPolicy, UserRole};

#[laravel::input]
#[validate(authenticated)]
pub struct SuspendUserInput {
    #[validate(max_length(255))]
    pub reason: Option<String>,
}

pub async fn store(
    Authenticated(actor): Authenticated<User>,
    mut target: User,
    input: ValidRequest<SuspendUserInput>,
) -> laravel::Result<Redirect> {
    actor.authorize(UserPolicy::suspend, &target).await?;

    if target.role == UserRole::Admin
        && !User::query()
            .filter(User::role.eq(UserRole::Admin) & User::id.ne(target.id) & User::suspended_at.is_null())
            .exists()
            .await?
    {
        invalid!(reason => "At least one active administrator account must remain.");
    }

    let reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let now = laravel::now().timestamp();

    update!(target {
        suspended_at: Some(now),
        suspended_reason: reason.clone(),
    })
    .await?;

    let revoked_sessions = user_sessions::revoke_all_for_user(target.id).await?;

    AuditEntry::new(
        "admin.user_suspended",
        AuditCategory::Admin,
        format!("{} suspended {}", actor.email, target.email),
    )
    .severity(AuditSeverity::Critical)
    .actor(&actor)
    .target("user", target.id, format!("{} ({})", target.name, target.email))
    .request(input.request())
    .metadata(json!({
        "reason": reason,
        "revoked_sessions": revoked_sessions,
    }))
    .record()
    .await?;

    inertia::flash(
        "toast",
        format!("Suspended {} and ended their active sessions.", target.name),
    )?;

    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(actor): Authenticated<User>,
    mut target: User,
    request: Request,
) -> laravel::Result<Redirect> {
    actor.authorize(UserPolicy::suspend, &target).await?;

    if target.is_suspended() {
        update!(target {
            suspended_at: None::<laravel::time::Timestamp>,
            suspended_reason: None::<String>,
        })
        .await?;

        AuditEntry::new(
            "admin.user_unsuspended",
            AuditCategory::Admin,
            format!("{} unsuspended {}", actor.email, target.email),
        )
        .severity(AuditSeverity::Warning)
        .actor(&actor)
        .target("user", target.id, format!("{} ({})", target.name, target.email))
        .request(&request)
        .record()
        .await?;
    }

    inertia::flash("toast", format!("Restored access for {}.", target.name))?;

    Ok(Redirect::back())
}
