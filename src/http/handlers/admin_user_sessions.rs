use laravel::inertia;
use laravel::prelude::*;
use serde_json::json;

use crate::actions::{audit::AuditEntry, user_sessions};
use crate::models::{AuditCategory, AuditSeverity, User, UserPolicy};

pub async fn destroy(
    Authenticated(actor): Authenticated<User>,
    target: User,
    request: Request,
) -> laravel::Result<Redirect> {
    actor.authorize(UserPolicy::revoke_sessions, &target).await?;

    let revoked_count = user_sessions::revoke_all_for_user(target.id).await?;

    AuditEntry::new(
        "admin.user_sessions_revoked",
        AuditCategory::Admin,
        format!(
            "{} revoked {} active session(s) for {}",
            actor.email, revoked_count, target.email
        ),
    )
    .severity(AuditSeverity::Warning)
    .actor(&actor)
    .target("user", target.id, format!("{} ({})", target.name, target.email))
    .request(&request)
    .metadata(json!({
        "revoked_sessions": revoked_count,
    }))
    .record()
    .await?;

    inertia::flash("toast", format!("Signed out {} across all devices.", target.name))?;

    Ok(Redirect::back())
}
