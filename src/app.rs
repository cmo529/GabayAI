use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::config::workspace::Workspace;
use crate::http::middleware::{HandleInertiaRequests, ensure_local_user, reject_suspended_user, track_user_activity};
use crate::models::User;
use crate::routes;
use crate::services::{DocumentParserService, GoogleAiStudioService, OllamaService, OpenAiCompatibleService};

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|app| {
            app.instance(OllamaService::new());
            app.instance(GoogleAiStudioService::new());
            app.instance(OpenAiCompatibleService::new());
            app.instance(DocumentParserService::new());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, config| {
            let trusted_hosts = config.section::<Workspace>().normalized_trusted_hosts();
            if !trusted_hosts.is_empty() {
                middleware.trust_hosts(trusted_hosts);
            }

            middleware.web(|web| {
                web.append(ensure_local_user)
                    .append(reject_suspended_user)
                    .append(track_user_activity)
                    .append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
