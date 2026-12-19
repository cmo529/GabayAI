use app::models::{
    AiProvider, AiSetting, Deck, DeckStatus, Flashcard, GLOBAL_AI_SETTING_SCOPE, GenerationDensity,
    GenerationDifficulty, GenerationMode, QuizQuestion, QuizQuestionType, ReviewLog, ReviewRating, SchedulerAlgorithm,
    Source, SourceKind, User, UserRole,
};
use app::services::ai::{
    GenerationOptions, ImageInput, matches_short_answer, normalize_short_answer, photo_batch_cache_hash_with_options,
    text_chunk_cache_hash_with_generation_options,
};
use app::services::spaced_repetition::{FsrsCardState, SpacedRepetitionService};
use app::services::study_analyzer::ChunkAnalysisContext;
use app::workflows::GenerateStudyDeck;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{broadcast, workflow};

#[laravel::test]
async fn generation_options_persist_inject_into_prompts_and_vary_cache_hashes(app: Application) -> laravel::Result<()> {
    let base_opts = GenerationOptions::default();
    let hard_opts = GenerationOptions {
        difficulty: GenerationDifficulty::ExamHard,
        density: GenerationDensity::Thorough,
        output_language: "Taglish".to_owned(),
        custom_instructions: Some("Focus on clinical edge cases".to_owned()),
    };

    let ctx = ChunkAnalysisContext::default();
    let hash_a = text_chunk_cache_hash_with_generation_options("Sample chunk text", &ctx, None, &base_opts);
    let hash_b = text_chunk_cache_hash_with_generation_options("Sample chunk text", &ctx, None, &hard_opts);
    assert_ne!(hash_a, hash_b);

    let photos = [ImageInput {
        mime_type: "image/jpeg".to_owned(),
        bytes: b"photo-bytes".to_vec(),
        label: Some("Slide 1".to_owned()),
    }];
    let photo_a = photo_batch_cache_hash_with_options(&photos, &base_opts);
    let photo_b = photo_batch_cache_hash_with_options(&photos, &hard_opts);
    assert_ne!(photo_a, photo_b);

    let user = User::factory().create().await?;
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaPhase3Key111".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    let workflows = workflow::fake();

    app.post("/decks")
        .acting_as(&user)
        .json(json!({
            "title": "Cardiology Notes",
            "generation_mode": "both",
            "difficulty": "exam_hard",
            "density": "thorough",
            "output_language": "Taglish",
            "custom_instructions": "Focus on clinical edge cases",
            "raw_notes": "Slide 1: Preload\nPreload is end-diastolic volume.\n\nSlide 2: Afterload\nAfterload is aortic resistance."
        }))
        .await
        .assert_redirect();

    workflows.assert_started::<GenerateStudyDeck>();
    drop(workflows);

    let deck = Deck::first_where(Deck::user_id.eq(user.id))
        .await?
        .expect("deck created");
    assert_eq!(deck.difficulty, GenerationDifficulty::ExamHard);
    assert_eq!(deck.density, GenerationDensity::Thorough);
    assert_eq!(deck.output_language, "Taglish");
    assert_eq!(
        deck.custom_instructions.as_deref(),
        Some("Focus on clinical edge cases")
    );

    let llm_json = json!({
        "flashcards": [
            {
                "front": "What is preload?",
                "back": "End-diastolic volume stretching cardiomyocytes before contraction.",
                "hint": null,
                "explanation": null
            }
        ],
        "quiz_questions": [
            {
                "question_type": "short_answer",
                "question": "Name the resistance the left ventricle pumps against.",
                "options": [],
                "correct_index": 0,
                "correct_indices": [],
                "matching_pairs": [],
                "accepted_answers": ["Afterload", "Systemic vascular resistance"],
                "rationale": "Afterload represents arterial resistance opposing ejection."
            }
        ]
    });

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            json!({
                "candidates": [{
                    "content": { "parts": [{ "text": llm_json.to_string() }] }
                }]
            }),
        )
        .prevent_stray_requests();
    let _broadcasts = broadcast::fake();

    let run = app.workflow(GenerateStudyDeck::new(deck.id, user.id)).await;
    run.assert_completed();

    http.assert_sent(|req| {
        let body = req.data().to_string();
        body.contains("Exam-Hard") && body.contains("Taglish") && body.contains("Focus on clinical edge cases")
    });

    let card = Flashcard::first_where(Flashcard::deck_id.eq(deck.id))
        .await?
        .expect("flashcard saved");
    assert_eq!(card.source_citation.as_deref(), Some("Slides 1–2"));

    let question = QuizQuestion::first_where(QuizQuestion::deck_id.eq(deck.id))
        .await?
        .expect("question saved");
    assert_eq!(question.question_type, QuizQuestionType::ShortAnswer);
    assert_eq!(question.source_citation.as_deref(), Some("Slides 1–2"));
    assert_eq!(
        question.accepted_answers.0,
        vec!["Afterload".to_owned(), "Systemic vascular resistance".to_owned()]
    );

    Ok(())
}

