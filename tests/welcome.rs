use app::models::User;
use laravel::testing::prelude::*;

fn auto_login_app() -> Application {
    app::testing::configure()
        .with_env("AUTO_LOGIN_LOCAL_USER", "true")
        .create()
}

fn lan_production_hosts_app() -> Application {
    app::configure()
        .for_testing("./")
        .with_envs([
            ("APP_ENV", "production"),
            ("APP_DEBUG", "false"),
            ("APP_URL", "http://192.168.1.50:8000"),
            ("TRUSTED_HOSTS", "*"),
        ])
        .create()
}

#[laravel::test]
async fn root_redirects_to_dashboard(app: Application) {
    app.get("/").await.assert_redirect_to("/dashboard");
}

#[laravel::test]
async fn authenticated_user_can_view_dashboard(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Dashboard")
        .has("decks")
        .deferred("default", &["stats"]);

    Ok(())
}

#[laravel::test(app = auto_login_app)]
async fn auto_login_option_authenticates_outside_local_env(app: Application) -> laravel::Result<()> {
    app.get("/dashboard").await.assert_inertia().component("Dashboard");

    Ok(())
}

#[laravel::test(app = lan_production_hosts_app)]
async fn trusted_hosts_wildcard_accepts_lan_ip_in_production(app: Application) {
    app.get("/api/version")
        .header("host", "192.168.254.107:8000")
        .await
        .assert_ok();
}

#[laravel::test]
async fn favicon_assets_and_head_links_are_served_correctly(app: Application) -> laravel::Result<()> {
    let ico_bytes = std::fs::read("public/favicon.ico")?;
    assert_eq!(&ico_bytes[..4], &[0, 0, 1, 0]);
    let entry_count = u16::from_le_bytes([ico_bytes[4], ico_bytes[5]]);
    assert_eq!(entry_count, 3);

    for (index, expected_size) in [16u8, 32, 48].into_iter().enumerate() {
        let entry_offset = 6 + index * 16;
        assert_eq!(ico_bytes[entry_offset], expected_size);
        assert_eq!(ico_bytes[entry_offset + 1], expected_size);
        let payload_offset = u32::from_le_bytes(
            ico_bytes[entry_offset + 12..entry_offset + 16]
                .try_into()
                .expect("4-byte ICO offset"),
        ) as usize;
        assert_eq!(&ico_bytes[payload_offset..payload_offset + 4], &40u32.to_le_bytes());
    }

    let expected_len = ico_bytes.len().to_string();
    app.get("/favicon.ico")
        .await
        .assert_ok()
        .assert_header("content-type", "image/x-icon")
        .assert_header("content-length", &expected_len);

    app.get("/favicon.ico?v=2")
        .await
        .assert_ok()
        .assert_header("content-type", "image/x-icon")
        .assert_header("content-length", &expected_len);

    app.get("/favicon.svg?v=2")
        .await
        .assert_ok()
        .assert_header("content-type", "image/svg+xml");

    app.get("/apple-touch-icon.png?v=2")
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");

    let user = User::factory().create().await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            r#"href="/favicon.ico?v=2""#,
            r#"href="/favicon.svg?v=2""#,
            r#"href="/apple-touch-icon.png?v=2""#,
        ])
        .assert_dont_see_html(r#"href="/favicon.ico" sizes="any""#);

    Ok(())
}
