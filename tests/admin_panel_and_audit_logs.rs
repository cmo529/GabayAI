use app::http::handlers::{decks, public_decks};
use app::models::{AiProvider, AiSetting, AuditCategory, AuditLog, AuditSeverity, Deck, GLOBAL_AI_SETTING_SCOPE, User};
use laravel::model::create;
use laravel::testing::prelude::*;

fn app_with_database_sessions() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

#[laravel::test]
async fn non_admins_cannot_access_admin_endpoints_or_audit_logs(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let regular = User::factory().create().await?;

    app.get("/admin/users").acting_as(&regular).await.assert_forbidden();
    app.get(format!("/admin/users/{}", admin.id))
        .acting_as(&regular)
        .await
        .assert_forbidden();
    app.delete(format!("/admin/users/{}/sessions", admin.id))
        .acting_as(&regular)
        .await
        .assert_forbidden();
    app.get("/admin/audit-logs")
        .acting_as(&regular)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test(app = app_with_database_sessions)]
async fn login_registration_activity_and_logout_track_user_telemetry_and_sessions(
    app: Application,
) -> laravel::Result<()> {
    // 1. Register first user (admin) and verify initial login tracking & audit log
    let register_res = app
        .post("/register")
        .with_ip([203, 0, 113, 10])
        .header(
            "user-agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/125.0.0.0",
        )
        .form([
            ("name", "Admin One"),
            ("email", "admin1@example.com"),
            ("password", "secret1234"),
            ("password_confirmation", "secret1234"),
        ])
        .await;
    register_res.assert_redirect_to("/dashboard");

    let admin = User::first_where(User::email.eq("admin1@example.com"))
        .await?
        .expect("admin created");
    assert_eq!(admin.login_count, 1);
    assert_eq!(admin.last_login_ip.as_deref(), Some("203.0.113.10"));
    assert!(admin.last_login_at.is_some());
    assert!(admin.last_active_at.is_some());

    let reg_log = AuditLog::first_where(AuditLog::action.eq("auth.register"))
        .await?
        .expect("registration audit log recorded");
    assert_eq!(reg_log.actor_id, Some(admin.id));
    assert_eq!(reg_log.category, AuditCategory::Auth);
    assert_eq!(reg_log.ip_address.as_deref(), Some("203.0.113.10"));

    // 2. Create learner and sign in via /login
    let learner = create!(User::factory() {
        name: "Learner Jane",
        email: "jane@example.com",
        password: "password123",
    })
    .await?;

    let login_res = app
        .post("/login")
        .with_ip([198, 51, 100, 42])
        .header("user-agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X) Firefox/126.0")
        .form([("email", "jane@example.com"), ("password", "password123")])
        .await;
    login_res.assert_redirect_to("/dashboard");

    let refreshed_learner = User::find_or_fail(learner.id).await?;
    assert_eq!(refreshed_learner.login_count, 1);
    assert_eq!(refreshed_learner.last_login_ip.as_deref(), Some("198.51.100.42"));
    let first_active = refreshed_learner.last_active_at.expect("last_active_at set");

    // 3. Travel forward 2 minutes and visit /dashboard so activity middleware refreshes last_active_at
    app.travel(2.minutes());
    app.get("/dashboard")
        .with_ip([198, 51, 100, 42])
        .with_cookies_from(&login_res)
        .await
        .assert_ok();

    let after_activity = User::find_or_fail(learner.id).await?;
    assert!(after_activity.last_active_at.expect("updated last_active_at") > first_active);

    // 4. Inspect Admin Users page while learner has an active database session
    app.get("/admin/users?sort=last_active")
        .with_cookies_from(&register_res)
        .await
        .assert_inertia()
        .component("Admin/Users")
        .equals("stats.total_users", 2)
        .equals("stats.admin_count", 1)
        .equals("stats.logged_in_users", 2)
        .equals("stats.online_users", 2)
        .equals("stats.active_sessions_count", 2)
        .equals("users.data.0.id", learner.id)
        .equals("users.data.0.is_logged_in", true)
        .equals("users.data.0.is_online", true)
        .equals("users.data.0.active_sessions_count", 1)
        .equals("users.data.0.login_count", 1)
        .equals("users.data.0.last_login_ip", "198.51.100.42");

    // 5. Logout clears learner's active session and logs auth.logout
    app.post("/logout")
        .with_cookies_from(&login_res)
        .with_ip([198, 51, 100, 42])
        .await
        .assert_redirect_to("/login");

    let logout_log = AuditLog::first_where(AuditLog::action.eq("auth.logout"))
        .await?
        .expect("logout audit log recorded");
    assert_eq!(logout_log.actor_id, Some(learner.id));

    app.get("/admin/users?q=jane@example.com")
        .with_cookies_from(&register_res)
        .await
        .assert_inertia()
        .equals("stats.logged_in_users", 1)
        .equals("users.data.0.is_logged_in", false)
        .equals("users.data.0.active_sessions_count", 0);

    Ok(())
}

