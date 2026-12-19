use app::http::handlers::{dashboard, decks};
use app::models::{Deck, DeckStatus, Flashcard, QuizQuestion, QuizSessionLog, ReviewLog, ReviewRating, Source, User};
use app::workflows::GenerateStudyDeck;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{db, storage, workflow};

#[laravel::test]
async fn users_can_create_and_view_a_deck(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let workflows = workflow::fake();

    app.get("/decks/create")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Decks/Create")
        .equals("ai_configured", true)
        .missing("default_model")
        .missing("default_provider");

    app.post("/decks")
        .acting_as(&user)
        .from("/decks/create")
        .form([("title", ""), ("raw_notes", "")])
        .await
        .assert_invalid(&["title", "raw_notes"]);

    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "Distributed Systems"),
            ("description", "Consensus and replication"),
            (
                "raw_notes",
                "Raft splits consensus into leader election and log replication.",
            ),
        ])
        .await
        .assert_redirect();

    let deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("Distributed Systems"))
        .await?
        .expect("deck created");

    assert_eq!(deck.description.as_deref(), Some("Consensus and replication"));
    assert_eq!(deck.status, DeckStatus::Pending);
    workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == deck.id && run.user_id == user.id);

    app.get(route!(decks::show, &deck)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Decks/Show")
        .equals("deck.id", deck.id)
        .equals("deck.title", "Distributed Systems");

    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Dashboard")
        .equals("decks.0.id", deck.id)
        .equals("decks.0.title", "Distributed Systems");

    Ok(())
}

