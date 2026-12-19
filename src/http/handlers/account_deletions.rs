use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use laravel::{storage, workflow};
use serde_json::json;

use crate::actions::{audit::AuditEntry, user_sessions};
use crate::http::handlers::sessions;
use crate::models::{AuditCategory, AuditSeverity, Deck, Source, User, UserRole};

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteAccountInput {
    #[validate(required, current_password)]
    pub current_password: Password,
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    auth: Auth<User>,
    inertia: Inertia,
    input: ValidRequest<DeleteAccountInput>,
) -> laravel::Result<Redirect> {
    if user.is_admin()
        && User::query().filter(User::id.ne(user.id)).exists().await?
        && !User::query()
            .filter(User::role.eq(UserRole::Admin) & User::id.ne(user.id) & User::suspended_at.is_null())
            .exists()
            .await?
    {
        invalid!(
            current_password => "Promote another active administrator before deleting the last admin account."
        );
    }

    let owned_decks = Deck::query().filter(Deck::user_id.eq(user.id)).get().await?;
    let owned_deck_ids: Vec<u64> = owned_decks.iter().map(|deck| deck.id).collect();
    let workflow_run_ids: Vec<_> = owned_decks.iter().filter_map(|deck| deck.workflow_run_id).collect();

    let storage_paths: Vec<String> = if owned_deck_ids.is_empty() {
        Vec::new()
    } else {
        Source::query()
            .filter(Source::deck_id.is_in(&owned_deck_ids) & Source::storage_path.is_not_null())
            .pluck(Source::storage_path)
            .await?
            .into_iter()
            .flatten()
            .collect()
    };

    AuditEntry::new(
        "account.deleted",
        AuditCategory::Account,
        format!("{} deleted their account", user.email),
    )
    .severity(AuditSeverity::Critical)
    .actor(&user)
    .target("user", user.id, format!("{} ({})", user.name, user.email))
    .request(input.request())
    .metadata(json!({
        "deleted_decks": owned_deck_ids.len(),
    }))
    .record()
    .await?;

    let user_id = user.id;
    user_sessions::revoke_all_for_user(user_id).await?;
    user.delete().await?;

    for run_id in workflow_run_ids {
        let _ = workflow::cancel(run_id).reason("Account deleted").await;
    }
    for path in storage_paths {
        let _ = storage::delete(&path).await;
    }

    auth.logout().await?;
    inertia.clear_history();
    inertia::flash("toast", "Your account and personal data have been permanently deleted.")?;

    Ok(redirect!(sessions::create))
}
