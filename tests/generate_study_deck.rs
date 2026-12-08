use app::events::{DeckGenerationNotified, DeckGenerationProgressed};
use app::models::{
    AiProvider, Deck, DeckStatus, Flashcard, GenerationMode, QuizQuestion, QuizQuestionType, Source, SourceKind, User,
};
use app::services::ai::normalized_dedupe_key;
use app::workflows::GenerateStudyDeck;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{broadcast, workflow};

#[laravel::test]
async fn creating_a_deck_starts_the_durable_workflow(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let workflows = workflow::fake();

    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "Rust Async Internals"),
            ("model_name", "llama3.2"),
            (
                "raw_notes",
                "Tokio uses a work-stealing multi-threaded scheduler for async tasks.",
            ),
        ])
        .await
        .assert_redirect();

    let deck = Deck::first_where(Deck::user_id.eq(user.id))
        .await?
        .expect("deck created");

    assert_eq!(deck.title, "Rust Async Internals");
    assert_eq!(deck.status, DeckStatus::Pending);
    workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == deck.id && run.user_id == user.id);

    Ok(())
}

#[laravel::test]
async fn workflow_processes_chunks_persists_items_and_broadcasts_progress(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).pending().create().await?;

    create!(Source {
        deck: &deck,
        kind: SourceKind::Paste,
        raw_text: Some("Ownership guarantees memory safety without a garbage collector.".to_owned(),),
    })
    .await?;

    let llm_json = json!({
        "flashcards": [
            {
                "front": "How does Rust guarantee memory safety?",
                "back": "Through compile-time ownership and borrowing rules without a GC.",
                "hint": "Check borrow checker.",
                "explanation": "Each value has a single owner and is dropped when out of scope."
            }
        ],
        "quiz_questions": [
            {
                "question": "When is an owned value dropped in Rust?",
                "options": [
                    "When its owner goes out of scope",
                    "During periodic GC sweeps",
                    "Only when free() is called",
                    "At program exit only"
                ],
                "correct_index": 0,
                "rationale": "RAII drops owned values deterministically at scope exit."
            }
        ]
    });

    let _http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            json!({ "message": { "content": llm_json.to_string() } }),
        )
        .prevent_stray_requests();

    let broadcasts = broadcast::fake();

    let run = app
        .workflow(GenerateStudyDeck {
            deck_id: deck.id,
            user_id: user.id,
        })
        .await;

    run.assert_completed();
    run.assert_step_ran("extract-and-chunk");
    run.assert_step_ran("process-chunk-0");
    run.assert_step_ran("finalize-deck");

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Ready);
    assert_eq!(refreshed.completed_chunks, 1);
    assert_eq!(refreshed.total_chunks, 1);

    let card_count = Flashcard::query()
        .filter(Flashcard::deck_id.eq(deck.id))
        .count()
        .await?;
    let quiz_count = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(deck.id))
        .count()
        .await?;
    assert_eq!(card_count, 1);
    assert_eq!(quiz_count, 1);

    broadcasts.assert_broadcasted_where::<DeckGenerationProgressed>(|event| {
        event.channels.contains(&format!("private-decks.{}", deck.id)) && event.payload["status"] == "ready"
    });

    Ok(())
}