#[laravel::test]
async fn parallel_wave_generation_preserves_order_dedupes_and_records_citations(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::Ollama,
        ollama_base_url: "http://127.0.0.1:11434",
        default_model: "llama3.2",
    })
    .await?;

    // Build long multi-page notes so Ollama splits them into multiple chunks processed in parallel waves.
    let mut notes = String::new();
    for page in 1..=4 {
        notes.push_str(&format!("Page {page}: Consensus\n"));
        for sentence in 1..=10 {
            notes.push_str(&format!(
                "Topic {page}.{sentence} covers distributed consensus protocols, quorum intersections, and leader leases across replicated logs. "
            ));
        }
        notes.push_str("\n\n");
    }

    let deck = create!(Deck {
        user: &user,
        title: "Consensus Notes",
        ai_provider: AiProvider::Ollama,
        model_name: "llama3.2",
        density: GenerationDensity::Light,
        status: DeckStatus::Pending,
    })
    .await?;

    create!(Source {
        deck: &deck,
        kind: SourceKind::Paste,
        raw_text: Some(notes),
    })
    .await?;

    let mut seq = client::sequence();
    for idx in 1..=20 {
        let payload = json!({
            "flashcards": [
                {
                    "front": "What is a quorum?",
                    "back": "A majority of nodes required to commit an entry.",
                    "hint": null,
                    "explanation": null
                },
                {
                    "front": format!("Unique wave concept {idx}a?"),
                    "back": format!("Explanation for concept {idx}a."),
                    "hint": null,
                    "explanation": null
                },
                {
                    "front": format!("Unique wave concept {idx}b?"),
                    "back": format!("Explanation for concept {idx}b."),
                    "hint": null,
                    "explanation": null
                },
                {
                    "front": format!("Unique wave concept {idx}c?"),
                    "back": format!("Explanation for concept {idx}c."),
                    "hint": null,
                    "explanation": null
                }
            ],
            "quiz_questions": [
                {
                    "question_type": "single_choice",
                    "question": format!("Question from wave {idx}a?"),
                    "options": ["Majority", "Zero nodes", "Single cache", "Client port"],
                    "correct_index": 0,
                    "correct_indices": [0],
                    "matching_pairs": [],
                    "accepted_answers": [],
                    "rationale": "Majority ensures overlapping quorums."
                },
                {
                    "question_type": "single_choice",
                    "question": format!("Question from wave {idx}b?"),
                    "options": ["Leader lease", "UDP broadcast", "ARP cache", "DNS TTL"],
                    "correct_index": 0,
                    "correct_indices": [0],
                    "matching_pairs": [],
                    "accepted_answers": [],
                    "rationale": "Leader leases serialize read operations."
                },
                {
                    "question_type": "single_choice",
                    "question": format!("Question from wave {idx}c?"),
                    "options": ["Term number", "MAC address", "Port number", "Socket buffer"],
                    "correct_index": 0,
                    "correct_indices": [0],
                    "matching_pairs": [],
                    "accepted_answers": [],
                    "rationale": "Terms act as logical clocks in Raft."
                }
            ]
        });

        seq = seq.push(json!({
            "message": { "content": payload.to_string() },
            "prompt_eval_count": 100,
            "eval_count": 80
        }));
    }

    let _http = client::fake()
        .with("http://127.0.0.1:11434/api/chat", seq)
        .prevent_stray_requests();
    let _broadcasts = broadcast::fake();

    let run = app.workflow(GenerateStudyDeck::new(deck.id, user.id)).await;
    run.assert_completed();
    run.assert_step_ran("process-chunk-0");
    run.assert_step_ran("process-chunk-1");
    run.assert_step_ran("persist-chunk-wave-0");

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Ready);
    assert!(refreshed.total_chunks >= 2);
    assert_eq!(refreshed.completed_chunks, refreshed.total_chunks);

    let cards = Flashcard::query()
        .filter(Flashcard::deck_id.eq(deck.id))
        .order_by(Flashcard::source_chunk_index.asc())
        .order_by(Flashcard::id.asc())
        .get()
        .await?;

    // "What is a quorum?" appeared in every chunk and must be deduplicated to one copy.
    let quorum_count = cards.iter().filter(|c| c.front == "What is a quorum?").count();
    assert_eq!(quorum_count, 1);
    assert!(cards.iter().all(|c| c.source_citation.is_some()));

    Ok(())
}

