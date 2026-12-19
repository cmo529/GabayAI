use app::models::{
    AiProvider, AiSetting, AuditLog, Deck, DeckBookmark, DeckStatus, Flashcard, FlashcardProgress,
    GLOBAL_AI_SETTING_SCOPE, PasswordResetToken, QuizQuestion, QuizSessionLog, ReviewLog, ReviewRating, Source,
    SourceKind, StarredFlashcard, StarredQuizQuestion, Tag, User, UserRole,
};
use laravel::db;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{storage, workflow};

fn app_with_database_sessions() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

#[laravel::test]
async fn admins_can_create_users_and_audit_log_omits_passwords(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let regular = User::factory().create().await?;

    // Non-admin rejected with 403
    app.post("/admin/users")
        .acting_as(&regular)
        .json(json!({
            "name": "Unauthorized",
            "email": "unauth@example.com",
            "role": "user",
            "password": "password123",
            "password_confirmation": "password123"
        }))
        .await
        .assert_forbidden();

    // Admin creates user
    app.post("/admin/users")
        .acting_as(&admin)
        .from("/admin/users")
        .form([
            ("name", "Provisioned Student"),
            ("email", "Student@Example.com"),
            ("role", "user"),
            ("password", "temp-pass-9876"),
            ("password_confirmation", "temp-pass-9876"),
        ])
        .await
        .assert_redirect_to("/admin/users");

    let created = User::first_where(User::email.eq("student@example.com"))
        .await?
        .expect("provisioned user exists");
    assert_eq!(created.name, "Provisioned Student");
    assert_eq!(created.role, UserRole::User);

    // Provisioned user can sign in immediately
    app.post("/login")
        .form([("email", "student@example.com"), ("password", "temp-pass-9876")])
        .await
        .assert_redirect_to("/dashboard");

    // Duplicate email rejected
    app.post("/admin/users")
        .acting_as(&admin)
        .from("/admin/users")
        .form([
            ("name", "Dup"),
            ("email", "student@example.com"),
            ("role", "user"),
            ("password", "temp-pass-9876"),
            ("password_confirmation", "temp-pass-9876"),
        ])
        .await
        .assert_invalid(&["email"]);

    let audit = AuditLog::first_where(AuditLog::action.eq("admin.user_created"))
        .await?
        .expect("user creation audited");
    assert!(!audit.summary.contains("temp-pass-9876"));
    let meta_str = audit.metadata.map(|m| m.to_string()).unwrap_or_default();
    assert!(!meta_str.contains("temp-pass-9876"));

    Ok(())
}

#[laravel::test(app = app_with_database_sessions)]
async fn admins_can_suspend_and_unsuspend_users_revoking_sessions_and_blocking_login(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let target = create!(User::factory() {
        name: "Suspended Candidate",
        email: "candidate@example.com",
        password: "password123",
    })
    .await?;

    let target_login = app
        .post("/login")
        .form([("email", "candidate@example.com"), ("password", "password123")])
        .await;
    target_login.assert_redirect_to("/dashboard");

    app.get("/dashboard").with_cookies_from(&target_login).await.assert_ok();

    // Cannot self-suspend or suspend last active admin
    app.post(format!("/admin/users/{}/suspension", admin.id))
        .acting_as(&admin)
        .json(json!({ "reason": "self" }))
        .await
        .assert_forbidden();

    let second_admin = User::factory().admin().create().await?;
    app.post(format!("/admin/users/{}/suspension", second_admin.id))
        .acting_as(&admin)
        .from("/admin/users")
        .json(json!({ "reason": "backup admin" }))
        .await
        .assert_redirect_to("/admin/users");

    // Regular user cannot suspend anyone
    app.post(format!("/admin/users/{}/suspension", target.id))
        .acting_as(&target)
        .json(json!({ "reason": "nope" }))
        .await
        .assert_forbidden();

    // Admin suspends target user -> sessions revoked, existing cookie redirected to /login, login blocked
    app.post(format!("/admin/users/{}/suspension", target.id))
        .acting_as(&admin)
        .from("/admin/users")
        .form([("reason", "Policy violation")])
        .await
        .assert_redirect_to("/admin/users");

    let refreshed = User::find_or_fail(target.id).await?;
    assert!(refreshed.is_suspended());
    assert_eq!(refreshed.suspended_reason.as_deref(), Some("Policy violation"));

    app.get("/dashboard")
        .with_cookies_from(&target_login)
        .await
        .assert_redirect_to("/login");

    app.post("/login")
        .from("/login")
        .form([("email", "candidate@example.com"), ("password", "password123")])
        .await
        .assert_invalid(&["email"]);

    // Unsuspend restores login
    app.delete(format!("/admin/users/{}/suspension", target.id))
        .acting_as(&admin)
        .from("/admin/users")
        .await
        .assert_redirect_to("/admin/users");

    let restored = User::find_or_fail(target.id).await?;
    assert!(!restored.is_suspended());

    app.post("/login")
        .form([("email", "candidate@example.com"), ("password", "password123")])
        .await
        .assert_redirect_to("/dashboard");

    assert!(
        AuditLog::first_where(AuditLog::action.eq("admin.user_suspended"))
            .await?
            .is_some()
    );
    assert!(
        AuditLog::first_where(AuditLog::action.eq("admin.user_unsuspended"))
            .await?
            .is_some()
    );

    Ok(())
}

