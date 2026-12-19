use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::User;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;

        Ok(props! {
            name => laravel::config().app.name.clone(),
            auth => json!({ "user": user }),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        // Inertia v3 history encryption relies on window.crypto.subtle, which browsers disable on
        // plain-HTTP LAN/ZeroTier origins and leaves Inertia's page-history queue unresolved.
        let uses_https = laravel::config()
            .app
            .url
            .trim()
            .to_ascii_lowercase()
            .starts_with("https://");

        config.encrypt_history(uses_https)
    }
}
