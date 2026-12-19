mod handle_inertia_requests;

use laravel::auth::Auth;
use laravel::db::{self, col, values};
use laravel::http::{Next, middleware};
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use serde_json::json;

use crate::actions::user_sessions;
use crate::config::workspace::Workspace;
use crate::models::User;

pub use handle_inertia_requests::HandleInertiaRequests;

fn is_guest_auth_path(path: &str) -> bool {
    matches!(path, "/login" | "/register" | "/logout") || path.starts_with("/reset-password")
}

/// Auto-authenticates the single shared learner account when explicitly enabled for local or private LAN workspaces.
#[middleware]
pub async fn ensure_local_user(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if is_guest_auth_path(request.path()) {
        return Ok(next.run(request).await);
    }

    let config = laravel::config();
    let auto_login = config
        .section::<Workspace>()
        .should_auto_login(config.app.env.is_local());

    if auto_login && !auth.check().await? {
        let user = User::first_or_create(
            User::email.eq("local@gabayai.local"),
            create!(User {
                name: "Local Learner",
                password: "local-workspace-password",
                ..
            }),
        )
        .await?;

        if !user.is_suspended() {
            auth.login(&user).await?;
        }
    }

    Ok(next.run(request).await)
}

/// Immediately terminates requests from suspended accounts, logging them out and revoking active sessions.
#[middleware]
pub async fn reject_suspended_user(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if is_guest_auth_path(request.path()) {
        return Ok(next.run(request).await);
    }

    if let Some(user) = auth.user().await?
        && user.is_suspended()
    {
        auth.logout().await?;
        let _ = user_sessions::revoke_all_for_user(user.id).await;

        if request.wants_json() && request.header("x-inertia").is_none() {
            return Ok(Json(json!({
                "message": "This account has been suspended. Please contact an administrator.",
            }))
            .with_status(StatusCode::FORBIDDEN));
        }

        let _ = inertia::flash(
            "error",
            "Your account has been suspended. Please contact an administrator.",
        );
        return Ok(Redirect::to("/login").into_response());
    }

    Ok(next.run(request).await)
}

/// Refreshes `users.last_active_at` at most once per 60 seconds per authenticated user.
#[middleware]
pub async fn track_user_activity(request: Request, next: Next) -> laravel::Result<Response> {
    if !request.prefetch()
        && !is_guest_auth_path(request.path())
        && let Some(user) = request.user::<User>().await?
    {
        let now = laravel::now().timestamp();
        let should_update = user
            .last_active_at
            .is_none_or(|last| now.as_second().saturating_sub(last.as_second()) >= 60);

        if should_update
            && let Err(error) = db::table("users")
                .filter(col("id").eq(user.id))
                .update(values! { last_active_at: now })
                .await
        {
            tracing::warn!(user_id = user.id, %error, "Failed to update user last_active_at");
        }
    }

    Ok(next.run(request).await)
}