#[laravel::test(app = app_with_database_sessions)]
async fn admin_can_inspect_user_details_filter_users_and_revoke_user_sessions(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let target = create!(User::factory() {
        name: "Target User",
        email: "target@example.com",
        password: "password123",
    })
    .await?;

    let target_login = app
        .post("/login")
        .with_ip([203, 0, 113, 99])
        .header("user-agent", "Mozilla/5.0 Chrome/126.0")
        .form([("email", "target@example.com"), ("password", "password123")])
        .await;
    target_login.assert_redirect_to("/dashboard");

    // Verify target session works
    app.get("/dashboard")
        .with_ip([203, 0, 113, 99])
        .with_cookies_from(&target_login)
        .await
        .assert_ok();

    // Admin inspects GET /admin/users/{target}
    let detail_res = app.get(format!("/admin/users/{}", target.id)).acting_as(&admin).await;
    detail_res.assert_ok();
    let detail: serde_json::Value = detail_res.json();
    assert_eq!(detail["user"]["id"], target.id);
    assert_eq!(detail["user"]["is_logged_in"], true);
    assert_eq!(detail["active_sessions"].as_array().map(Vec::len), Some(1));
    let hint = detail["active_sessions"][0]["session_hint"]
        .as_str()
        .expect("session_hint present");
    assert_eq!(hint.chars().count(), 8);
    assert_eq!(detail["active_sessions"][0]["ip_address"], "203.0.113.99");

    // Admin cannot revoke their own sessions
    app.delete(format!("/admin/users/{}/sessions", admin.id))
        .acting_as(&admin)
        .await
        .assert_forbidden();

    // Admin revokes target user's sessions
    app.delete(format!("/admin/users/{}/sessions", target.id))
        .acting_as(&admin)
        .from("/admin/users")
        .await
        .assert_redirect_to("/admin/users");

    // Target's existing cookie is immediately invalid
    app.get("/dashboard")
        .with_cookies_from(&target_login)
        .await
        .assert_redirect_to("/login");

    let revoke_log = AuditLog::first_where(AuditLog::action.eq("admin.user_sessions_revoked"))
        .await?
        .expect("session revocation audited");
    assert_eq!(revoke_log.actor_id, Some(admin.id));
    assert_eq!(revoke_log.target_type.as_deref(), Some("user"));
    assert_eq!(revoke_log.target_id.as_deref(), Some(target.id.to_string().as_str()));

    Ok(())
}

