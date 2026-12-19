use laravel::console::{Console, command};
use laravel::model::{create, update};
use serde_json::json;

use crate::actions::audit::AuditEntry;
use crate::models::{AuditCategory, AuditSeverity, User, UserRole};

/// Set a user's role (`user` or `admin`) by email address.
#[command("user:role")]
pub async fn set_user_role(
    /// The email address of the user to update.
    email: String,
    /// The target role (`user` or `admin`).
    role: String,
    console: &mut Console,
) -> laravel::Result<()> {
    let normalized_email = email.trim().to_lowercase();
    let target_role = match role.trim().to_lowercase().as_str() {
        "admin" => UserRole::Admin,
        "user" => UserRole::User,
        _ => {
            console.error(format!("Invalid role `{role}`. Expected `user` or `admin`."));
            return Ok(());
        }
    };

    let Some(mut user) = User::first_where(User::email.eq(&normalized_email)).await? else {
        console.error(format!("No user found with email `{normalized_email}`."));
        return Ok(());
    };

    if user.role == target_role {
        console.info(format!(
            "`{}` ({}) already has role `{}`.",
            user.name,
            user.email,
            target_role.label()
        ));
        return Ok(());
    }

    let previous_role = user.role;
    update!(user { role: target_role }).await?;

    let severity = if target_role == UserRole::Admin {
        AuditSeverity::Critical
    } else {
        AuditSeverity::Warning
    };
    AuditEntry::new(
        "cli.user_role_updated",
        AuditCategory::System,
        format!(
            "CLI updated {}'s role from {} to {}",
            user.email,
            previous_role.label(),
            target_role.label()
        ),
    )
    .severity(severity)
    .target("user", user.id, format!("{} ({})", user.name, user.email))
    .metadata(json!({
        "from_role": previous_role,
        "to_role": target_role,
        "source": "cli",
    }))
    .record()
    .await?;

    console.success(format!(
        "Updated `{}` ({}) to role `{}`.",
        user.name,
        user.email,
        target_role.label()
    ));

    Ok(())
}

/// Create a new user account from the command line.
#[command("user:create")]
pub async fn create_user(
    /// Display name for the new account.
    #[arg(long)]
    name: String,
    /// Email address for the new account.
    #[arg(long)]
    email: String,
    /// Password for the new account (at least 8 characters).
    #[arg(long)]
    password: String,
    /// Grant the Admin role to this account.
    #[arg(long)]
    admin: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let cleaned_name = name.trim().to_owned();
    let normalized_email = email.trim().to_lowercase();

    if cleaned_name.is_empty() {
        console.error("Name cannot be empty.");
        return Ok(());
    }
    if normalized_email.is_empty() || !normalized_email.contains('@') {
        console.error("Please provide a valid email address.");
        return Ok(());
    }
    if password.chars().count() < 8 {
        console.error("Password must be at least 8 characters.");
        return Ok(());
    }

    if User::query().filter(User::email.eq(&normalized_email)).exists().await? {
        console.error(format!("A user with email `{normalized_email}` already exists."));
        return Ok(());
    }

    let role = if admin { UserRole::Admin } else { UserRole::User };
    let user = create!(User {
        name: cleaned_name,
        email: normalized_email,
        role,
        email_verified_at: Some(laravel::now()),
        password,
    })
    .await?;

    let severity = if user.is_admin() {
        AuditSeverity::Warning
    } else {
        AuditSeverity::Info
    };
    AuditEntry::new(
        "cli.user_created",
        AuditCategory::System,
        format!("CLI created {} account ({})", user.role.label(), user.email),
    )
    .severity(severity)
    .target("user", user.id, format!("{} ({})", user.name, user.email))
    .metadata(json!({
        "role": user.role,
        "source": "cli",
    }))
    .record()
    .await?;

    console.success(format!(
        "Created {} account `{}` ({}).",
        user.role.label(),
        user.name,
        user.email
    ));

    Ok(())
}