#[laravel::test]
async fn users_can_update_their_deck(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = create!(Deck {
        user: &user,
        title: "Original Title",
        description: Some("Original notes".to_owned()),
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let deck_url = route!(decks::show, &deck)?;

    app.put(&deck_url)
        .acting_as(&user)
        .from(&deck_url)
        .form([("title", "Updated Title"), ("description", "Updated notes")])
        .await
        .assert_redirect_to(&deck_url);

    let updated = Deck::find_or_fail(deck.id).await?;
    assert_eq!(updated.title, "Updated Title");
    assert_eq!(updated.description.as_deref(), Some("Updated notes"));

    app.put(&deck_url)
        .acting_as(&user)
        .from("/dashboard")
        .form([("title", "Cleared Description"), ("description", "   ")])
        .await
        .assert_redirect_to("/dashboard");

    let cleared = Deck::find_or_fail(deck.id).await?;
    assert_eq!(cleared.title, "Cleared Description");
    assert_eq!(cleared.description, None);

    app.put(&deck_url)
        .acting_as(&user)
        .from(&deck_url)
        .form([("title", "   ")])
        .await
        .assert_invalid(&["title"]);

    let unchanged = Deck::find_or_fail(deck.id).await?;
    assert_eq!(unchanged.title, "Cleared Description");

    Ok(())
}

#[laravel::test]
async fn users_can_delete_a_deck_with_related_records_and_source_files(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let workflows = workflow::fake();
    let user = User::factory().create().await?;

    app.post("/decks")
        .acting_as(&user)
        .form([("title", "Networking Notes")])
        .attach(
            "source_file",
            Attachment::from_data(b"TCP uses a three-way handshake.".to_vec(), "tcp.txt"),
        )
        .await
        .assert_redirect();

    let deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("Networking Notes"))
        .await?
        .expect("uploaded deck created");
    workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == deck.id);

    let source = Source::query()
        .filter(Source::deck_id.eq(deck.id))
        .first_or_fail()
        .await?;
    let stored_path = source.storage_path.clone().expect("source storage path");
    disk.assert_exists(&stored_path).await;

    let now = laravel::now().timestamp();
    let card = create!(Flashcard {
        deck: &deck,
        source_chunk_index: 0,
        front: "What handshake does TCP use?",
        back: "SYN, SYN-ACK, ACK",
        next_review_at: now,
    })
    .await?;

    let question = create!(QuizQuestion {
        deck: &deck,
        source_chunk_index: 0,
        question: "Which layer is TCP in?",
        options: db::Json(vec!["Transport".to_owned(), "Network".to_owned()]),
        correct_index: 0,
        rationale: "TCP operates at the transport layer.".to_owned(),
    })
    .await?;

    let review_log = create!(ReviewLog {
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

    let quiz_log = create!(QuizSessionLog {
        user: &user,
        deck: &deck,
        total_questions: 1,
        correct_count: 1,
        wrong_count: 0,
        score_percent: 100,
        completed_at: now,
    })
    .await?;

    app.delete(route!(decks::destroy, &deck)?)
        .acting_as(&user)
        .header("x-inertia", "true")
        .await
        .assert_status(303)
        .assert_redirect_to(route!(dashboard::show)?);

    app.assert_database_missing("decks", json!({ "id": deck.id })).await;
    app.assert_database_missing("sources", json!({ "id": source.id })).await;
    app.assert_database_missing("flashcards", json!({ "id": card.id }))
        .await;
    app.assert_database_missing("quiz_questions", json!({ "id": question.id }))
        .await;
    app.assert_database_missing("review_logs", json!({ "id": review_log.id }))
        .await;
    app.assert_database_missing("quiz_session_logs", json!({ "id": quiz_log.id }))
        .await;
    disk.assert_missing(&stored_path).await;

    Ok(())
}

#[laravel::test]
async fn users_cannot_update_or_delete_another_users_deck(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let deck = create!(Deck {
        user: &owner,
        title: "Private Deck",
        description: Some("Owner only".to_owned()),
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    app.put(route!(decks::update, &deck)?)
        .acting_as(&other)
        .form([("title", "Hijacked")])
        .await
        .assert_not_found();

    app.delete(route!(decks::destroy, &deck)?)
        .acting_as(&other)
        .await
        .assert_not_found();

    let preserved = Deck::find_or_fail(deck.id).await?;
    assert_eq!(preserved.title, "Private Deck");
    assert_eq!(preserved.description.as_deref(), Some("Owner only"));

    Ok(())
}

#[laravel::test]
async fn guests_cannot_create_update_or_delete_decks(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &owner).create().await?;

    app.post("/decks")
        .json(json!({ "title": "Guest Deck", "raw_notes": "Notes" }))
        .await
        .assert_unauthorized();

    app.put(route!(decks::update, &deck)?)
        .json(json!({ "title": "Guest Edit" }))
        .await
        .assert_unauthorized();

    app.delete(route!(decks::destroy, &deck)?)
        .header("accept", "application/json")
        .await
        .assert_unauthorized();

    app.assert_database_has("decks", json!({ "id": deck.id })).await;

    Ok(())
}

#[laravel::test]
async fn dashboard_aggregates_due_cards_across_multiple_decks(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let now = laravel::now();
    let due_ts = now.minus(1.hours()).timestamp();
    let future_ts = now.plus(2.days()).timestamp();

    let empty_deck = create!(Deck {
        user: &user,
        title: "Empty Deck",
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let mixed_deck = create!(Deck {
        user: &user,
        title: "Mixed Deck",
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    create!(Flashcard {
        deck: &mixed_deck,
        front: "Due 1",
        back: "Ans 1",
        next_review_at: due_ts,
    })
    .await?;
    create!(Flashcard {
        deck: &mixed_deck,
        front: "Due 2",
        back: "Ans 2",
        next_review_at: due_ts,
    })
    .await?;
    create!(Flashcard {
        deck: &mixed_deck,
        front: "Future 1",
        back: "Ans 3",
        next_review_at: future_ts,
    })
    .await?;

    let page = app.get("/dashboard").acting_as(&user).await.assert_inertia();
    page.component("Dashboard")
        .has_count("decks", 2)
        .equals("decks.0.id", mixed_deck.id)
        .equals("decks.0.total_cards", 3)
        .equals("decks.0.due_cards", 2)
        .equals("decks.1.id", empty_deck.id)
        .equals("decks.1.total_cards", 0)
        .equals("decks.1.due_cards", 0);

    page.load_deferred_props()
        .await
        .equals("stats.total_decks", 2)
        .equals("stats.total_due_cards", 2);

    Ok(())
}

#[laravel::test]
async fn deck_retry_only_restarts_failed_decks(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let workflows = workflow::fake();

    let ready_deck = create!(Deck {
        user: &user,
        title: "Ready Deck",
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let failed_deck = create!(Deck {
        user: &user,
        title: "Failed Deck",
        model_name: "llama3.2",
        status: DeckStatus::Failed,
        total_chunks: 1,
        completed_chunks: 0,
        error_message: Some("Timed out".to_owned()),
    })
    .await?;

    app.post(format!("/decks/{}/retries", ready_deck.id))
        .acting_as(&user)
        .await
        .assert_redirect_to(route!(decks::show, &ready_deck)?);

    let ready_after = Deck::find_or_fail(ready_deck.id).await?;
    assert_eq!(ready_after.status, DeckStatus::Ready);
    workflows.assert_nothing_started();

    app.post(format!("/decks/{}/retries", failed_deck.id))
        .acting_as(&user)
        .await
        .assert_redirect_to(route!(decks::show, &failed_deck)?);

    let failed_after = Deck::find_or_fail(failed_deck.id).await?;
    assert_eq!(failed_after.status, DeckStatus::Pending);
    assert_eq!(failed_after.error_message, None);
    workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == failed_deck.id);

    Ok(())
}

fn extract_meta_csrf_token(html: &str) -> Option<String> {
    let marker = r#"<meta name="csrf-token" content=""#;
    let start = html.find(marker)? + marker.len();
    let end = html[start..].find('"')?;
    let token = &html[start..start + end];
    (!token.is_empty()).then(|| token.to_owned())
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(byte) = u8::from_str_radix(hex_str, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn extract_raw_cookie(response: &laravel::testing::TestResponse, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    response
        .headers()
        .get_all(laravel::http::header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .find_map(|header_value| {
            let pair = header_value.split(';').next()?.trim();
            pair.strip_prefix(&prefix).map(percent_decode)
        })
}

fn reverb_broadcast_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("BROADCAST_CONNECTION", "reverb"),
            ("REVERB_APP_ID", "gabayai-test"),
            ("REVERB_APP_KEY", "gabayai-test-key"),
            ("REVERB_APP_SECRET", "gabayai-test-secret"),
        ])
        .create()
}

#[laravel::test(app = reverb_broadcast_app)]
async fn deck_page_exposes_csrf_token_and_authorizes_private_broadcast_channel_over_plain_http(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = create!(Deck {
        user: &user,
        title: "Broadcast Auth Deck",
        model_name: "llama3.2",
        status: DeckStatus::Processing,
        total_chunks: 2,
        completed_chunks: 0,
    })
    .await?;

    let page = app.get(route!(decks::show, &deck)?).acting_as(&user).await;
    page.assert_ok();

    let html = page.text();
    let csrf_token = extract_meta_csrf_token(&html).expect("csrf-token meta tag present and non-empty");
    let xsrf_token = extract_raw_cookie(&page, "XSRF-TOKEN").expect("XSRF-TOKEN cookie present");
    let channel_name = format!("private-decks.{}", deck.id);

    app.post("/broadcasting/auth")
        .acting_as(&user)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .form([("socket_id", "123.456"), ("channel_name", channel_name.as_str())])
        .await
        .assert_status(419);

    let meta_auth = app
        .post("/broadcasting/auth")
        .acting_as(&user)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .header("x-csrf-token", &csrf_token)
        .form([("socket_id", "123.456"), ("channel_name", channel_name.as_str())])
        .await;
    meta_auth.assert_ok();
    assert!(
        meta_auth.json().get("auth").and_then(|v| v.as_str()).is_some(),
        "expected auth signature in response: {}",
        meta_auth.text()
    );

    let xsrf_auth = app
        .post("/broadcasting/auth")
        .acting_as(&user)
        .with_cookies_from(&page)
        .header("sec-fetch-site", "cross-site")
        .header("x-xsrf-token", &xsrf_token)
        .form([("socket_id", "123.456"), ("channel_name", channel_name.as_str())])
        .await;
    xsrf_auth.assert_ok();
    assert!(
        xsrf_auth.json().get("auth").and_then(|v| v.as_str()).is_some(),
        "expected auth signature in response: {}",
        xsrf_auth.text()
    );

    Ok(())
}
