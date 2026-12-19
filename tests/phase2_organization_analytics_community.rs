use app::http::handlers::{analytics, decks};
use app::models::{
    AiProvider, AiSetting, Deck, DeckStatus, Flashcard, GLOBAL_AI_SETTING_SCOPE, GenerationMode, QuizQuestion,
    QuizSessionLog, ReviewLog, ReviewRating, Source, SourceKind, Tag, User,
};
use app::workflows::GenerateStudyDeck;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::{broadcast, workflow};

#[laravel::test]
async fn analytics_page_computes_streaks_retention_quiz_trend_and_leeches(app: Application) -> laravel::Result<()> {
    let today: laravel::time::civil::Date = "2026-12-13".parse()?;
    let active = vec![
        "2026-12-01".parse()?,
        "2026-12-02".parse()?,
        "2026-12-03".parse()?,
        "2026-12-04".parse()?,
        "2026-12-10".parse()?,
        "2026-12-11".parse()?,
        "2026-12-12".parse()?,
    ];
    assert_eq!(analytics::compute_streaks(&active, today), (3, 4));
    assert_eq!(analytics::compute_streaks(&[], today), (0, 0));

    app.get("/analytics").await.assert_redirect_to("/login");

    let user = User::factory().create().await?;

    // Empty analytics state
    app.get("/analytics")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Analytics/Show")
        .equals("summary.current_streak", 0)
        .equals("summary.longest_streak", 0)
        .equals("summary.total_reviews", 0)
        .has_count("heatmap", 182)
        .has_count("daily_reviews", 30)
        .has_count("quiz_trend", 0)
        .has_count("leeches", 0);

    let active_deck = Deck::factory()
        .for_(Deck::user, &user)
        .state(|d, _| d.title("Active OS Deck"))
        .create()
        .await?;
    let archived_deck = Deck::factory()
        .for_(Deck::user, &user)
        .state(|d, _| d.title("Archived Deck").archived_at(Some(laravel::now())))
        .create()
        .await?;

    let leech_card = Flashcard::factory()
        .for_(Flashcard::deck, &active_deck)
        .state(|c, _| c.front("What is thrashing?"))
        .create()
        .await?;
    let solid_card = Flashcard::factory()
        .for_(Flashcard::deck, &active_deck)
        .state(|c, _| c.front("What is paging?"))
        .create()
        .await?;
    let archived_card = Flashcard::factory()
        .for_(Flashcard::deck, &archived_deck)
        .state(|c, _| c.front("Archived leech"))
        .create()
        .await?;

    let now = laravel::now();
    // Create consecutive streak across yesterday and today, plus an older 3-day streak
    let review_specs = [
        (now.minus(10.days()), &solid_card, &active_deck, ReviewRating::Good),
        (now.minus(9.days()), &solid_card, &active_deck, ReviewRating::Good),
        (now.minus(8.days()), &solid_card, &active_deck, ReviewRating::Easy),
        (now.minus(1.day()), &leech_card, &active_deck, ReviewRating::Again),
        (now.minus(1.day()), &leech_card, &active_deck, ReviewRating::Again),
        (now.clone(), &leech_card, &active_deck, ReviewRating::Again),
        (now.clone(), &leech_card, &active_deck, ReviewRating::Good),
        (now.clone(), &archived_card, &archived_deck, ReviewRating::Again),
        (now.clone(), &archived_card, &archived_deck, ReviewRating::Again),
        (now.clone(), &archived_card, &archived_deck, ReviewRating::Again),
    ];

    for (ts, card, deck, rating) in review_specs {
        create!(ReviewLog {
            user: &user,
            deck: deck.clone(),
            flashcard: card.clone(),
            rating,
            rating_score: rating.score(),
            previous_ease_factor: 2.5,
            new_ease_factor: 2.5,
            previous_interval_days: 0,
            new_interval_days: 1,
            reviewed_at: ts.timestamp(),
        })
        .await?;
    }

    create!(QuizSessionLog {
        user: &user,
        deck: &active_deck,
        total_questions: 10,
        correct_count: 6,
        wrong_count: 4,
        score_percent: 60,
        completed_at: now.minus(1.day()).timestamp(),
    })
    .await?;
    create!(QuizSessionLog {
        user: &user,
        deck: &active_deck,
        total_questions: 10,
        correct_count: 9,
        wrong_count: 1,
        score_percent: 90,
        completed_at: now.timestamp(),
    })
    .await?;

    // 10 total reviews: 4 non-again (40.0% retention); current streak = 2 (yesterday + today), longest = 3
    // Only leech_card appears in leeches (archived_card is in an archived deck, solid_card has 0 again)
    app.get("/analytics")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Analytics/Show")
        .equals("summary.current_streak", 2)
        .equals("summary.longest_streak", 3)
        .equals("summary.total_reviews", 10)
        .equals("summary.reviews_30d", 10)
        .equals("summary.reviewed_today", 5)
        .equals("summary.retention_rate_all", 40.0)
        .equals("summary.total_quizzes", 2)
        .equals("summary.average_quiz_score", 75.0)
        .has_count("quiz_trend", 2)
        .equals("quiz_trend.0.score_percent", 60)
        .equals("quiz_trend.1.score_percent", 90)
        .has_count("leeches", 1)
        .equals("leeches.0.flashcard_id", leech_card.id)
        .equals("leeches.0.again_count", 3)
        .equals("leeches.0.total_reviews", 4);

    Ok(())
}