#[laravel::test(app = app_with_database_sessions)]
async fn admins_can_generate_one_time_password_reset_links_that_expire_and_revoke_sessions(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let user = create!(User::factory() {
        name: "Reset Target",
        email: "reset-target@example.com",
        password: "old-password-123",
    })
    .await?;

    let old_login = app
        .post("/login")
        .form([("email", "reset-target@example.com"), ("password", "old-password-123")])
        .await;
    old_login.assert_redirect_to("/dashboard");

    let link_res = app
        .post(format!("/admin/users/{}/password-reset-link", user.id))
        .acting_as(&admin)
        .await;
    link_res.assert_ok();
    let link_json = link_res.json();
    let reset_path = link_json["reset_path"]
        .as_str()
        .expect("reset_path returned")
        .to_owned();
    let raw_token = reset_path
        .strip_prefix("/reset-password/")
        .expect("token prefix")
        .to_owned();

    // Only SHA-256 hash is stored in DB, never raw token; audit log omits raw token
    let stored = PasswordResetToken::first_where(PasswordResetToken::user_id.eq(user.id))
        .await?
        .expect("token row stored");
    assert_ne!(stored.token_hash, raw_token);
    assert_eq!(stored.token_hash, PasswordResetToken::hash_token(&raw_token));

    let audit = AuditLog::first_where(AuditLog::action.eq("admin.password_reset_link_created"))
        .await?
        .expect("reset link generation audited");
    assert!(!audit.summary.contains(&raw_token));
    assert!(
        !audit
            .metadata
            .map(|m| m.to_string())
            .unwrap_or_default()
            .contains(&raw_token)
    );

    // Guest can open reset form
    app.get(&reset_path)
        .await
        .assert_inertia()
        .component("Auth/ResetPassword")
        .equals("valid", true)
        .equals("email", "reset-target@example.com");

    // Resetting password succeeds, revokes old session, and allows new login
    app.post("/reset-password")
        .from(&reset_path)
        .form([
            ("token", raw_token.as_str()),
            ("password", "brand-new-password-456"),
            ("password_confirmation", "brand-new-password-456"),
        ])
        .await
        .assert_redirect_to("/login");

    // Old session invalidated
    app.get("/dashboard")
        .with_cookies_from(&old_login)
        .await
        .assert_redirect_to("/login");

    // Replaying same token fails
    app.get(&reset_path)
        .await
        .assert_inertia()
        .component("Auth/ResetPassword")
        .equals("valid", false);

    app.post("/reset-password")
        .from(&reset_path)
        .form([
            ("token", raw_token.as_str()),
            ("password", "another-password-789"),
            ("password_confirmation", "another-password-789"),
        ])
        .await
        .assert_invalid(&["token"]);

    // New password logs in cleanly
    app.post("/login")
        .form([
            ("email", "reset-target@example.com"),
            ("password", "brand-new-password-456"),
        ])
        .await
        .assert_redirect_to("/dashboard");

    // Second link expires after 25 hours
    let second_res = app
        .post(format!("/admin/users/{}/password-reset-link", user.id))
        .acting_as(&admin)
        .await;
    second_res.assert_ok();
    let second_path = second_res.json()["reset_path"].as_str().unwrap().to_owned();
    let second_token = second_path.strip_prefix("/reset-password/").unwrap().to_owned();

    app.travel(25.hours());
    app.get(&second_path)
        .await
        .assert_inertia()
        .component("Auth/ResetPassword")
        .equals("valid", false);

    app.post("/reset-password")
        .from(&second_path)
        .form([
            ("token", second_token.as_str()),
            ("password", "expired-attempt-123"),
            ("password_confirmation", "expired-attempt-123"),
        ])
        .await
        .assert_invalid(&["token"]);

    Ok(())
}

