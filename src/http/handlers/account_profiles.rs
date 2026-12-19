use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::actions::audit::AuditEntry;
use crate::models::{AuditCategory, AuditSeverity, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProfileInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email, ignore = user))]
    pub email: String,
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<UpdateProfileInput>,
) -> laravel::Result<Redirect> {
    let cleaned_name = input.name.trim().to_owned();
    if cleaned_name.is_empty() {
        invalid!(name => "Please enter your name.");
    }

    let previous_name = user.name.clone();
    let previous_email = user.email.clone();
    let next_email = input.email.clone();

    update!(user {
        name: cleaned_name.clone(),
        email: next_email.clone(),
    })
    .await?;

    if previous_name != cleaned_name || previous_email != next_email {
        AuditEntry::new(
            "account.profile_updated",
            AuditCategory::Account,
            format!("{} updated profile details", user.email),
        )
        .severity(AuditSeverity::Info)
        .actor(&user)
        .target("user", user.id, format!("{} ({})", user.name, user.email))
        .request(input.request())
        .metadata(json!({
            "previous_name": previous_name,
            "name": cleaned_name,
            "previous_email": previous_email,
            "email": next_email,
        }))
        .record()
        .await?;
    }

    inertia::flash("toast", "Profile updated.")?;

    Ok(Redirect::back())
}