#[laravel::test]
async fn flashcard_review_rejects_invalid_rating_and_updates_sm2(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).create().await?;
    let card = Flashcard::factory().for_(Flashcard::deck, &deck).create().await?;

    app.post(format!("/flashcards/{}/reviews", card.id))
        .acting_as(&user)
        .json(json!({ "rating": "super_easy" }))
        .await
        .assert_unprocessable();

    app.post(format!("/flashcards/{}/reviews", card.id))
        .acting_as(&user)
        .json(json!({ "rating": "good" }))
        .await
        .assert_ok();

    let updated = Flashcard::find_or_fail(card.id).await?;
    assert_eq!(updated.repetitions, 1);
    assert_eq!(updated.interval_days, 1);

    app.assert_database_has(
        "review_logs",
        json!({
            "user_id": user.id,
            "flashcard_id": card.id,
            "rating": "good",
            "rating_score": 3
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn users_cannot_view_another_users_deck(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &owner).create().await?;

    app.get(format!("/decks/{}", deck.id))
        .acting_as(&other)
        .await
        .assert_not_found();

    Ok(())
}

#[test]
fn normalized_dedupe_key_strips_question_numbers_but_preserves_technical_numbers() {
    assert_eq!(normalized_dedupe_key("  2. What is a host? "), "what is a host?");
    assert_eq!(normalized_dedupe_key("Q14)  What   is a host?"), "what is a host?");
    assert_eq!(normalized_dedupe_key("12: Define   QoS"), "define qos");
    assert_eq!(
        normalized_dedupe_key("802.11 standard overview"),
        "802.11 standard overview"
    );
    assert_eq!(normalized_dedupe_key("3.5 GHz spectrum"), "3.5 ghz spectrum");
}

#[laravel::test]
async fn workflow_persists_uncapped_multi_chunk_items_and_deduplicates_overlaps(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).pending().create().await?;

    // Build source text exceeding DEFAULT_CHUNK_CHARS (2,800) so exactly 2 chunks are created.
    let long_quiz_source = (1..=14)
        .map(|i| {
            format!(
                "{i}. Networking question number {i} covering routing, switching, hosts, and protocols in detail?\n\
                 A. Option alpha for question {i}\n\
                 B. Option beta for question {i}\n\
                 C. Option gamma for question {i}\n\
                 D. Option delta for question {i}\n\
                 Answer: B. Option beta for question {i}\n"
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(long_quiz_source.chars().count() > 2_800);
    assert!(long_quiz_source.chars().count() < 4_200);

    create!(Source {
        deck: &deck,
        kind: SourceKind::Paste,
        raw_text: Some(long_quiz_source),
    })
    .await?;

    let chunk_0_json = json!({
        "flashcards": [
            { "front": "What is a host?", "back": "An end device on a network.", "hint": null, "explanation": null },
            { "front": "What is a router?", "back": "An intermediary device.", "hint": null, "explanation": null },
            { "front": "What is a switch?", "back": "Connects devices in a LAN.", "hint": null, "explanation": null },
            { "front": "What is a LAN?", "back": "Local Area Network.", "hint": null, "explanation": null },
            { "front": "What is a WAN?", "back": "Wide Area Network.", "hint": null, "explanation": null }
        ],
        "quiz_questions": [
            { "question": "1. What is a host?", "options": ["Router", "Switch", "Host", "Firewall"], "correct_index": 2, "rationale": "Hosts are end devices." },
            { "question": "2. What is a router?", "options": ["End device", "Intermediary", "Cable", "Protocol"], "correct_index": 1, "rationale": "Routers forward packets." },
            { "question": "3. What is a switch?", "options": ["LAN device", "ISP", "Browser", "Modem"], "correct_index": 0, "rationale": "Switches connect LAN nodes." },
            { "question": "4. What is a LAN?", "options": ["Global", "Small area", "Satellite", "Dial-up"], "correct_index": 1, "rationale": "LANs span small areas." },
            { "question": "5. What is a WAN?", "options": ["Small area", "Wide area", "USB", "RAM"], "correct_index": 1, "rationale": "WANs connect LANs over wide areas." }
        ]
    });

    let chunk_1_json = json!({
        "flashcards": [
            // Overlap duplicate from chunk 0
            { "front": "What is a WAN?", "back": "Wide Area Network.", "hint": null, "explanation": null },
            { "front": "What is QoS?", "back": "Quality of Service.", "hint": null, "explanation": null },
            { "front": "What is BYOD?", "back": "Bring Your Own Device.", "hint": null, "explanation": null }
        ],
        "quiz_questions": [
            // Overlap duplicates from chunk 0 (one without prefix, one with different whitespace/case)
            { "question": "What is a host?", "options": ["Router", "Switch", "Host", "Firewall"], "correct_index": 2, "rationale": "Hosts are end devices." },
            { "question": "5.  what is a WAN? ", "options": ["Small area", "Wide area", "USB", "RAM"], "correct_index": 1, "rationale": "WANs connect LANs." },
            { "question": "6. What is QoS?", "options": ["Traffic flow", "Passwords", "Storage", "Cabling"], "correct_index": 0, "rationale": "QoS prioritizes traffic." },
            { "question": "7. What does BYOD stand for?", "options": ["Build", "Bring Your Own Device", "Backup", "Broadband"], "correct_index": 1, "rationale": "Personal devices at work." }
        ]
    });

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::sequence()
                .push(json!({ "message": { "content": chunk_0_json.to_string() } }))
                .push(json!({ "message": { "content": chunk_1_json.to_string() } })),
        )
        .prevent_stray_requests();

    let run = app
        .workflow(GenerateStudyDeck {
            deck_id: deck.id,
            user_id: user.id,
        })
        .await;

    run.assert_completed();
    run.assert_step_ran("process-chunk-0");
    run.assert_step_ran("process-chunk-1");
    http.assert_sent_count(2);

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Ready);
    assert_eq!(refreshed.total_chunks, 2);

    let card_count = Flashcard::query()
        .filter(Flashcard::deck_id.eq(deck.id))
        .count()
        .await?;
    let quiz_count = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(deck.id))
        .count()
        .await?;

    // 5 + 3 - 1 overlap = 7 unique flashcards (> 6)
    assert_eq!(card_count, 7);
    // 5 + 4 - 2 overlaps = 7 unique quiz questions (> 4)
    assert_eq!(quiz_count, 7);

    Ok(())
}

#[laravel::test]
async fn creating_a_deck_saves_generation_mode_and_workflow_respects_single_modes(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let workflows = workflow::fake();

    // Default generation_mode when omitted is Both
    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "Default Both Deck"),
            ("model_name", "llama3.2"),
            ("raw_notes", "Some notes for both."),
        ])
        .await
        .assert_redirect();

    let both_deck = Deck::first_where(Deck::title.eq("Default Both Deck"))
        .await?
        .expect("both deck created");
    assert_eq!(both_deck.generation_mode, GenerationMode::Both);

    // FlashcardsOnly
    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "Cards Only Deck"),
            ("model_name", "llama3.2"),
            ("generation_mode", "flashcards_only"),
            ("raw_notes", "Notes for flashcards only."),
        ])
        .await
        .assert_redirect();

    let cards_deck = Deck::first_where(Deck::title.eq("Cards Only Deck"))
        .await?
        .expect("flashcards_only deck created");
    assert_eq!(cards_deck.generation_mode, GenerationMode::FlashcardsOnly);

    // QuizOnly
    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "Quiz Only Deck"),
            ("model_name", "llama3.2"),
            ("generation_mode", "quiz_only"),
            ("raw_notes", "Notes for quiz only."),
        ])
        .await
        .assert_redirect();

    let quiz_deck = Deck::first_where(Deck::title.eq("Quiz Only Deck"))
        .await?
        .expect("quiz_only deck created");
    assert_eq!(quiz_deck.generation_mode, GenerationMode::QuizOnly);

    workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == both_deck.id && run.user_id == user.id);
    workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == cards_deck.id && run.user_id == user.id);
    workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == quiz_deck.id && run.user_id == user.id);
    drop(workflows);

    // Execute workflow for FlashcardsOnly deck
    let cards_http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            json!({
                "message": {
                    "content": json!({
                        "flashcards": [
                            { "front": "Card 1", "back": "Answer 1", "hint": null, "explanation": null },
                            { "front": "Card 2", "back": "Answer 2", "hint": null, "explanation": null }
                        ]
                    }).to_string()
                }
            }),
        )
        .prevent_stray_requests();

    let cards_run = app
        .workflow(GenerateStudyDeck {
            deck_id: cards_deck.id,
            user_id: user.id,
        })
        .await;
    cards_run.assert_completed();

    cards_http.assert_sent(|req| {
        req.data()["format"]["required"] == json!(["flashcards"])
            && req.data()["format"]["properties"].get("quiz_questions").is_none()
    });
    assert_eq!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(cards_deck.id))
            .count()
            .await?,
        2
    );
    assert_eq!(
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(cards_deck.id))
            .count()
            .await?,
        0
    );

    // Execute workflow for QuizOnly deck
    let quiz_http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            json!({
                "message": {
                    "content": json!({
                        "quiz_questions": [
                            {
                                "question": "Quiz Q1?",
                                "options": ["A", "B", "C", "D"],
                                "correct_index": 2,
                                "rationale": "C is correct."
                            }
                        ]
                    }).to_string()
                }
            }),
        )
        .prevent_stray_requests();

    let quiz_run = app
        .workflow(GenerateStudyDeck {
            deck_id: quiz_deck.id,
            user_id: user.id,
        })
        .await;
    quiz_run.assert_completed();

    quiz_http.assert_sent(|req| {
        req.data()["format"]["required"] == json!(["quiz_questions"])
            && req.data()["format"]["properties"].get("flashcards").is_none()
    });
    assert_eq!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(quiz_deck.id))
            .count()
            .await?,
        0
    );
    assert_eq!(
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(quiz_deck.id))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn workflow_persists_multi_type_quiz_questions(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory()
        .for_(Deck::user, &user)
        .pending()
        .state(|d, _| d.generation_mode(GenerationMode::QuizOnly))
        .create()
        .await?;

    create!(Source {
        deck: &deck,
        kind: SourceKind::Paste,
        raw_text: Some("TCP, UDP, and DNS protocols overview.".to_owned()),
    })
    .await?;

    let llm_json = json!({
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "Which protocol guarantees ordered delivery?",
                "options": ["TCP", "UDP", "ICMP", "ARP"],
                "correct_indices": [0],
                "matching_pairs": [],
                "rationale": "TCP guarantees ordered byte-stream delivery."
            },
            {
                "question_type": "multiple_select",
                "question": "Which two protocols operate at the transport layer?",
                "options": ["TCP", "HTTP", "UDP", "ARP"],
                "correct_indices": [0, 2],
                "matching_pairs": [],
                "rationale": "TCP and UDP are transport protocols."
            },
            {
                "question_type": "true_false",
                "question": "UDP uses a three-way handshake.",
                "options": ["True", "False"],
                "correct_indices": [1],
                "matching_pairs": [],
                "rationale": "UDP is connectionless."
            },
            {
                "question_type": "matching",
                "question": "Match each protocol to its function.",
                "options": [],
                "correct_indices": [],
                "matching_pairs": [
                    { "left": "TCP", "right": "Reliable stream" },
                    { "left": "UDP", "right": "Connectionless datagrams" }
                ],
                "rationale": "TCP is reliable; UDP is lightweight."
            }
        ]
    });

    let _http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            json!({ "message": { "content": llm_json.to_string() } }),
        )
        .prevent_stray_requests();
    let _broadcasts = broadcast::fake();

    let run = app
        .workflow(GenerateStudyDeck {
            deck_id: deck.id,
            user_id: user.id,
        })
        .await;
    run.assert_completed();

    let questions = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(deck.id))
        .order_by(QuizQuestion::id.asc())
        .get()
        .await?;

    assert_eq!(questions.len(), 4);
    assert_eq!(questions[0].question_type, QuizQuestionType::SingleChoice);
    assert_eq!(questions[0].correct_indices.0, vec![0]);

    assert_eq!(questions[1].question_type, QuizQuestionType::MultipleSelect);
    assert_eq!(questions[1].correct_indices.0, vec![0, 2]);
    assert_eq!(questions[1].correct_index, 0);

    assert_eq!(questions[2].question_type, QuizQuestionType::TrueFalse);
    assert_eq!(questions[2].options.0, vec!["True", "False"]);
    assert_eq!(questions[2].correct_index, 1);

    assert_eq!(questions[3].question_type, QuizQuestionType::Matching);
    assert!(questions[3].options.0.is_empty());
    assert_eq!(questions[3].matching_pairs.0.len(), 2);
    assert_eq!(questions[3].matching_pairs.0[1].left, "UDP");

    Ok(())
}

#[laravel::test]
async fn workflow_broadcasts_slow_generation_notice_when_threshold_elapsed(_app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();
    let workflow = GenerateStudyDeck {
        deck_id: 42,
        user_id: 7,
    };

    let result = workflow
        .run_with_slow_notice_after(
            std::time::Duration::from_millis(15),
            "Operating Systems",
            0,
            2,
            AiProvider::GoogleAiStudio,
            "gemini-2.5-flash",
            async {
                tokio::time::sleep(std::time::Duration::from_millis(60)).await;
                "done"
            },
        )
        .await;

    assert_eq!(result, "done");

    broadcasts.assert_broadcasted_where::<DeckGenerationNotified>(|event| {
        event.channels.contains(&"private-users.7.notifications".to_owned())
            && event.channels.contains(&"private-decks.42".to_owned())
            && event.payload["code"] == "slow_generation"
            && event.payload["level"] == "warning"
            && event.payload["retrying"] == false
    });

    Ok(())
}