#[laravel::test]
async fn openai_compatible_provider_and_split_tutor_models_work_end_to_end(app: Application) -> laravel::Result<()> {
    let admin = User::factory().state(|u, _| u.role(UserRole::Admin)).create().await?;
    let regular = User::factory().create().await?;

    let gen_content = json!({
        "flashcards": [
            {
                "front": "What is B-Tree?",
                "back": "Balanced search tree optimized for disk block reads.",
                "hint": null,
                "explanation": null
            }
        ],
        "quiz_questions": []
    });

    let chat_seq = client::sequence()
        .push(json!({
            "choices": [{ "message": { "content": gen_content.to_string() } }],
            "usage": { "prompt_tokens": 90, "completion_tokens": 45 }
        }))
        .push(
            client::response()
                .header("content-type", "text/event-stream")
                .body(concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Concise tutor \"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{\"content\":\"breakdown.\"}}]}\n\n",
                    "data: [DONE]\n\n"
                )),
        );

    let http = client::fake()
        .with(
            "https://api.example-llm.test/v1/models",
            json!({
                "data": [
                    { "id": "gen-model-70b", "owned_by": "org" },
                    { "id": "tutor-model-8b", "owned_by": "org" }
                ]
            }),
        )
        .with("https://api.example-llm.test/v1/chat/completions", chat_seq)
        .prevent_stray_requests();

    // Regular user cannot update AI settings or probe OpenAI models
    app.put("/admin/ai-settings")
        .acting_as(&regular)
        .json(json!({
            "ai_provider": "openai_compatible",
            "ollama_base_url": "http://127.0.0.1:11434",
            "default_model": "llama3.2",
            "google_ai_default_model": "gemini-2.5-flash"
        }))
        .await
        .assert_forbidden();

    app.post("/admin/ai-settings/openai-models")
        .acting_as(&regular)
        .json(json!({ "base_url": "https://api.example-llm.test/v1" }))
        .await
        .assert_forbidden();

    // Admin saves OpenAI-compatible provider + split tutor model
    app.put("/admin/ai-settings")
        .acting_as(&admin)
        .from("/admin/ai-settings")
        .json(json!({
            "ai_provider": "openai_compatible",
            "ollama_base_url": "http://127.0.0.1:11434",
            "default_model": "llama3.2",
            "ollama_tutor_model": "llama3.2:1b",
            "google_ai_default_model": "gemini-2.5-flash",
            "google_ai_tutor_model": "gemini-2.5-flash-lite",
            "openai_base_url": "https://api.example-llm.test/v1",
            "openai_default_model": "gen-model-70b",
            "openai_tutor_model": "tutor-model-8b",
            "openai_api_key": "sk-super-secret-token"
        }))
        .await
        .assert_redirect_to("/admin/ai-settings");

    let saved = AiSetting::resolved().await?;
    assert_eq!(saved.ai_provider, AiProvider::OpenAiCompatible);
    assert_eq!(saved.openai_default_model, "gen-model-70b");
    assert_eq!(saved.openai_tutor_model.as_deref(), Some("tutor-model-8b"));
    assert_eq!(saved.active_tutor_model(), "tutor-model-8b");
    assert!(saved.has_saved_openai_api_key);

    // Edit page shows masked preview and keeps secret encrypted
    app.get("/admin/ai-settings")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("Admin/AiSettings")
        .equals("ai_provider", "openai_compatible")
        .equals("has_saved_openai_api_key", true)
        .equals("openai_tutor_model", "tutor-model-8b");

    // Probe models endpoint uses saved API key when omitted
    let probe_res = app
        .post("/admin/ai-settings/openai-models")
        .acting_as(&admin)
        .json(json!({ "base_url": "https://api.example-llm.test/v1" }))
        .await;
    probe_res.assert_ok();
    let probe_json = probe_res.json();
    assert_eq!(probe_json["connected"], true);
    assert_eq!(probe_json["key_source"], "saved");
    assert_eq!(probe_json["models"][0]["id"], "gen-model-70b");

    // Workflow uses generation model ("gen-model-70b")
    let deck = create!(Deck {
        user: &regular,
        title: "Databases",
        ai_provider: AiProvider::OpenAiCompatible,
        model_name: "gen-model-70b",
        generation_mode: GenerationMode::FlashcardsOnly,
        status: DeckStatus::Pending,
    })
    .await?;
    create!(Source {
        deck: &deck,
        kind: SourceKind::Paste,
        raw_text: Some("B-Trees keep sorted keys across balanced multi-way nodes."),
    })
    .await?;

    let _broadcasts = broadcast::fake();
    app.workflow(GenerateStudyDeck::new(deck.id, regular.id))
        .await
        .assert_completed();

    http.assert_sent(|req| {
        req.url() == "https://api.example-llm.test/v1/chat/completions"
            && req.has_header("Authorization", "Bearer sk-super-secret-token")
            && req.data()["model"] == "gen-model-70b"
    });

    // Explanations use tutor model ("tutor-model-8b")
    let ready_deck = Deck::factory()
        .for_(Deck::user, &regular)
        .state(|d, _| d.status(DeckStatus::Ready))
        .create()
        .await?;
    let question = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &ready_deck)
        .create()
        .await?;

    app.post(format!("/quiz-questions/{}/explanations", question.id))
        .acting_as(&regular)
        .json(json!({ "selected_index": 0 }))
        .await
        .assert_ok()
        .assert_see("Concise tutor breakdown.");

    http.assert_sent(|req| {
        req.url() == "https://api.example-llm.test/v1/chat/completions" && req.data()["model"] == "tutor-model-8b"
    });

    // Clear saved OpenAI key
    app.put("/admin/ai-settings")
        .acting_as(&admin)
        .from("/admin/ai-settings")
        .json(json!({
            "ai_provider": "openai_compatible",
            "ollama_base_url": "http://127.0.0.1:11434",
            "default_model": "llama3.2",
            "google_ai_default_model": "gemini-2.5-flash",
            "openai_base_url": "https://api.example-llm.test/v1",
            "openai_default_model": "gen-model-70b",
            "clear_openai_api_key": true
        }))
        .await
        .assert_redirect_to("/admin/ai-settings");

    let cleared = AiSetting::resolved().await?;
    assert!(!cleared.has_saved_openai_api_key);
    assert_eq!(cleared.openai_api_key, None);

    Ok(())
}

