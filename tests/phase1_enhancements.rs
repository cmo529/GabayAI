use app::models::{
    AiProvider, AiSetting, Deck, DeckStatus, Flashcard, FlashcardProgress, GLOBAL_AI_SETTING_SCOPE,
    QuizExplanationCache, QuizQuestion, QuizQuestionType, Tag, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn deck_owner_can_crud_flashcards_and_non_owners_are_blocked(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let private_deck = Deck::factory().for_(Deck::user, &owner).create().await?;
    let public_deck = Deck::factory().for_(Deck::user, &owner).public().create().await?;
    let private_deck_url = format!("/decks/{}", private_deck.id);

    // Owner creates flashcard
    app.post(format!("/decks/{}/flashcards", private_deck.id))
        .acting_as(&owner)
        .from(&private_deck_url)
        .json(json!({
            "front": "  What is ACID?  ",
            "back": "  Atomicity, Consistency, Isolation, Durability  ",
            "hint": "Database transactions",
            "explanation": "Guarantees reliable DB writes."
        }))
        .await
        .assert_redirect_to(&private_deck_url);

    let card = Flashcard::first_where(Flashcard::deck_id.eq(private_deck.id))
        .await?
        .expect("flashcard created");
    assert_eq!(card.front, "What is ACID?");
    assert_eq!(card.back, "Atomicity, Consistency, Isolation, Durability");
    assert_eq!(card.ease_factor, 2.5);

    // Non-owner gets 404 on private deck, 403 on public deck
    app.post(format!("/decks/{}/flashcards", private_deck.id))
        .acting_as(&other)
        .json(json!({ "front": "A", "back": "B" }))
        .await
        .assert_not_found();

    app.post(format!("/decks/{}/flashcards", public_deck.id))
        .acting_as(&other)
        .json(json!({ "front": "A", "back": "B" }))
        .await
        .assert_forbidden();

    // Owner updates flashcard
    app.put(format!("/flashcards/{}", card.id))
        .acting_as(&owner)
        .from(&private_deck_url)
        .json(json!({
            "front": "Updated Front",
            "back": "Updated Back",
            "hint": null,
            "explanation": ""
        }))
        .await
        .assert_redirect_to(&private_deck_url);

    let updated = Flashcard::find_or_fail(card.id).await?;
    assert_eq!(updated.front, "Updated Front");
    assert_eq!(updated.back, "Updated Back");
    assert_eq!(updated.hint, None);
    assert_eq!(updated.explanation, None);

    // Validation rejects blank prompt
    app.put(format!("/flashcards/{}", card.id))
        .acting_as(&owner)
        .json(json!({ "front": "   ", "back": "Valid" }))
        .await
        .assert_unprocessable();

    // Owner deletes flashcard
    app.delete(format!("/flashcards/{}", card.id))
        .acting_as(&owner)
        .from(&private_deck_url)
        .await
        .assert_redirect_to(&private_deck_url);

    app.assert_database_missing("flashcards", json!({ "id": card.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn deck_owner_can_crud_all_quiz_question_types_and_invalidate_explanation_cache(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &owner).create().await?;
    let deck_url = format!("/decks/{}", deck.id);

    // Single choice
    app.post(format!("/decks/{}/quiz-questions", deck.id))
        .acting_as(&owner)
        .from(&deck_url)
        .json(json!({
            "question_type": "single_choice",
            "question": "Which port does HTTPS use?",
            "options": ["80", "443", "22", "53"],
            "correct_index": 1,
            "rationale": "HTTPS uses TCP port 443 by default."
        }))
        .await
        .assert_redirect_to(&deck_url);

    let single = QuizQuestion::first_where(QuizQuestion::deck_id.eq(deck.id))
        .await?
        .expect("single choice created");
    assert_eq!(single.question_type, QuizQuestionType::SingleChoice);
    assert_eq!(single.correct_index, 1);

    // Seed an explanation cache row and verify update invalidates it
    let cached = create!(QuizExplanationCache {
        user: &owner,
        quiz_question: &single,
        answer_signature: "single:0",
        explanation: "Old explanation",
        ai_provider: AiProvider::Ollama,
        model_name: "llama3.2",
        prompt_tokens: 10,
        output_tokens: 20,
    })
    .await?;

    app.put(format!("/quiz-questions/{}", single.id))
        .acting_as(&owner)
        .from(&deck_url)
        .json(json!({
            "question_type": "multiple_select",
            "question": "Select secure web protocols.",
            "options": ["HTTPS", "SSH", "Telnet", "FTP"],
            "correct_indices": [0, 1],
            "rationale": "HTTPS and SSH encrypt traffic."
        }))
        .await
        .assert_redirect_to(&deck_url);

    let updated = QuizQuestion::find_or_fail(single.id).await?;
    assert_eq!(updated.question_type, QuizQuestionType::MultipleSelect);
    assert_eq!(updated.correct_indices.0, vec![0, 1]);
    app.assert_database_missing("quiz_explanation_caches", json!({ "id": cached.id }))
        .await;

    // Matching
    app.post(format!("/decks/{}/quiz-questions", deck.id))
        .acting_as(&owner)
        .json(json!({
            "question_type": "matching",
            "question": "Match each protocol to its role.",
            "matching_pairs": [
                { "left": "DNS", "right": "Name resolution" },
                { "left": "DHCP", "right": "IP lease assignment" }
            ],
            "rationale": "DNS resolves names; DHCP assigns IP addresses."
        }))
        .await
        .assert_redirect();

    // True/False
    app.post(format!("/decks/{}/quiz-questions", deck.id))
        .acting_as(&owner)
        .json(json!({
            "question_type": "true_false",
            "question": "TCP guarantees ordered delivery.",
            "correct_index": 0,
            "rationale": "TCP uses sequence numbers and ACKs."
        }))
        .await
        .assert_redirect();

    assert_eq!(
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(deck.id))
            .count()
            .await?,
        3
    );

    // Delete
    app.delete(format!("/quiz-questions/{}", single.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    app.assert_database_missing("quiz_questions", json!({ "id": single.id }))
        .await;

    Ok(())
}

#[laravel::test]
async fn flashcard_review_can_be_undone_and_restores_previous_schedule(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &owner).public().create().await?;
    let card = Flashcard::factory().for_(Flashcard::deck, &deck).create().await?;

    // Owner reviews card -> review_log_id + previous_state returned
    let review_res = app
        .post(format!("/flashcards/{}/reviews", card.id))
        .acting_as(&owner)
        .json(json!({ "rating": "good" }))
        .await;
    review_res.assert_ok();

    let payload: serde_json::Value = review_res.json();
    let review_log_id = payload["review_log_id"].as_u64().expect("review_log_id");
    let prev = &payload["previous_state"];
    assert_eq!(prev["had_progress"], false);

    let after_review = Flashcard::find_or_fail(card.id).await?;
    assert_eq!(after_review.repetitions, 1);
    assert_eq!(after_review.interval_days, 1);

    // Wrong user cannot undo owner's review log
    app.post(format!("/flashcards/{}/reviews/undo", card.id))
        .acting_as(&other)
        .json(json!({
            "review_log_id": review_log_id,
            "previous_ease_factor": prev["ease_factor"],
            "previous_interval_days": prev["interval_days"],
            "previous_repetitions": prev["repetitions"],
            "previous_next_review_at": prev["next_review_at"],
            "previous_last_reviewed_at": prev["last_reviewed_at"],
            "had_progress": prev["had_progress"]
        }))
        .await
        .assert_not_found();

    // Owner undoes review
    app.post(format!("/flashcards/{}/reviews/undo", card.id))
        .acting_as(&owner)
        .json(json!({
            "review_log_id": review_log_id,
            "previous_ease_factor": prev["ease_factor"],
            "previous_interval_days": prev["interval_days"],
            "previous_repetitions": prev["repetitions"],
            "previous_next_review_at": prev["next_review_at"],
            "previous_last_reviewed_at": prev["last_reviewed_at"],
            "had_progress": prev["had_progress"]
        }))
        .await
        .assert_ok()
        .assert_json(json!({
            "flashcard_id": card.id,
            "interval_days": 0,
            "repetitions": 0
        }));

    let restored = Flashcard::find_or_fail(card.id).await?;
    assert_eq!(restored.repetitions, 0);
    assert_eq!(restored.interval_days, 0);
    app.assert_database_missing("review_logs", json!({ "id": review_log_id }))
        .await;
    assert_eq!(
        FlashcardProgress::query()
            .filter(FlashcardProgress::user_id.eq(owner.id) & FlashcardProgress::flashcard_id.eq(card.id))
            .count()
            .await?,
        0
    );

    // Double undo returns 404
    app.post(format!("/flashcards/{}/reviews/undo", card.id))
        .acting_as(&owner)
        .json(json!({
            "review_log_id": review_log_id,
            "previous_ease_factor": prev["ease_factor"],
            "previous_interval_days": prev["interval_days"],
            "previous_repetitions": prev["repetitions"],
            "previous_next_review_at": prev["next_review_at"],
            "previous_last_reviewed_at": prev["last_reviewed_at"],
            "had_progress": prev["had_progress"]
        }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn cross_deck_due_study_and_hard_mode_filter_cards_accurately(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let tag_bio = Tag::find_or_create_for_user(user.id, "Biology").await?.0;
    let tag_cs = Tag::find_or_create_for_user(user.id, "CS").await?.0;

    let bio_deck = create!(Deck {
        user: &user,
        tag_id: Some(tag_bio.id),
        title: "Bio Deck",
        model_name: "llama3.2",
        status: DeckStatus::Ready,
    })
    .await?;

    let cs_deck = create!(Deck {
        user: &user,
        tag_id: Some(tag_cs.id),
        title: "CS Deck",
        model_name: "llama3.2",
        status: DeckStatus::Ready,
    })
    .await?;

    let now = laravel::now();
    let due_bio = create!(Flashcard {
        deck: &bio_deck,
        front: "Mitochondria",
        back: "Powerhouse",
        ease_factor: 2.5,
        interval_days: 0,
        repetitions: 0,
        next_review_at: now.timestamp(),
    })
    .await?;

    let _mature_cs = create!(Flashcard {
        deck: &cs_deck,
        front: "TCP",
        back: "Reliable",
        ease_factor: 2.6,
        interval_days: 10,
        repetitions: 3,
        next_review_at: now.plus(10.days()).timestamp(),
    })
    .await?;

    let hard_due_cs = create!(Flashcard {
        deck: &cs_deck,
        front: "Mutex",
        back: "Mutual exclusion",
        ease_factor: 1.7,
        interval_days: 1,
        repetitions: 1,
        next_review_at: now.timestamp(),
    })
    .await?;

    // Global due queue returns due_bio + hard_due_cs with deck_title
    app.get("/study/due")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Study/Show")
        .equals("session_title", "All Due Cards")
        .has_count("cards", 2);

    // Tag-filtered due queue
    app.get(format!("/study/due?tag={}", tag_bio.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("session_title", "Due Cards — Biology")
        .has_count("cards", 1)
        .equals("cards.0.id", due_bio.id)
        .equals("cards.0.deck_title", "Bio Deck");

    // Single-deck hard mode excludes mature_cs and includes hard_due_cs
    app.get(format!("/decks/{}/study?mode=hard", cs_deck.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("study_mode", "hard")
        .has_count("cards", 1)
        .equals("cards.0.id", hard_due_cs.id);

    Ok(())
}

#[laravel::test]
async fn community_library_paginates_twelve_decks_per_page(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    for i in 1..=14 {
        create!(Deck {
            user: &owner,
            title: format!("Public Deck {i:02}"),
            is_public: true,
            model_name: "llama3.2",
            status: DeckStatus::Ready,
        })
        .await?;
    }

    app.get("/community")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Decks/PublicIndex")
        .equals("decks.total", 14)
        .equals("decks.per_page", 12)
        .equals("decks.last_page", 2)
        .has_count("decks.data", 12);

    app.get("/community?page=2")
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("decks.current_page", 2)
        .has_count("decks.data", 2);

    Ok(())
}

#[laravel::test]
async fn ai_summary_endpoint_is_rate_limited(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).create().await?;
    let question = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;

    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        ollama_base_url: "http://127.0.0.1:11434",
        default_model: "llama3.2",
        google_ai_default_model: "gemini-2.5-flash",
        google_ai_api_key: None::<String>,
    })
    .await?;

    // Throttle is 15/min on POST /decks/{deck}/quiz/summaries
    for _ in 0..15 {
        let res = app
            .post(format!("/decks/{}/quiz/summaries", deck.id))
            .acting_as(&user)
            .json(json!({
                "results": [{ "question_id": question.id, "selected_index": 0 }]
            }))
            .await;
        assert_ne!(res.status().as_u16(), 429);
    }

    app.post(format!("/decks/{}/quiz/summaries", deck.id))
        .acting_as(&user)
        .json(json!({
            "results": [{ "question_id": question.id, "selected_index": 0 }]
        }))
        .await
        .assert_status(429);

    Ok(())
}
