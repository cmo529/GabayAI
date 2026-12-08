mod handle_inertia_requests;

use laravel::auth::Auth;
use laravel::http::{Next, middleware};
use laravel::model::create;
use laravel::prelude::*;

use crate::config::workspace::Workspace;
use crate::models::User;

pub use handle_inertia_requests::HandleInertiaRequests;

/// Auto-authenticates the single shared learner account when enabled for local or private LAN workspaces.
#[middleware]
pub async fn ensure_local_user(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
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

        auth.login(&user).await?;
    }

    Ok(next.run(request).await)
}