#[laravel::test]
async fn quiz_followups_and_flashcard_tutor_stream_and_enforce_access_control(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;

    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::OpenAiCompatible,
        openai_base_url: "https://tutor.example.test/v1",
        openai_default_model: "gen-main",
        openai_tutor_model: "tutor-fast",
    })
    .await?;

    let private_deck = create!(Deck {
        user: &owner,
        title: "Operating Systems",
        model_name: "gen-main",
        status: DeckStatus::Ready,
        is_public: false,
        share_token: Some("share-secret-token-phase3".to_owned()),
    })
    .await?;
    let card = Flashcard::factory()
        .for_(Flashcard::deck, &private_deck)
        .state(|c, _| c.front("What is thrashing?").back("Excessive paging."))
        .create()
        .await?;
    let question = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &private_deck)
        .create()
        .await?;

    let http = client::fake()
        .with(
            "https://tutor.example.test/v1/chat/completions",
            client::response()
                .header("content-type", "text/event-stream")
                .body(concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Think of thrashing \"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{\"content\":\"like swapping nonstop.\"}}]}\n\n",
                    "data: [DONE]\n\n"
                )),
        )
        .prevent_stray_requests();

    // Non-owner without share link receives 404
    app.post(format!("/flashcards/{}/tutor", card.id))
        .acting_as(&other)
        .json(json!({ "history": [], "message": "Explain simpler" }))
        .await
        .assert_not_found();

    app.post(format!("/quiz-questions/{}/tutor-followups", question.id))
        .acting_as(&other)
        .json(json!({ "history": [], "message": "Give an example" }))
        .await
        .assert_not_found();

    // Owner streams flashcard tutor + quiz follow-up using tutor-fast model
    app.post(format!("/flashcards/{}/tutor", card.id))
        .acting_as(&owner)
        .json(json!({
            "history": [
                { "role": "user", "content": "Why does it happen?" },
                { "role": "assistant", "content": "Too many working sets exceed RAM." }
            ],
            "message": "Give an analogy"
        }))
        .await
        .assert_ok()
        .assert_see("Think of thrashing like swapping nonstop.");

    app.post(format!("/quiz-questions/{}/tutor-followups", question.id))
        .acting_as(&owner)
        .json(json!({
            "selected_index": 0,
            "initial_explanation": "Paging separates virtual and physical memory.",
            "history": [],
            "message": "Explain simpler"
        }))
        .await
        .assert_ok()
        .assert_see("Think of thrashing like swapping nonstop.");

    // Unlisted share link holder can also use both tutor endpoints
    let share_res = app.get("/s/share-secret-token-phase3").acting_as(&other).await;
    share_res.assert_redirect();

    app.post(format!("/flashcards/{}/tutor", card.id))
        .acting_as(&other)
        .with_cookies_from(&share_res)
        .json(json!({ "history": [], "message": "Analogy please" }))
        .await
        .assert_ok()
        .assert_see("Think of thrashing");

    http.assert_sent(|req| {
        let body = req.data().to_string();
        req.data()["model"] == "tutor-fast" && body.contains("Why does it happen?")
    });

    Ok(())
}

