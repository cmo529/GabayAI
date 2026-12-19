use app::http::handlers::decks;
use app::models::{Deck, DeckStatus, Flashcard, QuizQuestion, QuizQuestionType, Tag, User};
use laravel::db;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn users_can_export_cards_as_csv_tsv_and_anki_respecting_share_tokens(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let stranger = User::factory().create().await?;

    let (tag, _) = Tag::find_or_create_for_user(owner.id, "Operating Systems").await?;
    let mut deck = create!(Deck {
        user: &owner,
        tag_id: Some(tag.id),
        title: "Virtual Memory",
        description: Some("Paging and TLB".to_owned()),
        is_public: false,
        share_token: Some("share-csv-token-123".to_owned()),
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;
    Tag::sync_for_deck(&mut deck, &[tag]).await?;

    let now = laravel::now().timestamp();
    create!(Flashcard {
        deck: &deck,
        source_chunk_index: 0,
        source_citation: Some("Slide 4".to_owned()),
        front: "What is a \"TLB\", really?".to_owned(),
        back: "Translation Lookaside Buffer\nCaches page table entries".to_owned(),
        hint: Some("Hardware cache".to_owned()),
        explanation: Some("Speeds up virtual-to-physical translation.".to_owned()),
        next_review_at: now,
    })
    .await?;

    // CSV export
    let csv_res = app
        .get(format!("/decks/{}/cards/export?format=csv", deck.id))
        .acting_as(&owner)
        .await;
    csv_res
        .assert_ok()
        .assert_download("virtual-memory-cards.csv")
        .assert_header_contains("content-type", "text/csv");
    let csv_text = csv_res.text();
    assert!(csv_text.starts_with("front,back,hint,explanation,source_citation\n"));
    assert!(csv_text.contains("\"What is a \"\"TLB\"\", really?\""));
    assert!(csv_text.contains("\"Translation Lookaside Buffer\nCaches page table entries\""));
    assert!(csv_text.contains("Slide 4"));

    // Standard TSV export
    let tsv_res = app
        .get(format!("/decks/{}/cards/export?format=tsv", deck.id))
        .acting_as(&owner)
        .await;
    tsv_res
        .assert_ok()
        .assert_download("virtual-memory-cards.tsv")
        .assert_header_contains("content-type", "text/tab-separated-values");
    assert!(
        tsv_res
            .text()
            .starts_with("front\tback\thint\texplanation\tsource_citation\n")
    );

    // Anki TSV export includes Anki header directives and tag column
    let anki_res = app
        .get(format!("/decks/{}/cards/export?format=anki", deck.id))
        .acting_as(&owner)
        .await;
    anki_res
        .assert_ok()
        .assert_download("virtual-memory-anki.tsv")
        .assert_header_contains("content-type", "text/tab-separated-values");
    let anki_text = anki_res.text();
    assert!(anki_text.starts_with("#separator:tab\n#html:false\n#tags column:3\n"));
    assert!(anki_text.contains("Operating_Systems"));

    // Private deck export blocked for stranger, allowed via share token
    app.get(format!("/decks/{}/cards/export?format=csv", deck.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();

    let grant_res = app.get("/s/share-csv-token-123").acting_as(&viewer).await;
    grant_res.assert_redirect();

    app.get(format!("/decks/{}/cards/export?format=anki", deck.id))
        .acting_as(&viewer)
        .with_cookies_from(&grant_res)
        .await
        .assert_ok();

    // Unsupported format returns 422
    app.get(format!("/decks/{}/cards/export?format=xlsx", deck.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_invalid(&["format"]);

    Ok(())
}

#[laravel::test]
async fn users_can_import_csv_tsv_and_anki_into_existing_and_new_decks(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let target_deck = Deck::factory().for_(Deck::user, &owner).create().await?;

    // 1. Upload headered CSV with quoted multiline cells into existing deck
    let csv_payload = concat!(
        "\u{feff}Question,Answer,Hint,Notes,Source\n",
        "\"What is \"\"paging\"\"?\",\"Fixed-size memory blocks\nManaged by OS\",\"Frames\",,\"Page 12\"\n",
        "What is a page fault?,Trap raised when page is not in RAM,MMU,Triggers disk load,Page 13\n"
    );

    app.post(format!("/decks/{}/cards/import", target_deck.id))
        .acting_as(&owner)
        .attach(
            "cards_file",
            Attachment::from_data(csv_payload.as_bytes().to_vec(), "os-cards.csv"),
        )
        .await
        .assert_redirect_to(route!(decks::show, &target_deck)?);

    // 2. Paste Anki directives TSV into existing deck
    let anki_paste = concat!(
        "#separator:tab\n",
        "#html:false\n",
        "#tags column:3\n",
        "What is thrashing?\tExcessive paging over useful work\tOS Memory\n"
    );

    app.post(format!("/decks/{}/cards/import", target_deck.id))
        .acting_as(&owner)
        .form([("cards_text", anki_paste)])
        .await
        .assert_redirect_to(route!(decks::show, &target_deck)?);

    let cards = Flashcard::query()
        .filter(Flashcard::deck_id.eq(target_deck.id))
        .order_by(Flashcard::id.asc())
        .get()
        .await?;
    assert_eq!(cards.len(), 3);
    assert_eq!(cards[0].front, "What is \"paging\"?");
    assert_eq!(cards[0].back, "Fixed-size memory blocks\nManaged by OS");
    assert_eq!(cards[0].hint.as_deref(), Some("Frames"));
    assert_eq!(cards[0].source_citation.as_deref(), Some("Page 12"));
    assert_eq!(cards[2].front, "What is thrashing?");
    assert_eq!(cards[2].back, "Excessive paging over useful work");

    // 3. Import TSV file as a brand-new deck using filename stem
    let tsv_payload = "What is DMA?\tDirect Memory Access\nWhat is IRQ?\tInterrupt Request\n";
    app.post("/decks/import")
        .acting_as(&owner)
        .attach(
            "cards_file",
            Attachment::from_data(tsv_payload.as_bytes().to_vec(), "hardware_basics-anki.tsv"),
        )
        .await
        .assert_redirect();

    let imported_deck = Deck::first_where(Deck::user_id.eq(owner.id) & Deck::title.eq("hardware basics"))
        .await?
        .expect("TSV imported deck created");
    assert_eq!(imported_deck.model_name, "tsv-import");
    assert_eq!(imported_deck.status, DeckStatus::Ready);

    let new_cards_count = Flashcard::query()
        .filter(Flashcard::deck_id.eq(imported_deck.id))
        .count()
        .await?;
    assert_eq!(new_cards_count, 2);

    // Non-owner cannot import into target_deck
    app.post(format!("/decks/{}/cards/import", target_deck.id))
        .acting_as(&other)
        .form([("cards_text", "Q\tA\n")])
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn print_study_sheet_renders_and_enforces_view_with_token(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let stranger = User::factory().create().await?;

    let deck = create!(Deck {
        user: &owner,
        title: "Printable Chemistry",
        is_public: false,
        share_token: Some("print-share-token-xyz".to_owned()),
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    create!(Flashcard {
        deck: &deck,
        front: "Avogadro constant?".to_owned(),
        back: "$6.022 \\times 10^{23}$".to_owned(),
        next_review_at: laravel::now().timestamp(),
    })
    .await?;

    create!(QuizQuestion {
        deck: &deck,
        question_type: QuizQuestionType::ShortAnswer,
        question: "Symbol for Sodium?".to_owned(),
        options: db::Json(vec![]),
        correct_index: 0,
        accepted_answers: db::Json(vec!["Na".to_owned()]),
        rationale: "From Latin natrium.".to_owned(),
    })
    .await?;

    app.get(format!("/decks/{}/print", deck.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Decks/Print")
        .equals("deck.title", "Printable Chemistry")
        .has_count("flashcards", 1)
        .has_count("quiz_questions", 1);

    app.get(format!("/decks/{}/print", deck.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();

    let grant = app.get("/s/print-share-token-xyz").acting_as(&viewer).await;
    grant.assert_redirect();

    app.get(format!("/decks/{}/print", deck.id))
        .acting_as(&viewer)
        .with_cookies_from(&grant)
        .await
        .assert_inertia()
        .component("Decks/Print")
        .equals("deck.id", deck.id);

    Ok(())
}

#[laravel::test]
async fn pwa_manifest_service_worker_and_icons_are_served_cleanly(app: Application) -> laravel::Result<()> {
    let manifest_res = app.get("/manifest.webmanifest").await;
    manifest_res.assert_ok();
    let manifest: serde_json::Value = serde_json::from_str(&manifest_res.text())?;
    assert_eq!(manifest["name"], "GabayAI");
    assert_eq!(manifest["start_url"], "/dashboard");
    assert_eq!(manifest["display"], "standalone");

    let sw_res = app.get("/sw.js").await;
    sw_res.assert_ok();
    assert!(sw_res.text().contains("gabayai-assets-v1"));
    assert!(sw_res.text().contains("CLEAR_USER_CACHES"));

    app.get("/icons/icon-192.png")
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");
    app.get("/icons/icon-512.png")
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");
    app.get("/icons/icon-maskable-512.png")
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");

    let user = User::factory().create().await?;
    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see_html(r#"<link rel="manifest" href="/manifest.webmanifest">"#);

    Ok(())
}

#[laravel::test]
async fn dashboard_paginates_and_filters_decks_while_keeping_stats_accurate(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (rust_tag, _) = Tag::find_or_create_for_user(user.id, "Rust").await?;

    let mut tagged_ids = Vec::new();
    for idx in 1..=15 {
        let is_public = idx % 2 == 0;
        let mut deck = create!(Deck {
            user: &user,
            tag_id: if idx <= 3 { Some(rust_tag.id) } else { None },
            title: format!("Study Deck {idx:02}"),
            is_public,
            model_name: "llama3.2",
            status: DeckStatus::Ready,
            total_chunks: 1,
            completed_chunks: 1,
        })
        .await?;
        if idx <= 3 {
            Tag::sync_for_deck(&mut deck, std::slice::from_ref(&rust_tag)).await?;
            tagged_ids.push(deck.id);
        }
    }

    // Archived deck should not be included in active pages or total_decks
    create!(Deck {
        user: &user,
        title: "Archived Old Deck",
        archived_at: Some(laravel::now().timestamp()),
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let page1 = app.get("/dashboard").acting_as(&user).await.assert_inertia();
    page1
        .component("Dashboard")
        .has_count("decks", 12)
        .equals("decks_pagination.total", 15)
        .equals("decks_pagination.current_page", 1)
        .equals("decks_pagination.last_page", 2);
    page1
        .load_deferred_props()
        .await
        .equals("stats.total_decks", 15)
        .equals("stats.archived_decks_count", 1);

    let page2 = app.get("/dashboard?page=2").acting_as(&user).await.assert_inertia();
    page2.has_count("decks", 3).equals("decks_pagination.current_page", 2);

    // Tag filter + search + visibility filter on dashboard
    let tagged_page = app
        .get(format!("/dashboard?tag={}", rust_tag.id))
        .acting_as(&user)
        .await
        .assert_inertia();
    tagged_page.has_count("decks", 3).equals("decks_pagination.total", 3);
    tagged_page.load_deferred_props().await.equals("stats.total_decks", 15);

    app.get("/dashboard?q=Deck%2015")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("decks", 1)
        .equals("decks.0.title", "Study Deck 15");

    app.get("/dashboard?visibility=public")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("decks_pagination.total", 7);

    Ok(())
}

#[laravel::test]
async fn community_cards_sort_orders_globally_across_sql_pagination_pages(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let now = laravel::now().timestamp();

    // Create 14 public decks with increasing item counts (0..=13) in creation order;
    // SQL sort by cards DESC must put deck with 13 items first and 0 items on page 2.
    for count in 0..14 {
        let deck = create!(Deck {
            user: &owner,
            title: format!("Ranked Deck {count:02}"),
            is_public: true,
            model_name: "llama3.2",
            status: DeckStatus::Ready,
            total_chunks: 1,
            completed_chunks: 1,
        })
        .await?;

        for c in 0..count {
            create!(Flashcard {
                deck: &deck,
                front: format!("Q {count}-{c}"),
                back: format!("A {count}-{c}"),
                next_review_at: now,
            })
            .await?;
        }
    }

    let page1 = app
        .get("/community?sort=cards&page=1")
        .acting_as(&viewer)
        .await
        .assert_inertia();
    page1
        .component("Decks/PublicIndex")
        .has_count("decks.data", 12)
        .equals("decks.total", 14)
        .equals("decks.data.0.title", "Ranked Deck 13")
        .equals("decks.data.0.total_cards", 13)
        .equals("decks.data.11.title", "Ranked Deck 02")
        .equals("decks.data.11.total_cards", 2);

    let page2 = app
        .get("/community?sort=cards&page=2")
        .acting_as(&viewer)
        .await
        .assert_inertia();
    page2
        .has_count("decks.data", 2)
        .equals("decks.data.0.title", "Ranked Deck 01")
        .equals("decks.data.0.total_cards", 1)
        .equals("decks.data.1.title", "Ranked Deck 00")
        .equals("decks.data.1.total_cards", 0);

    Ok(())
}