#[laravel::test]
async fn users_can_export_personal_data_archive_without_leaking_secrets(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() {
        name: "Exporter User",
        email: "exporter@example.com",
        password: "my-secret-password",
    })
    .await?;

    // Global AI settings exist with encrypted key — must never appear in user export
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::OpenAiCompatible,
        openai_base_url: "https://api.example.com/v1",
        openai_api_key: Some("super-secret-openai-api-key".to_owned()),
    })
    .await?;

    let (tag, _) = Tag::find_or_create_for_user(user.id, "Neuroscience").await?;
    let mut deck = create!(Deck {
        user: &user,
        tag_id: Some(tag.id),
        title: "Synapses",
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;
    Tag::sync_for_deck(&mut deck, &[tag]).await?;

    let now = laravel::now().timestamp();
    let card = create!(Flashcard {
        deck: &deck,
        front: "Neurotransmitter at NMJ?".to_owned(),
        back: "Acetylcholine".to_owned(),
        next_review_at: now,
    })
    .await?;
    let question = create!(QuizQuestion {
        deck: &deck,
        question: "Which ion triggers vesicle fusion?".to_owned(),
        options: db::Json(vec!["Ca2+".to_owned(), "Na+".to_owned()]),
        correct_index: 0,
        rationale: "Calcium influx triggers SNARE-mediated exocytosis.".to_owned(),
    })
    .await?;
    create!(Source {
        deck: &deck,
        kind: SourceKind::Paste,
        raw_text: Some("notes".to_owned()),
        char_count: 5,
    })
    .await?;
    create!(DeckBookmark {
        user_id: user.id,
        deck_id: deck.id,
    })
    .await?;
    create!(StarredFlashcard {
        user_id: user.id,
        flashcard_id: card.id,
    })
    .await?;
    create!(StarredQuizQuestion {
        user_id: user.id,
        quiz_question_id: question.id,
    })
    .await?;
    create!(FlashcardProgress {
        user_id: user.id,
        deck_id: deck.id,
        flashcard_id: card.id,
        next_review_at: now,
    })
    .await?;
    create!(ReviewLog {
        user: &user,
        deck: &deck,
        flashcard: &card,
        rating: ReviewRating::Good,
        rating_score: 3,
        previous_ease_factor: 2.5,
        new_ease_factor: 2.5,
        previous_interval_days: 0,
        new_interval_days: 1,
        reviewed_at: now,
    })
    .await?;
    create!(QuizSessionLog {
        user: &user,
        deck: &deck,
        total_questions: 1,
        correct_count: 1,
        wrong_count: 0,
        score_percent: 100,
        completed_at: now,
    })
    .await?;

    let export_res = app.get("/settings/export").acting_as(&user).await;
    export_res
        .assert_ok()
        .assert_header_contains("content-type", "application/json");
    let raw_body = export_res.text();
    assert!(!raw_body.contains("super-secret-openai-api-key"));
    assert!(!raw_body.contains("my-secret-password"));

    let exported: serde_json::Value = serde_json::from_str(&raw_body)?;
    assert_eq!(exported["version"], 1);
    assert_eq!(exported["profile"]["email"], "exporter@example.com");
    assert!(exported["profile"].get("password").is_none());
    assert!(exported["profile"].get("remember_token").is_none());
    assert!(exported.get("ai_settings").is_none());
    assert_eq!(exported["tags"].as_array().map(Vec::len), Some(1));
    assert_eq!(exported["decks"].as_array().map(Vec::len), Some(1));
    assert_eq!(exported["decks"][0]["flashcards"].as_array().map(Vec::len), Some(1));
    assert_eq!(exported["decks"][0]["quiz_questions"].as_array().map(Vec::len), Some(1));
    assert_eq!(exported["bookmarked_deck_ids"].as_array().map(Vec::len), Some(1));
    assert_eq!(exported["starred_flashcard_ids"].as_array().map(Vec::len), Some(1));
    assert_eq!(exported["starred_quiz_question_ids"].as_array().map(Vec::len), Some(1));
    assert_eq!(exported["flashcard_progress"].as_array().map(Vec::len), Some(1));
    assert_eq!(exported["review_logs"].as_array().map(Vec::len), Some(1));
    assert_eq!(exported["quiz_session_logs"].as_array().map(Vec::len), Some(1));

    assert!(
        AuditLog::first_where(AuditLog::action.eq("account.data_exported"))
            .await?
            .is_some()
    );

    Ok(())
}

#[laravel::test(app = app_with_database_sessions)]
async fn users_can_delete_their_account_with_password_confirmation_and_cleanup(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let workflows = workflow::fake();

    let admin = create!(User::factory().admin() {
        email: "sole-admin@example.com",
        password: "admin-password-1",
    })
    .await?;
    let user = create!(User::factory() {
        name: "Self Deleter",
        email: "deleter@example.com",
        password: "delete-me-1234",
    })
    .await?;

    // Last active admin cannot delete themselves while another user exists
    app.delete("/settings/account")
        .acting_as(&admin)
        .from("/settings")
        .form([("current_password", "admin-password-1")])
        .await
        .assert_invalid(&["current_password"]);
    app.assert_model_exists(&admin).await;

    // Upload a source file for the regular user so we verify source file cleanup
    app.post("/decks")
        .acting_as(&user)
        .form([("title", "Temp Uploaded Deck")])
        .attach(
            "source_file",
            Attachment::from_data(b"Content to clean up".to_vec(), "cleanup.txt"),
        )
        .await
        .assert_redirect();

    let deck = Deck::first_where(Deck::user_id.eq(user.id))
        .await?
        .expect("deck created");
    let source = Source::first_where(Source::deck_id.eq(deck.id))
        .await?
        .expect("source created");
    let stored_path = source.storage_path.clone().expect("source storage path");
    disk.assert_exists(&stored_path).await;
    let _ = workflows;

    let user_login = app
        .post("/login")
        .form([("email", "deleter@example.com"), ("password", "delete-me-1234")])
        .await;
    user_login.assert_redirect_to("/dashboard");

    // Wrong password rejected
    app.delete("/settings/account")
        .with_cookies_from(&user_login)
        .from("/settings")
        .form([("current_password", "wrong-password")])
        .await
        .assert_invalid(&["current_password"]);
    app.assert_model_exists(&user).await;

    // Correct password deletes account, cascades decks/sources, removes file, revokes session, audits
    app.delete("/settings/account")
        .with_cookies_from(&user_login)
        .from("/settings")
        .form([("current_password", "delete-me-1234")])
        .await
        .assert_redirect_to("/login");

    app.assert_model_missing(&user).await;
    app.assert_model_missing(&deck).await;
    disk.assert_missing(&stored_path).await;

    app.get("/dashboard")
        .with_cookies_from(&user_login)
        .await
        .assert_redirect_to("/login");

    let audit = AuditLog::first_where(AuditLog::action.eq("account.deleted"))
        .await?
        .expect("account deletion audited");
    assert_eq!(audit.actor_email.as_deref(), Some("deleter@example.com"));

    Ok(())
}