#[laravel::test]
async fn multi_tagging_works_across_crud_filtering_cloning_and_tag_deletion(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let cloner = User::factory().create().await?;
    let _workflows = workflow::fake();

    let bio = Tag::find_or_create_for_user(owner.id, "Biology").await?.0;
    let chem = Tag::find_or_create_for_user(owner.id, "Chemistry").await?.0;
    let phys = Tag::find_or_create_for_user(owner.id, "Physics").await?.0;
    let other_tag = Tag::find_or_create_for_user(cloner.id, "Foreign").await?.0;

    // Create deck with multiple tags
    app.post("/decks")
        .acting_as(&owner)
        .json(json!({
            "title": "Biochemistry Basics",
            "tag_ids": [bio.id, chem.id],
            "is_public": true,
            "raw_notes": "Enzymes catalyze biochemical reactions."
        }))
        .await
        .assert_redirect();

    let deck = Deck::first_where(Deck::title.eq("Biochemistry Basics"))
        .await?
        .expect("deck created");
    assert_eq!(deck.tag_id, Some(bio.id));

    create!(Flashcard {
        deck: &deck,
        front: "What is an enzyme?",
        back: "A biological catalyst.",
        next_review_at: laravel::now().timestamp(),
    })
    .await?;

    // Show page exposes all tags
    app.get(route!(decks::show, &deck)?)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Decks/Show")
        .has_count("deck_tags", 2)
        .equals("deck_tags.0.id", bio.id)
        .equals("deck_tags.1.id", chem.id);

    // /study/due?tag= matches secondary tag
    app.get(format!("/study/due?tag={}", chem.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("cards", 1)
        .equals("cards.0.deck_title", "Biochemistry Basics");

    // /community?tag= matches secondary tag
    app.get("/community?tag=Chemistry")
        .acting_as(&cloner)
        .await
        .assert_inertia()
        .has_count("decks.data", 1)
        .equals("decks.data.0.id", deck.id)
        .has_count("decks.data.0.tags", 2);

    // Cloning copies all source tags into cloner's account
    app.post(format!("/decks/{}/clones", deck.id))
        .acting_as(&cloner)
        .await
        .assert_redirect();

    let cloned = Deck::first_where(Deck::user_id.eq(cloner.id))
        .await?
        .expect("cloned deck");
    app.get(route!(decks::show, &cloned)?)
        .acting_as(&cloner)
        .await
        .assert_inertia()
        .has_count("deck_tags", 2);

    // Cross-tenant tag_ids rejected
    app.put(route!(decks::update, &deck)?)
        .acting_as(&owner)
        .json(json!({
            "title": "Biochemistry Basics",
            "tag_ids": [other_tag.id]
        }))
        .await
        .assert_invalid(&["tag_ids"]);

    // Update to [bio, phys] then delete bio -> tag_id backfills to phys
    app.put(route!(decks::update, &deck)?)
        .acting_as(&owner)
        .json(json!({
            "title": "Biochemistry Basics",
            "tag_ids": [bio.id, phys.id]
        }))
        .await
        .assert_redirect();

    assert_eq!(Deck::find_or_fail(deck.id).await?.tag_id, Some(bio.id));

    app.delete(format!("/tags/{}", bio.id))
        .acting_as(&owner)
        .from("/dashboard")
        .await
        .assert_redirect_to("/dashboard");

    assert_eq!(Deck::find_or_fail(deck.id).await?.tag_id, Some(phys.id));

    Ok(())
}

#[laravel::test]
async fn starred_cards_and_questions_support_filtering_and_per_user_isolation(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;

    let public_deck = Deck::factory().for_(Deck::user, &owner).public().create().await?;
    let private_deck = Deck::factory().for_(Deck::user, &other).create().await?;

    let card_1 = Flashcard::factory()
        .for_(Flashcard::deck, &public_deck)
        .create()
        .await?;
    let card_2 = Flashcard::factory()
        .for_(Flashcard::deck, &public_deck)
        .create()
        .await?;
    let private_card = Flashcard::factory()
        .for_(Flashcard::deck, &private_deck)
        .create()
        .await?;

    let q_1 = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &public_deck)
        .create()
        .await?;
    let _q_2 = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &public_deck)
        .create()
        .await?;

    // Private non-owner star returns 404
    app.post(format!("/flashcards/{}/star", private_card.id))
        .acting_as(&owner)
        .await
        .assert_not_found();

    // Owner stars card_1 and q_1; other user stars card_2
    app.post(format!("/flashcards/{}/star", card_1.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_json(json!({ "flashcard_id": card_1.id, "starred": true }));

    app.post(format!("/flashcards/{}/star", card_2.id))
        .acting_as(&other)
        .await
        .assert_ok();

    app.post(format!("/quiz-questions/{}/star", q_1.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_json(json!({ "quiz_question_id": q_1.id, "starred": true }));

    // Study starred mode isolates per user
    app.get(format!("/decks/{}/study?mode=starred", public_deck.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("study_mode", "starred")
        .has_count("cards", 1)
        .equals("cards.0.id", card_1.id);

    app.get("/study/due?mode=starred")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("study_mode", "starred")
        .has_count("cards", 1)
        .equals("cards.0.id", card_1.id);

    // Quiz starred mode
    app.get(format!("/decks/{}/quiz?mode=starred", public_deck.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("quiz_mode", "starred")
        .has_count("questions", 1)
        .equals("questions.0.id", q_1.id);

    // Unstar removes card_1
    app.delete(format!("/flashcards/{}/star", card_1.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_json(json!({ "flashcard_id": card_1.id, "starred": false }));

    app.get(format!("/decks/{}/study?mode=starred", public_deck.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("cards", 0);

    Ok(())
}

#[laravel::test]
async fn deck_archive_and_merge_manage_lifecycle_and_due_counts(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    let tag_a = Tag::find_or_create_for_user(user.id, "Alpha").await?.0;
    let tag_b = Tag::find_or_create_for_user(user.id, "Beta").await?.0;

    let mut deck_a = Deck::factory()
        .for_(Deck::user, &user)
        .public()
        .state(|d, _| d.title("Deck A"))
        .create()
        .await?;
    Tag::sync_for_deck(&mut deck_a, std::slice::from_ref(&tag_a)).await?;

    let mut deck_b = Deck::factory()
        .for_(Deck::user, &user)
        .state(|d, _| d.title("Deck B"))
        .create()
        .await?;
    Tag::sync_for_deck(&mut deck_b, std::slice::from_ref(&tag_b)).await?;

    let other_deck = Deck::factory().for_(Deck::user, &other).create().await?;

    Flashcard::factory().for_(Flashcard::deck, &deck_a).create().await?;
    QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck_a)
        .create()
        .await?;
    Flashcard::factory().for_(Flashcard::deck, &deck_b).create().await?;
    QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck_b)
        .create()
        .await?;

    // Archive Deck A -> hidden from active dashboard, community, and due counts
    app.post(format!("/decks/{}/archive", deck_a.id))
        .acting_as(&user)
        .from("/dashboard")
        .await
        .assert_redirect_to("/dashboard");

    let archived_dashboard = app.get("/dashboard").acting_as(&user).await.assert_inertia();
    archived_dashboard.has_count("decks", 1).equals("decks.0.id", deck_b.id);
    archived_dashboard
        .load_deferred_props()
        .await
        .equals("stats.total_decks", 1)
        .equals("stats.archived_decks_count", 1)
        .equals("stats.total_due_cards", 1);

    app.get("/community")
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("decks.data", 0);

    app.get("/dashboard?archived=1")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("showing_archived", true)
        .has_count("decks", 1)
        .equals("decks.0.id", deck_a.id);

    // Restore Deck A
    app.delete(format!("/decks/{}/archive", deck_a.id))
        .acting_as(&user)
        .from("/dashboard?archived=1")
        .await
        .assert_redirect_to("/dashboard?archived=1");

    let restored_dashboard = app.get("/dashboard").acting_as(&user).await.assert_inertia();
    restored_dashboard.has_count("decks", 2);
    restored_dashboard
        .load_deferred_props()
        .await
        .equals("stats.total_due_cards", 2);

    // Merge validation: cannot merge another user's deck or < 2 decks
    app.post("/decks/merge")
        .acting_as(&user)
        .json(json!({
            "title": "Invalid Merge",
            "deck_ids": [deck_a.id]
        }))
        .await
        .assert_invalid(&["deck_ids"]);

    app.post("/decks/merge")
        .acting_as(&user)
        .json(json!({
            "title": "Cross Tenant Merge",
            "deck_ids": [deck_a.id, other_deck.id]
        }))
        .await
        .assert_invalid(&["deck_ids"]);

    // Merge keeping originals
    app.post("/decks/merge")
        .acting_as(&user)
        .json(json!({
            "title": "Merged Study Pack",
            "description": "Combined",
            "deck_ids": [deck_a.id, deck_b.id],
            "delete_originals": false
        }))
        .await
        .assert_redirect();

    let merged = Deck::first_where(Deck::title.eq("Merged Study Pack"))
        .await?
        .expect("merged deck created");
    assert_eq!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(merged.id))
            .count()
            .await?,
        2
    );
    assert_eq!(
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(merged.id))
            .count()
            .await?,
        2
    );
    app.get(route!(decks::show, &merged)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("deck_tags", 2);

    // Merge deleting originals
    app.post("/decks/merge")
        .acting_as(&user)
        .json(json!({
            "title": "Final Merged Pack",
            "deck_ids": [deck_a.id, deck_b.id],
            "delete_originals": true
        }))
        .await
        .assert_redirect();

    app.assert_database_missing("decks", json!({ "id": deck_a.id })).await;
    app.assert_database_missing("decks", json!({ "id": deck_b.id })).await;
    app.assert_database_has("decks", json!({ "title": "Final Merged Pack" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn append_sources_and_generate_missing_mode_preserve_existing_items(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::Ollama,
        ollama_base_url: "http://127.0.0.1:11434",
        default_model: "llama3.2",
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    let mut deck = Deck::factory()
        .for_(Deck::user, &user)
        .state(|d, _| d.generation_mode(GenerationMode::FlashcardsOnly))
        .create()
        .await?;

    let initial_source = create!(Source {
        deck: &deck,
        kind: SourceKind::Paste,
        raw_text: Some("Virtual memory maps virtual addresses to physical frames.".to_owned()),
    })
    .await?;

    let existing_card = create!(Flashcard {
        deck: &deck,
        source_chunk_index: 0,
        front: "What does virtual memory map?",
        back: "Virtual addresses to physical page frames.",
        next_review_at: laravel::now().timestamp(),
    })
    .await?;

    // Missing-mode endpoint rejects GenerationMode::Both
    app.post(format!("/decks/{}/generations", deck.id))
        .acting_as(&user)
        .json(json!({ "mode": "both" }))
        .await
        .assert_invalid(&["mode"]);

    // HTTP trigger for missing quiz mode with faked workflow
    {
        let workflows = workflow::fake();
        app.post(format!("/decks/{}/generations", deck.id))
            .acting_as(&user)
            .json(json!({ "mode": "quiz_only" }))
            .await
            .assert_redirect();

        workflows.assert_started_where::<GenerateStudyDeck>(|run| {
            run.deck_id == deck.id && run.append && run.mode_override == Some(GenerationMode::QuizOnly)
        });
    }

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.generation_mode, GenerationMode::Both);

    // Execute missing-mode workflow directly and confirm existing flashcard is preserved
    let quiz_response = json!({
        "flashcards": [],
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "Which unit translates virtual pages to physical frames?",
                "options": ["MMU", "ALU", "DMA", "BIOS"],
                "correct_index": 0,
                "rationale": "The Memory Management Unit handles address translation."
            }
        ]
    });

    {
        let _http = client::fake()
            .with(
                "http://127.0.0.1:11434/api/chat",
                json!({ "message": { "content": quiz_response.to_string() } }),
            )
            .prevent_stray_requests();
        let _broadcasts = broadcast::fake();

        let run = app
            .workflow(GenerateStudyDeck {
                deck_id: deck.id,
                user_id: user.id,
                append: true,
                mode_override: Some(GenerationMode::QuizOnly),
                source_ids: Vec::new(),
            })
            .await;
        run.assert_completed();
    }

    app.assert_database_has("flashcards", json!({ "id": existing_card.id }))
        .await;
    assert_eq!(
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(deck.id))
            .count()
            .await?,
        1
    );

    // Append new notes via HTTP
    {
        let workflows = workflow::fake();
        app.post(format!("/decks/{}/sources", deck.id))
            .acting_as(&user)
            .form([(
                "raw_notes",
                "TLB caches recent page table translations to speed up memory access.",
            )])
            .await
            .assert_redirect();

        let newest_source = Source::query()
            .filter(Source::deck_id.eq(deck.id) & Source::id.ne(initial_source.id))
            .first()
            .await?
            .expect("appended source created");

        workflows.assert_started_where::<GenerateStudyDeck>(|run| {
            run.deck_id == deck.id && run.append && run.source_ids == vec![newest_source.id]
        });

        // Reset deck to Ready before direct workflow run
        update!(deck {
            status: DeckStatus::Pending,
        })
        .await?;

        let append_response = json!({
            "flashcards": [
                {
                    "front": "What does virtual memory map?",
                    "back": "Virtual addresses to physical page frames."
                },
                {
                    "front": "What is the role of the TLB?",
                    "back": "It caches recent virtual-to-physical page translations."
                }
            ],
            "quiz_questions": []
        });

        let _http = client::fake()
            .with(
                "http://127.0.0.1:11434/api/chat",
                json!({ "message": { "content": append_response.to_string() } }),
            )
            .prevent_stray_requests();
        let _broadcasts = broadcast::fake();

        let run = app
            .workflow(GenerateStudyDeck {
                deck_id: deck.id,
                user_id: user.id,
                append: true,
                mode_override: Some(GenerationMode::Both),
                source_ids: vec![newest_source.id],
            })
            .await;
        run.assert_completed();
    }

    // Existing card kept + duplicate skipped + new TLB card added => 2 flashcards total
    app.assert_database_has("flashcards", json!({ "id": existing_card.id }))
        .await;
    assert_eq!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(deck.id))
            .count()
            .await?,
        2
    );

    Ok(())
}

#[laravel::test]
async fn community_bookmarks_and_unlisted_share_links_enforce_access_control(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let visitor = User::factory().create().await?;

    let public_deck = Deck::factory().for_(Deck::user, &owner).public().create().await?;
    let private_deck = Deck::factory().for_(Deck::user, &owner).create().await?;
    let private_card = Flashcard::factory()
        .for_(Flashcard::deck, &private_deck)
        .create()
        .await?;
    let private_question = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &private_deck)
        .create()
        .await?;

    // Cannot bookmark a private deck
    app.post(format!("/decks/{}/bookmark", private_deck.id))
        .acting_as(&owner)
        .await
        .assert_forbidden();

    app.post(format!("/decks/{}/bookmark", private_deck.id))
        .acting_as(&visitor)
        .await
        .assert_not_found();

    // Visitor bookmarks public deck and filters /community?saved=1
    app.post(format!("/decks/{}/bookmark", public_deck.id))
        .acting_as(&visitor)
        .await
        .assert_ok()
        .assert_json(json!({ "deck_id": public_deck.id, "bookmarked": true }));

    app.get("/community?saved=1")
        .acting_as(&visitor)
        .await
        .assert_inertia()
        .equals("saved_public_decks_count", 1)
        .has_count("decks.data", 1)
        .equals("decks.data.0.id", public_deck.id)
        .equals("decks.data.0.is_bookmarked", true);

    app.delete(format!("/decks/{}/bookmark", public_deck.id))
        .acting_as(&visitor)
        .await
        .assert_ok()
        .assert_json(json!({ "deck_id": public_deck.id, "bookmarked": false }));

    app.get("/community?saved=1")
        .acting_as(&visitor)
        .await
        .assert_inertia()
        .equals("saved_public_decks_count", 0)
        .has_count("decks.data", 0);

    // Unlisted share link on private deck
    app.post(format!("/decks/{}/share-link", private_deck.id))
        .acting_as(&visitor)
        .await
        .assert_not_found();

    let private_deck_url = format!("/decks/{}", private_deck.id);
    app.post(format!("/decks/{}/share-link", private_deck.id))
        .acting_as(&owner)
        .from(&private_deck_url)
        .await
        .assert_redirect();

    let token = Deck::find_or_fail(private_deck.id)
        .await?
        .share_token
        .expect("share token generated");

    // Non-owner without visiting /s/{token} still gets 404
    app.get(route!(decks::show, &private_deck)?)
        .acting_as(&visitor)
        .await
        .assert_not_found();

    // Non-owner visits /s/{token} -> granted session access to view, study, review, star, quiz, export, clone
    let share_res = app.get(format!("/s/{token}")).acting_as(&visitor).await;
    share_res.assert_redirect();

    app.get(route!(decks::show, &private_deck)?)
        .acting_as(&visitor)
        .with_cookies_from(&share_res)
        .await
        .assert_inertia()
        .component("Decks/Show")
        .equals("via_share_link", true)
        .equals("share_token", serde_json::Value::Null)
        .equals("can.update", false)
        .equals("can.duplicate", true);

    app.get(format!("/decks/{}/study", private_deck.id))
        .acting_as(&visitor)
        .with_cookies_from(&share_res)
        .await
        .assert_ok();

    app.post(format!("/flashcards/{}/reviews", private_card.id))
        .acting_as(&visitor)
        .with_cookies_from(&share_res)
        .json(json!({ "rating": "good" }))
        .await
        .assert_ok();

    app.post(format!("/flashcards/{}/star", private_card.id))
        .acting_as(&visitor)
        .with_cookies_from(&share_res)
        .await
        .assert_ok();

    app.post(format!("/quiz-questions/{}/star", private_question.id))
        .acting_as(&visitor)
        .with_cookies_from(&share_res)
        .await
        .assert_ok();

    app.get(format!("/decks/{}/quiz", private_deck.id))
        .acting_as(&visitor)
        .with_cookies_from(&share_res)
        .await
        .assert_ok();

    app.get(format!("/decks/{}/cards/export", private_deck.id))
        .acting_as(&visitor)
        .with_cookies_from(&share_res)
        .await
        .assert_ok();

    // Still cannot edit or delete via share token
    app.put(route!(decks::update, &private_deck)?)
        .acting_as(&visitor)
        .with_cookies_from(&share_res)
        .json(json!({ "title": "Hijacked" }))
        .await
        .assert_not_found();

    // Revoking link invalidates both /s/{token} and the old session token
    app.delete(format!("/decks/{}/share-link", private_deck.id))
        .acting_as(&owner)
        .from(&private_deck_url)
        .await
        .assert_redirect();

    app.get(format!("/s/{token}"))
        .acting_as(&visitor)
        .await
        .assert_not_found();

    app.get(route!(decks::show, &private_deck)?)
        .acting_as(&visitor)
        .with_cookies_from(&share_res)
        .await
        .assert_not_found();

    Ok(())
}
