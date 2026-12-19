use app::http::handlers::dashboard;
use app::models::{User, UserRole};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_are_redirected_to_login_on_protected_pages(app: Application) {
    app.get("/dashboard").await.assert_redirect_to("/login");
    app.get("/community").await.assert_redirect_to("/login");
    app.get("/settings").await.assert_redirect_to("/login");
    app.get("/admin/users").await.assert_redirect_to("/login");
    app.get("/admin/ai-settings").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn first_registered_user_becomes_admin_and_subsequent_registrations_are_user(
    app: Application,
) -> laravel::Result<()> {
    app.get("/register")
        .await
        .assert_inertia()
        .component("Auth/Register")
        .equals("is_first_user", true);

    let first_res = app
        .post("/register")
        .form([
            ("name", "First Admin"),
            ("email", "First@Example.com"),
            ("password", "secret1234"),
            ("password_confirmation", "secret1234"),
        ])
        .await;

    first_res.assert_redirect_to(route!(dashboard::show)?);

    let first = User::first_where(User::email.eq("first@example.com"))
        .await?
        .expect("first user created");
    assert_eq!(first.role, UserRole::Admin);
    assert!(laravel::hash::check("secret1234", &first.password).await);
    first_res.assert_authenticated_as(&first);

    app.get("/register")
        .await
        .assert_inertia()
        .component("Auth/Register")
        .equals("is_first_user", false);

    // Even if a malicious client injects `role=admin`, subsequent users get UserRole::User.
    let second_res = app
        .post("/register")
        .form([
            ("name", "Second User"),
            ("email", "Second@Example.com"),
            ("role", "admin"),
            ("password", "secret1234"),
            ("password_confirmation", "secret1234"),
        ])
        .await;

    second_res.assert_redirect_to(route!(dashboard::show)?);

    let second = User::first_where(User::email.eq("second@example.com"))
        .await?
        .expect("second user created");
    assert_eq!(second.role, UserRole::User);
    assert!(laravel::hash::check("secret1234", &second.password).await);
    second_res.assert_authenticated_as(&second);

    Ok(())
}

#[laravel::test]
async fn registration_validates_duplicate_email_and_password_confirmation(app: Application) -> laravel::Result<()> {
    create!(User::factory() {
        email: "taken@example.com",
        password: "password123",
    })
    .await?;

    app.post("/register")
        .from("/register")
        .form([
            ("name", "Duplicate"),
            ("email", "TAKEN@example.com"),
            ("password", "short"),
            ("password_confirmation", "mismatch"),
        ])
        .await
        .assert_invalid(&["email", "password"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn users_can_login_redirect_to_intended_and_logout(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() {
        email: "learner@example.com",
        password: "password123",
    })
    .await?;

    let redirect_res = app.get("/community").await;
    redirect_res.assert_redirect_to("/login");

    let login_res = app
        .post("/login")
        .with_cookies_from(&redirect_res)
        .form([
            ("email", "Learner@Example.com"),
            ("password", "password123"),
            ("remember", "true"),
        ])
        .await;

    login_res
        .assert_redirect_to("/community")
        .assert_authenticated_as(&user);

    app.get("/dashboard").with_cookies_from(&login_res).await.assert_ok();

    app.get("/login")
        .with_cookies_from(&login_res)
        .await
        .assert_redirect_to("/dashboard");

    let logout_res = app.post("/logout").with_cookies_from(&login_res).await;

    logout_res.assert_redirect_to("/login").assert_guest();

    app.get("/dashboard")
        .with_cookies_from(&logout_res)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn login_rate_limits_after_five_failed_attempts_and_recovers(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() {
        email: "throttled@example.com",
        password: "correct-password",
    })
    .await?;

    for _ in 0..5 {
        app.post("/login")
            .from("/login")
            .form([("email", user.email.as_str()), ("password", "wrong-password")])
            .await
            .assert_invalid(&["email"])
            .assert_guest();
    }

    app.post("/login")
        .from("/login")
        .form([("email", user.email.as_str()), ("password", "correct-password")])
        .await
        .assert_status(429);

    app.travel(2.minutes());

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "correct-password")])
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn authenticated_users_can_update_profile_and_password(app: Application) -> laravel::Result<()> {
    let other = create!(User::factory() { email: "other@example.com" }).await?;
    let user = create!(User::factory() {
        name: "Original Name",
        email: "me@example.com",
        password: "old-password1",
    })
    .await?;

    // Cannot take another user's email
    app.put("/settings/profile")
        .acting_as(&user)
        .from("/settings")
        .form([("name", "Updated Name"), ("email", other.email.as_str())])
        .await
        .assert_invalid(&["email"]);

    // Can update own name and keep/change email
    app.put("/settings/profile")
        .acting_as(&user)
        .from("/settings")
        .form([("name", "Updated Name"), ("email", "Me.New@example.com")])
        .await
        .assert_redirect_to("/settings");

    let refreshed = User::find_or_fail(user.id).await?;
    assert_eq!(refreshed.name, "Updated Name");
    assert_eq!(refreshed.email, "me.new@example.com");

    // Wrong current password fails
    app.put("/settings/password")
        .acting_as(&refreshed)
        .from("/settings")
        .form([
            ("current_password", "wrong-pass"),
            ("password", "new-password1"),
            ("password_confirmation", "new-password1"),
        ])
        .await
        .assert_invalid(&["current_password"]);

    // Correct current password updates hash
    app.put("/settings/password")
        .acting_as(&refreshed)
        .from("/settings")
        .form([
            ("current_password", "old-password1"),
            ("password", "new-password1"),
            ("password_confirmation", "new-password1"),
        ])
        .await
        .assert_redirect_to("/settings");

    app.post("/login")
        .form([("email", "me.new@example.com"), ("password", "new-password1")])
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&refreshed);

    Ok(())
}

#[laravel::test]
async fn inertia_disables_history_encryption_for_non_https_app_urls(app: Application) -> laravel::Result<()> {
    let response = app.get("/login").await;
    response
        .assert_ok()
        .assert_dont_see("\"encryptHistory\":true")
        .assert_dont_see("&quot;encryptHistory&quot;:true");
    response.assert_inertia().component("Auth/Login");

    Ok(())
}