#[laravel::test]
async fn short_answer_crud_json_fuzzy_and_ai_grading_work_end_to_end(app: Application) -> laravel::Result<()> {
    // Unit-check short answer normalization and fuzzy matching
    assert_eq!(normalize_short_answer("  The HTTP/2 Protocol! "), "http/2 protocol");
    assert!(matches_short_answer(
        "the transmision control protcol",
        &["Transmission Control Protocol".to_owned(), "TCP".to_owned()]
    ));
    assert!(!matches_short_answer("tx", &["TCP".to_owned()]));

    let owner = User::factory().create().await?;
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::OpenAiCompatible,
        openai_base_url: "https://grader.example.test/v1",
        openai_default_model: "gen-model",
        openai_tutor_model: "grader-model",
    })
    .await?;

    let deck = Deck::factory()
        .for_(Deck::user, &owner)
        .state(|d, _| d.status(DeckStatus::Ready))
        .create()
        .await?;
    let deck_url = format!("/decks/{}", deck.id);

    // Reject blank accepted answers
    app.post(format!("/decks/{}/quiz-questions", deck.id))
        .acting_as(&owner)
        .json(json!({
            "question_type": "short_answer",
            "question": "What does TCP stand for?",
            "accepted_answers": [],
            "rationale": "TCP stands for Transmission Control Protocol."
        }))
        .await
        .assert_unprocessable();

    // Create valid ShortAnswer question
    app.post(format!("/decks/{}/quiz-questions", deck.id))
        .acting_as(&owner)
        .from(&deck_url)
        .json(json!({
            "question_type": "short_answer",
            "question": "What does TCP stand for?",
            "accepted_answers": ["Transmission Control Protocol", "TCP"],
            "rationale": "TCP stands for Transmission Control Protocol."
        }))
        .await
        .assert_redirect_to(&deck_url);

    let question = QuizQuestion::first_where(QuizQuestion::deck_id.eq(deck.id))
        .await?
        .expect("short answer created");
    assert_eq!(question.question_type, QuizQuestionType::ShortAnswer);
    assert_eq!(
        question.accepted_answers.0,
        vec!["Transmission Control Protocol".to_owned(), "TCP".to_owned()]
    );

    // Export JSON includes short_answer + accepted_answers, and import round-trips it
    let export_res = app
        .get(format!("/decks/{}/cards/export", deck.id))
        .acting_as(&owner)
        .await;
    export_res.assert_ok();
    let exported_json = export_res.text();
    assert!(exported_json.contains("short_answer"));
    assert!(exported_json.contains("Transmission Control Protocol"));

    let clone_target = Deck::factory()
        .for_(Deck::user, &owner)
        .state(|d, _| d.status(DeckStatus::Ready))
        .create()
        .await?;
    app.post(format!("/decks/{}/cards/import", clone_target.id))
        .acting_as(&owner)
        .from(format!("/decks/{}", clone_target.id).as_str())
        .json(json!({ "cards_json": exported_json }))
        .await
        .assert_redirect();

    let imported_q = QuizQuestion::first_where(QuizQuestion::deck_id.eq(clone_target.id))
        .await?
        .expect("imported short answer");
    assert_eq!(imported_q.question_type, QuizQuestionType::ShortAnswer);
    assert_eq!(imported_q.accepted_answers.0.len(), 2);

    // Local fuzzy match requires zero AI HTTP calls
    let http = client::fake()
        .with(
            "https://grader.example.test/v1/chat/completions",
            json!({
                "choices": [{
                    "message": {
                        "content": json!({
                            "is_correct": true,
                            "feedback": "Correctly describes the transport protocol."
                        }).to_string()
                    }
                }],
                "usage": { "prompt_tokens": 50, "completion_tokens": 20 }
            }),
        )
        .prevent_stray_requests();

    let local_grade = app
        .post(format!("/quiz-questions/{}/grades", question.id))
        .acting_as(&owner)
        .json(json!({ "submitted_text": "the transmision control protcol" }))
        .await;
    local_grade.assert_ok();
    assert_eq!(local_grade.json()["is_correct"], true);
    assert_eq!(local_grade.json()["graded_by"], "local");
    http.assert_sent_count(0);

    // Non-matching paraphrase invokes AI semantic grading using tutor model
    let ai_grade = app
        .post(format!("/quiz-questions/{}/grades", question.id))
        .acting_as(&owner)
        .json(json!({ "submitted_text": "reliable ordered transport protocol" }))
        .await;
    ai_grade.assert_ok();
    assert_eq!(ai_grade.json()["is_correct"], true);
    assert_eq!(ai_grade.json()["graded_by"], "ai");

    http.assert_sent(|req| {
        req.url() == "https://grader.example.test/v1/chat/completions" && req.data()["model"] == "grader-model"
    });

    Ok(())
}