#[laravel::test]
async fn audit_logs_record_auth_account_admin_and_moderation_events_without_leaking_secrets(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let learner = create!(User::factory() {
        name: "Regular Learner",
        email: "learner@example.com",
        password: "old-password1",
    })
    .await?;

    // Failed login
    app.post("/login")
        .from("/login")
        .with_ip([192, 0, 2, 55])
        .form([("email", learner.email.as_str()), ("password", "wrong-password")])
        .await
        .assert_invalid(&["email"]);

    let failed_log = AuditLog::first_where(AuditLog::action.eq("auth.login_failed"))
        .await?
        .expect("failed login audited");
    assert_eq!(failed_log.severity, AuditSeverity::Warning);
    assert_eq!(failed_log.target_id.as_deref(), Some(learner.id.to_string().as_str()));
    assert_eq!(failed_log.ip_address.as_deref(), Some("192.0.2.55"));

    // Role change
    app.patch(format!("/admin/users/{}/role", learner.id))
        .acting_as(&admin)
        .from("/admin/users")
        .json(json!({ "role": "admin" }))
        .await
        .assert_redirect_to("/admin/users");

    let role_log = AuditLog::first_where(AuditLog::action.eq("admin.user_role_updated"))
        .await?
        .expect("role change audited");
    assert_eq!(role_log.severity, AuditSeverity::Critical);
    assert_eq!(role_log.category, AuditCategory::Admin);

    // AI settings update (API key must never leak into audit_logs)
    let secret_api_key = "AIzaSySecretTestKey1234567890";
    app.put("/admin/ai-settings")
        .acting_as(&admin)
        .form([
            ("ai_provider", "google_ai_studio"),
            ("ollama_base_url", "http://localhost:11434"),
            ("default_model", "llama3.2"),
            ("google_ai_default_model", "gemini-2.5-flash"),
            ("google_ai_api_key", secret_api_key),
        ])
        .await
        .assert_redirect();

    let saved_ai = AiSetting::first_where(AiSetting::scope.eq(GLOBAL_AI_SETTING_SCOPE))
        .await?
        .expect("ai settings saved");
    assert_eq!(saved_ai.ai_provider, AiProvider::GoogleAiStudio);

    let ai_log = AuditLog::first_where(AuditLog::action.eq("admin.ai_settings_updated"))
        .await?
        .expect("ai settings update audited");
    let ai_serialized = serde_json::to_string(&ai_log)?;
    assert!(!ai_serialized.contains(secret_api_key));

    // AI cache clear
    app.delete("/admin/ai-settings/cache")
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert!(
        AuditLog::query()
            .filter(AuditLog::action.eq("admin.ai_cache_cleared"))
            .exists()
            .await?
    );

    // Admin moderates (deletes) another user's public deck
    let public_deck = Deck::factory().for_(Deck::user, &learner).public().create().await?;
    app.delete(route!(decks::destroy, &public_deck)?)
        .acting_as(&admin)
        .await
        .assert_redirect_to(route!(public_decks::index)?);

    let mod_log = AuditLog::first_where(AuditLog::action.eq("deck.deleted_by_admin"))
        .await?
        .expect("admin deck deletion audited");
    assert_eq!(mod_log.category, AuditCategory::Moderation);
    assert_eq!(mod_log.severity, AuditSeverity::Critical);

    // Profile & password changes (password must never leak into audit_logs)
    app.put("/settings/profile")
        .acting_as(&learner)
        .from("/settings")
        .form([("name", "Updated Learner"), ("email", "learner@example.com")])
        .await
        .assert_redirect_to("/settings");
    assert!(
        AuditLog::query()
            .filter(AuditLog::action.eq("account.profile_updated"))
            .exists()
            .await?
    );

    let new_password = "super-secret-new-password-99";
    app.put("/settings/password")
        .acting_as(&learner)
        .from("/settings")
        .form([
            ("current_password", "old-password1"),
            ("password", new_password),
            ("password_confirmation", new_password),
        ])
        .await
        .assert_redirect_to("/settings");

    let pw_log = AuditLog::first_where(AuditLog::action.eq("account.password_updated"))
        .await?
        .expect("password update audited");
    assert_eq!(pw_log.severity, AuditSeverity::Warning);
    let pw_serialized = serde_json::to_string(&pw_log)?;
    assert!(!pw_serialized.contains(new_password));
    assert!(!pw_serialized.contains("old-password1"));

    Ok(())
}

#[laravel::test]
async fn audit_logs_page_supports_filtering_and_pagination(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let user = User::factory().create().await?;

    // Trigger a couple of real audit events
    app.patch(format!("/admin/users/{}/role", user.id))
        .acting_as(&admin)
        .from("/admin/users")
        .json(json!({ "role": "admin" }))
        .await
        .assert_redirect();

    app.post("/login")
        .from("/login")
        .form([("email", user.email.as_str()), ("password", "wrong-password")])
        .await
        .assert_invalid(&["email"]);

    app.get("/admin/audit-logs")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("Admin/AuditLogs")
        .equals("stats.total_events", 2)
        .equals("stats.failed_logins_24h", 1)
        .has_count("logs.data", 2);

    app.get("/admin/audit-logs?category=admin&severity=critical")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("Admin/AuditLogs")
        .has_count("logs.data", 1)
        .equals("logs.data.0.action", "admin.user_role_updated");

    app.get(format!("/admin/audit-logs?actor_id={}&range=24h", user.id))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("Admin/AuditLogs")
        .equals("filtered_actor.id", user.id)
        .has_count("logs.data", 2);

    app.get(format!(
        "/admin/audit-logs?actor_id={}&category=admin&range=24h",
        user.id
    ))
    .acting_as(&admin)
    .await
    .assert_inertia()
    .component("Admin/AuditLogs")
    .equals("filtered_actor.id", user.id)
    .has_count("logs.data", 1)
    .equals("logs.data.0.action", "admin.user_role_updated");

    app.get("/admin/audit-logs?q=Failed+login")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("Admin/AuditLogs")
        .has_count("logs.data", 1)
        .equals("logs.data.0.action", "auth.login_failed");

    Ok(())
}