#[laravel::test]
async fn study_preferences_fsrs_scheduling_undo_and_daily_limits(app: Application) -> laravel::Result<()> {
    // Direct unit check on FSRS-4.5 transitions
    let init_good = SpacedRepetitionService::review_with_scheduler(
        FsrsCardState {
            ease_factor: 2.5,
            interval_days: 0,
            repetitions: 0,
            fsrs_stability: 0.0,
            fsrs_difficulty: 0.0,
            fsrs_lapses: 0,
            last_reviewed_at: None,
        },
        ReviewRating::Good,
        SchedulerAlgorithm::Fsrs,
        laravel::now(),
    );
    assert_eq!(init_good.interval_days, 3);
    assert_eq!(init_good.repetitions, 1);
    assert!(init_good.fsrs_stability > 3.0);

    let user = User::factory().create().await?;

    // Validation bounds on study preferences
    app.put("/settings/study-preferences")
        .acting_as(&user)
        .json(json!({
            "scheduler": "fsrs",
            "daily_new_limit": 0,
            "daily_review_limit": 2500
        }))
        .await
        .assert_unprocessable();

    // Save FSRS + daily limits (1 new card, 2 reviews per day)
    app.put("/settings/study-preferences")
        .acting_as(&user)
        .from("/settings")
        .json(json!({
            "scheduler": "fsrs",
            "daily_new_limit": 1,
            "daily_review_limit": 2
        }))
        .await
        .assert_redirect_to("/settings");

    let refreshed_user = User::find_or_fail(user.id).await?;
    assert_eq!(refreshed_user.scheduler, SchedulerAlgorithm::Fsrs);
    assert_eq!(refreshed_user.daily_new_limit, Some(1));
    assert_eq!(refreshed_user.daily_review_limit, Some(2));

    let deck = Deck::factory()
        .for_(Deck::user, &refreshed_user)
        .state(|d, _| d.status(DeckStatus::Ready))
        .create()
        .await?;

    let past_due = laravel::now().minus(1.day()).timestamp();
    // 2 due review cards + 3 brand-new due cards
    let mut review_cards = Vec::new();
    for i in 0..2 {
        let card = Flashcard::factory()
            .for_(Flashcard::deck, &deck)
            .state(move |c, _| {
                c.front(format!("Review Card {i}"))
                    .repetitions(2)
                    .interval_days(4)
                    .fsrs_stability(4.0)
                    .fsrs_difficulty(5.0)
                    .next_review_at(past_due)
                    .last_reviewed_at(Some(laravel::now().minus(5.days()).timestamp()))
            })
            .create()
            .await?;
        review_cards.push(card);
    }

    let mut new_cards = Vec::new();
    for i in 0..3 {
        let card = Flashcard::factory()
            .for_(Flashcard::deck, &deck)
            .state(move |c, _| c.front(format!("New Card {i}")).next_review_at(past_due))
            .create()
            .await?;
        new_cards.push(card);
    }

    // With daily_new_limit=1 and daily_review_limit=2, only 2 review + 1 new = 3 cards are shown (2 hidden)
    app.get(format!("/decks/{}/study", deck.id))
        .acting_as(&refreshed_user)
        .await
        .assert_inertia()
        .component("Study/Show")
        .equals("scheduler", "fsrs")
        .has_count("cards", 3)
        .equals("daily_limits.hidden_by_limit", 2);

    app.get("/study/due")
        .acting_as(&refreshed_user)
        .await
        .assert_inertia()
        .component("Study/Show")
        .has_count("cards", 3)
        .equals("daily_limits.hidden_by_limit", 2);

    app.get(format!("/decks/{}", deck.id))
        .acting_as(&refreshed_user)
        .await
        .assert_inertia()
        .equals("due_count", 3);

    let dash = app.get("/dashboard").acting_as(&refreshed_user).await.assert_inertia();
    dash.load_deferred_props().await.equals("stats.total_due_cards", 3);

    // Reviewing a new card under FSRS updates stability/difficulty and decrements remaining daily new budget
    let review_res = app
        .post(format!("/flashcards/{}/reviews", new_cards[0].id))
        .acting_as(&refreshed_user)
        .json(json!({ "rating": "good" }))
        .await;
    review_res.assert_ok();
    let review_json = review_res.json();
    assert_eq!(review_json["interval_days"], 3);
    assert!(review_json["fsrs_stability"].as_f64().unwrap_or(0.0) > 3.0);
    assert_eq!(review_json["previous_state"]["fsrs_stability"], 0.0);

    // Daily new limit (1) is now exhausted, so remaining due cards are only the 2 review cards
    app.get(format!("/decks/{}/study", deck.id))
        .acting_as(&refreshed_user)
        .await
        .assert_inertia()
        .has_count("cards", 2)
        .equals("daily_limits.new_studied_today", 1)
        .equals("daily_limits.hidden_by_limit", 2);

    // Undo restores exact previous FSRS state
    let undo_res = app
        .post(format!("/flashcards/{}/reviews/undo", new_cards[0].id))
        .acting_as(&refreshed_user)
        .json(json!({
            "review_log_id": review_json["review_log_id"],
            "previous_ease_factor": review_json["previous_state"]["ease_factor"],
            "previous_interval_days": review_json["previous_state"]["interval_days"],
            "previous_repetitions": review_json["previous_state"]["repetitions"],
            "previous_fsrs_stability": review_json["previous_state"]["fsrs_stability"],
            "previous_fsrs_difficulty": review_json["previous_state"]["fsrs_difficulty"],
            "previous_fsrs_lapses": review_json["previous_state"]["fsrs_lapses"],
            "previous_next_review_at": review_json["previous_state"]["next_review_at"],
            "previous_last_reviewed_at": review_json["previous_state"]["last_reviewed_at"],
            "had_progress": review_json["previous_state"]["had_progress"]
        }))
        .await;
    undo_res.assert_ok();

    let restored_card = Flashcard::find_or_fail(new_cards[0].id).await?;
    assert_eq!(restored_card.repetitions, 0);
    assert_eq!(restored_card.fsrs_stability, 0.0);
    assert_eq!(restored_card.fsrs_difficulty, 0.0);
    assert_eq!(
        ReviewLog::query()
            .filter(ReviewLog::flashcard_id.eq(new_cards[0].id))
            .count()
            .await?,
        0
    );

    Ok(())
}
