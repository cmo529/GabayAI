use app::events::{DeckGenerationNotified, DeckGenerationProgressed};
use app::models::{
    AiProvider, AiSetting, Deck, DeckStatus, Flashcard, GLOBAL_AI_SETTING_SCOPE, GenerationMode, QuizQuestion,
    QuizQuestionType, Source, SourceKind, User,
};
use app::services::google_ai_studio::{GoogleAiStudioError, GoogleAiStudioService};
use app::workflows::GenerateStudyDeck;
use laravel::http::{Method, client};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::{broadcast, workflow};

#[laravel::test]
async fn lists_google_ai_studio_models_filtering_for_text_generation(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models*",
            json!({
                "models": [
                    {
                        "name": "models/gemini-2.5-flash",
                        "displayName": "Gemini 2.5 Flash",
                        "description": "Fast multimodal model",
                        "inputTokenLimit": 1048576,
                        "outputTokenLimit": 65536,
                        "supportedGenerationMethods": ["generateContent", "countTokens"]
                    },
                    {
                        "name": "models/text-embedding-004",
                        "displayName": "Text Embedding 004",
                        "supportedGenerationMethods": ["embedContent"]
                    },
                    {
                        "name": "models/gemini-2.5-flash-preview-tts",
                        "displayName": "Gemini 2.5 Flash TTS",
                        "supportedGenerationMethods": ["generateContent"]
                    },
                    {
                        "name": "models/gemini-2.5-pro",
                        "displayName": "Gemini 2.5 Pro",
                        "supportedGenerationMethods": ["generateContent"]
                    }
                ]
            }),
        )
        .prevent_stray_requests();

    let google_ai = GoogleAiStudioService::new();
    let models = google_ai.list_models("AIzaTestKey123456").await?;

    assert_eq!(models.len(), 2);
    assert_eq!(models[0].name, "gemini-2.5-flash");
    assert_eq!(models[0].display_name, "Gemini 2.5 Flash");
    assert_eq!(models[1].name, "gemini-2.5-pro");

    http.assert_sent(|req| {
        req.method() == Method::GET
            && req
                .url()
                .starts_with("https://generativelanguage.googleapis.com/v1beta/models")
            && req.has_header("x-goog-api-key", "AIzaTestKey123456")
    });

    Ok(())
}

#[laravel::test]
async fn generates_structured_material_ignoring_thoughts_and_retrying_malformed_json(
    _app: Application,
) -> laravel::Result<()> {
    let valid_payload = json!({
        "flashcards": [
            {
                "front": "What is a B-tree index?",
                "back": "A self-balancing search tree optimized for disk-backed database range queries.",
                "hint": "Balanced multi-way tree.",
                "explanation": "Keeps height logarithmic so lookups take very few page reads."
            }
        ],
        "quiz_questions": [
            {
                "question": "Why do relational databases favor B+ trees over binary search trees?",
                "options": [
                    "High branching factor minimizes disk I/O",
                    "They require zero memory",
                    "They disallow range scans",
                    "They only store integers"
                ],
                "correct_index": 0,
                "rationale": "Wide nodes pack many keys per disk page, keeping tree height shallow."
            }
        ]
    });

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            client::sequence()
                .push(json!({
                    "candidates": [{
                        "content": {
                            "parts": [{ "text": "{ malformed json" }]
                        }
                    }]
                }))
                .push(json!({
                    "candidates": [{
                        "content": {
                            "parts": [
                                { "text": "internal chain of thought", "thought": true },
                                { "text": valid_payload.to_string() }
                            ]
                        }
                    }]
                })),
        )
        .prevent_stray_requests();

    let google_ai = GoogleAiStudioService::new();
    let material = google_ai
        .generate_study_material(
            "AIzaTestKey123456",
            "models/gemini-2.5-flash",
            "B-tree notes...",
            0,
            1,
            GenerationMode::Both,
        )
        .await?;

    assert_eq!(material.flashcards.len(), 1);
    assert_eq!(material.quiz_questions.len(), 1);
    assert_eq!(material.quiz_questions[0].correct_index, 0);
    http.assert_sent_count(2);
    http.assert_sent(|req| {
        req.method() == Method::POST
            && req.has_header("x-goog-api-key", "AIzaTestKey123456")
            && req.data()["generationConfig"]["responseMimeType"] == "application/json"
            && req.data()["generationConfig"]["responseJsonSchema"]["type"] == "object"
    });

    Ok(())
}

#[laravel::test]
async fn classifies_google_ai_studio_auth_missing_model_and_rate_limit_errors(_app: Application) {
    let google_ai = GoogleAiStudioService::new();

    let missing = google_ai
        .list_models("   ")
        .await
        .expect_err("expected missing key error");
    assert!(matches!(missing, GoogleAiStudioError::MissingApiKey));

    let _http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models*",
            client::sequence()
                .push(client::response().status(400).json(json!({
                    "error": {
                        "code": 400,
                        "message": "API key not valid. Please pass a valid API key.",
                        "status": "INVALID_ARGUMENT"
                    }
                })))
                .push(client::response().status(404).json(json!({
                    "error": {
                        "code": 404,
                        "message": "models/missing-model is not found",
                        "status": "NOT_FOUND"
                    }
                })))
                .push(client::response().status(429).json(json!({
                    "error": {
                        "code": 429,
                        "message": "Quota exceeded",
                        "status": "RESOURCE_EXHAUSTED"
                    }
                })))
                .push(client::response().status(429).json(json!({
                    "error": {
                        "code": 429,
                        "message": "Quota exceeded",
                        "status": "RESOURCE_EXHAUSTED"
                    }
                })))
                .push(client::response().status(429).json(json!({
                    "error": {
                        "code": 429,
                        "message": "Quota exceeded",
                        "status": "RESOURCE_EXHAUSTED"
                    }
                }))),
        )
        .prevent_stray_requests();

    let invalid_key = google_ai
        .list_models("bad-key")
        .await
        .expect_err("expected invalid api key");
    assert!(matches!(invalid_key, GoogleAiStudioError::InvalidApiKey { .. }));

    let missing_model = google_ai
        .generate_study_material("AIzaKey", "missing-model", "Notes", 0, 1, GenerationMode::Both)
        .await
        .expect_err("expected model not found");
    assert!(matches!(missing_model, GoogleAiStudioError::ModelNotFound { .. }));

    let rate_limited = google_ai
        .generate_study_material("AIzaKey", "gemini-2.5-flash", "Notes", 0, 1, GenerationMode::Both)
        .await
        .expect_err("expected rate limit");
    assert!(matches!(rate_limited, GoogleAiStudioError::RateLimited { .. }));
}

#[laravel::test]
async fn admins_can_save_test_preserve_and_clear_global_ai_settings_and_users_are_forbidden(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let user = User::factory().create().await?;
    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models*",
            json!({
                "models": [
                    {
                        "name": "models/gemini-2.5-flash",
                        "displayName": "Gemini 2.5 Flash",
                        "supportedGenerationMethods": ["generateContent"]
                    }
                ]
            }),
        )
        .prevent_stray_requests();

    // Regular users cannot view, update, probe, or clear global AI settings...
    app.get("/admin/ai-settings").acting_as(&user).await.assert_forbidden();
    app.put("/admin/ai-settings")
        .acting_as(&user)
        .form([
            ("ai_provider", "google_ai_studio"),
            ("ollama_base_url", "http://localhost:11434"),
            ("default_model", "llama3.2"),
            ("google_ai_default_model", "gemini-2.5-flash"),
        ])
        .await
        .assert_forbidden();
    app.get("/admin/ai-settings/ollama-models")
        .acting_as(&user)
        .await
        .assert_forbidden();
    app.post("/admin/ai-settings/google-ai-models")
        .acting_as(&user)
        .json(json!({ "api_key": null }))
        .await
        .assert_forbidden();
    app.delete("/admin/ai-settings/cache")
        .acting_as(&user)
        .await
        .assert_forbidden();

    // User settings page hides all AI model/provider props and rejects PUT /settings...
    app.get("/settings")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Settings/Edit")
        .missing("ai_provider")
        .missing("default_model")
        .missing("google_ai_default_model")
        .missing("google_api_key_preview")
        .missing("token_cache_stats");

    app.put("/settings")
        .acting_as(&user)
        .form([("ai_provider", "ollama")])
        .await
        .assert_status(405);

    app.put("/admin/ai-settings")
        .acting_as(&admin)
        .form([
            ("ai_provider", "google_ai_studio"),
            ("ollama_base_url", "http://localhost:11434"),
            ("default_model", "llama3.2"),
            ("google_ai_default_model", "gemini-2.5-flash"),
            ("google_ai_api_key", "AIzaSecretKey9876"),
        ])
        .await
        .assert_redirect_to("/admin/ai-settings");

    let resolved = AiSetting::resolved().await?;
    assert_eq!(resolved.ai_provider, AiProvider::GoogleAiStudio);
    assert_eq!(resolved.google_ai_default_model, "gemini-2.5-flash");
    assert_eq!(resolved.google_ai_api_key.as_deref(), Some("AIzaSecretKey9876"));
    assert!(resolved.has_saved_google_api_key);

    // Admin AI settings page masks the API key, defers provider probing, and never exposes raw plaintext...
    let settings_page = app.get("/admin/ai-settings").acting_as(&admin).await.assert_inertia();
    settings_page
        .component("Admin/AiSettings")
        .equals("ai_provider", "google_ai_studio")
        .equals("has_saved_google_api_key", true)
        .equals("google_api_key_preview", "AIza••••9876")
        .deferred("default", &["provider_status"]);

    http.assert_sent_count(0);

    settings_page
        .load_deferred_props()
        .await
        .equals("provider_status.google_connected", true)
        .has_count("provider_status.google_models", 1);

    // Admin health endpoint can verify using the saved encrypted global key...
    app.post("/admin/ai-settings/google-ai-models")
        .acting_as(&admin)
        .json(json!({ "api_key": null }))
        .await
        .assert_ok()
        .assert_json(json!({
            "connected": true,
            "key_source": "saved",
            "error": null
        }));

    // Updating settings with blank API key preserves the saved key...
    app.put("/admin/ai-settings")
        .acting_as(&admin)
        .form([
            ("ai_provider", "google_ai_studio"),
            ("ollama_base_url", "http://localhost:11434"),
            ("default_model", "llama3.2"),
            ("google_ai_default_model", "gemini-2.5-pro"),
            ("google_ai_api_key", ""),
        ])
        .await
        .assert_redirect_to("/admin/ai-settings");

    let preserved = AiSetting::resolved().await?;
    assert_eq!(preserved.google_ai_default_model, "gemini-2.5-pro");
    assert_eq!(preserved.google_ai_api_key.as_deref(), Some("AIzaSecretKey9876"));

    // Clearing removes the saved key...
    app.put("/admin/ai-settings")
        .acting_as(&admin)
        .json(json!({
            "ai_provider": "ollama",
            "ollama_base_url": "http://localhost:11434",
            "default_model": "llama3.2",
            "google_ai_default_model": "gemini-2.5-pro",
            "clear_google_api_key": true
        }))
        .await
        .assert_redirect_to("/admin/ai-settings");

    let cleared = AiSetting::resolved().await?;
    assert_eq!(cleared.ai_provider, AiProvider::Ollama);
    assert!(!cleared.has_saved_google_api_key);

    http.assert_sent(|req| req.has_header("x-goog-api-key", "AIzaSecretKey9876"));

    Ok(())
}

#[laravel::test]
async fn workflow_generates_deck_with_google_ai_studio_and_validates_missing_key(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let workflows = workflow::fake();

    let mut setting = create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    // Without a key configured, deck creation fails cleanly even if client tries to inject provider/model...
    app.post("/decks")
        .acting_as(&user)
        .from("/decks/create")
        .form([
            ("title", "Cloud Deck Without Key"),
            ("ai_provider", "ollama"),
            ("model_name", "llama3.2"),
            ("raw_notes", "Some study notes"),
        ])
        .await
        .assert_invalid(&["ai_provider"]);

    update!(setting {
        google_ai_api_key: Some("AIzaWorkflowKey42".to_owned()),
    })
    .await?;

    // Regular user deck creation always uses global AI settings and ignores client-supplied overrides...
    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "Operating Systems"),
            ("ai_provider", "ollama"),
            ("model_name", "llama3.2"),
            (
                "raw_notes",
                "Paging divides virtual memory into fixed-size pages mapped to physical frames.",
            ),
        ])
        .await
        .assert_redirect();

    let deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("Operating Systems"))
        .await?
        .expect("google ai deck created");
    assert_eq!(deck.ai_provider, AiProvider::GoogleAiStudio);
    assert_eq!(deck.model_name, "gemini-2.5-flash");
    workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == deck.id && run.user_id == user.id);

    drop(workflows);

    let llm_json = json!({
        "flashcards": [
            {
                "front": "What is paging?",
                "back": "A memory management scheme that maps fixed-size virtual pages to physical frames.",
                "hint": "Eliminates external fragmentation.",
                "explanation": "The page table translates virtual page numbers to frame numbers."
            }
        ],
        "quiz_questions": [
            {
                "question": "What does a page table map?",
                "options": [
                    "Virtual pages to physical frames",
                    "CPU registers to disk sectors",
                    "Threads to sockets",
                    "MAC addresses to ports"
                ],
                "correct_index": 0,
                "rationale": "Page tables store virtual-to-physical frame mappings."
            }
        ]
    });

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            json!({
                "candidates": [{
                    "content": {
                        "parts": [{ "text": llm_json.to_string() }]
                    }
                }]
            }),
        )
        .prevent_stray_requests();
    let broadcasts = broadcast::fake();

    let run = app.workflow(GenerateStudyDeck::new(deck.id, user.id)).await;

    run.assert_completed();
    run.assert_step_ran("extract-and-chunk");
    run.assert_step_ran("process-chunk-0");
    run.assert_step_ran("finalize-deck");

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Ready);
    assert_eq!(refreshed.completed_chunks, 1);

    let cards = Flashcard::query()
        .filter(Flashcard::deck_id.eq(deck.id))
        .count()
        .await?;
    let questions = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(deck.id))
        .count()
        .await?;
    assert_eq!(cards, 1);
    assert_eq!(questions, 1);

    http.assert_sent(|req| {
        req.method() == Method::POST
            && req.url() == "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
            && req.has_header("x-goog-api-key", "AIzaWorkflowKey42")
    });
    broadcasts.assert_broadcasted_where::<DeckGenerationProgressed>(|event| {
        event.channels.contains(&format!("private-decks.{}", deck.id)) && event.payload["status"] == "ready"
    });

    Ok(())
}

#[laravel::test]
async fn streams_quiz_explanation_deltas_from_google_ai_studio_sse(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaStreamKey99".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    let deck = create!(Deck {
        user: &user,
        title: "Networks",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let question = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;

    let sse_body = concat!(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"internal thinking\",\"thought\":true}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Great \"}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"explanation!\"}]}}]}\n\n",
    );

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:streamGenerateContent*",
            client::response()
                .header("content-type", "text/event-stream")
                .body(sse_body),
        )
        .prevent_stray_requests();

    app.post(format!("/quiz-questions/{}/explanations", question.id))
        .acting_as(&user)
        .json(json!({ "selected_index": 0 }))
        .await
        .assert_ok()
        .assert_see("Great explanation!")
        .assert_dont_see("internal thinking");

    http.assert_sent(|req| {
        req.method() == Method::POST
            && req.url().contains(":streamGenerateContent")
            && req.url().contains("alt=sse")
            && req.has_header("x-goog-api-key", "AIzaStreamKey99")
    });

    Ok(())
}

#[laravel::test]
async fn google_ai_health_endpoint_requires_authentication_and_admin_role(app: Application) -> laravel::Result<()> {
    app.post("/admin/ai-settings/google-ai-models")
        .json(json!({ "api_key": "AIzaKey" }))
        .await
        .assert_unauthorized();

    let regular = User::factory().create().await?;
    app.post("/admin/ai-settings/google-ai-models")
        .acting_as(&regular)
        .json(json!({ "api_key": "AIzaKey" }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn google_ai_schema_allows_uncapped_items_and_deduplicates_within_chunk(
    _app: Application,
) -> laravel::Result<()> {
    let schema = GoogleAiStudioService::study_material_schema(GenerationMode::Both);
    let flashcards_schema = &schema["properties"]["flashcards"];
    let quiz_schema = &schema["properties"]["quiz_questions"];
    assert!(flashcards_schema.get("minItems").is_none());
    assert!(flashcards_schema.get("maxItems").is_none());
    assert!(quiz_schema.get("minItems").is_none());
    assert!(quiz_schema.get("maxItems").is_none());
    assert_eq!(
        quiz_schema["items"]["properties"]["question_type"]["enum"],
        json!([
            "single_choice",
            "multiple_select",
            "true_false",
            "matching",
            "short_answer"
        ])
    );
    assert_eq!(quiz_schema["items"]["properties"]["options"]["maxItems"], 6);
    assert_eq!(quiz_schema["items"]["properties"]["correct_indices"]["maxItems"], 6);
    assert_eq!(quiz_schema["items"]["properties"]["matching_pairs"]["maxItems"], 6);

    let mut flashcards: Vec<_> = (1..=10)
        .map(|i| {
            json!({
                "front": format!("Concept {i}"),
                "back": format!("Definition {i}"),
                "hint": null,
                "explanation": null
            })
        })
        .collect();
    // Duplicate with numbered prefix and extra whitespace should be collapsed
    flashcards.push(json!({
        "front": "1.   concept 1 ",
        "back": "Duplicate definition",
        "hint": null,
        "explanation": null
    }));

    let mut quiz_questions: Vec<_> = (1..=12)
        .map(|i| {
            json!({
                "question": format!("Question {i}?"),
                "options": ["Opt A", "Opt B", "Opt C", "Opt D"],
                "correct_index": i % 4,
                "rationale": format!("Rationale {i}")
            })
        })
        .collect();
    // Duplicate with Q-prefix should be collapsed
    quiz_questions.push(json!({
        "question": "Q2: question 2?",
        "options": ["Opt A", "Opt B", "Opt C", "Opt D"],
        "correct_index": 2,
        "rationale": "Duplicate rationale"
    }));

    let payload = json!({
        "flashcards": flashcards,
        "quiz_questions": quiz_questions
    });

    let _http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            json!({
                "candidates": [{
                    "content": {
                        "parts": [{ "text": payload.to_string() }]
                    }
                }]
            }),
        )
        .prevent_stray_requests();

    let google_ai = GoogleAiStudioService::new();
    let material = google_ai
        .generate_study_material(
            "AIzaTestKey123456",
            "gemini-2.5-flash",
            "Quiz chunk...",
            0,
            1,
            GenerationMode::Both,
        )
        .await?;

    assert_eq!(material.flashcards.len(), 10);
    assert_eq!(material.quiz_questions.len(), 12);

    Ok(())
}

#[laravel::test]
async fn google_ai_supports_flashcards_only_and_quiz_only_modes(_app: Application) -> laravel::Result<()> {
    let cards_schema = GoogleAiStudioService::study_material_schema(GenerationMode::FlashcardsOnly);
    assert_eq!(cards_schema["required"], json!(["flashcards"]));
    assert!(cards_schema["properties"].get("flashcards").is_some());
    assert!(cards_schema["properties"].get("quiz_questions").is_none());

    let quiz_schema = GoogleAiStudioService::study_material_schema(GenerationMode::QuizOnly);
    assert_eq!(quiz_schema["required"], json!(["quiz_questions"]));
    assert!(quiz_schema["properties"].get("quiz_questions").is_some());
    assert!(quiz_schema["properties"].get("flashcards").is_none());

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            client::sequence()
                .push(json!({
                    "candidates": [{
                        "content": {
                            "parts": [{
                                "text": json!({
                                    "flashcards": [
                                        { "front": "What is DNS?", "back": "Translates domain names to IP addresses." }
                                    ]
                                }).to_string()
                            }]
                        }
                    }]
                }))
                .push(json!({
                    "candidates": [{
                        "content": {
                            "parts": [{
                                "text": json!({
                                    "quiz_questions": [
                                        {
                                            "question": "Which protocol resolves domain names?",
                                            "options": ["DNS", "ARP", "ICMP", "FTP"],
                                            "correct_index": 0,
                                            "rationale": "DNS resolves hostnames to IP addresses."
                                        }
                                    ]
                                }).to_string()
                            }]
                        }
                    }]
                }))
                // Empty flashcards in FlashcardsOnly mode should fail after 2 attempts
                .push(json!({
                    "candidates": [{
                        "content": {
                            "parts": [{ "text": json!({ "flashcards": [] }).to_string() }]
                        }
                    }]
                }))
                .push(json!({
                    "candidates": [{
                        "content": {
                            "parts": [{ "text": json!({ "flashcards": [] }).to_string() }]
                        }
                    }]
                })),
        )
        .prevent_stray_requests();

    let google_ai = GoogleAiStudioService::new();

    let cards_only = google_ai
        .generate_study_material(
            "AIzaTestKey123456",
            "gemini-2.5-flash",
            "DNS notes",
            0,
            1,
            GenerationMode::FlashcardsOnly,
        )
        .await?;
    assert_eq!(cards_only.flashcards.len(), 1);
    assert!(cards_only.quiz_questions.is_empty());

    let quiz_only = google_ai
        .generate_study_material(
            "AIzaTestKey123456",
            "gemini-2.5-flash",
            "DNS notes",
            0,
            1,
            GenerationMode::QuizOnly,
        )
        .await?;
    assert!(quiz_only.flashcards.is_empty());
    assert_eq!(quiz_only.quiz_questions.len(), 1);

    let empty_err = google_ai
        .generate_study_material(
            "AIzaTestKey123456",
            "gemini-2.5-flash",
            "DNS notes",
            0,
            1,
            GenerationMode::FlashcardsOnly,
        )
        .await
        .expect_err("expected InvalidContent for empty flashcards in FlashcardsOnly mode");
    assert!(matches!(empty_err, GoogleAiStudioError::InvalidContent { .. }));

    http.assert_sent_count(4);

    Ok(())
}

#[laravel::test]
async fn google_ai_supports_multi_type_quiz_generation_and_explanations(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaMultiTypeKey".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    let deck = create!(Deck {
        user: &user,
        title: "Systems Multi-Type",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let multi_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck)
        .multiple_select()
        .create()
        .await?;
    let match_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck)
        .matching()
        .create()
        .await?;

    let sse_body = concat!(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Clarification \"}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"complete.\"}]}}]}\n\n",
    );

    let generated_json = json!({
        "quiz_questions": [
            {
                "question_type": "multiple_select",
                "question": "Which two traits belong to ACID?",
                "options": ["Atomicity", "Sharding", "Durability", "Gossip"],
                "correct_indices": [0, 2],
                "matching_pairs": [],
                "rationale": "Atomicity and Durability are ACID properties."
            },
            {
                "question_type": "matching",
                "question": "Match each term to its role.",
                "options": [],
                "correct_indices": [],
                "matching_pairs": [
                    { "left": "MMU", "right": "Translates virtual addresses" },
                    { "left": "TLB", "right": "Caches page table entries" }
                ],
                "rationale": "The MMU uses the TLB for fast address translation."
            }
        ]
    });

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            json!({
                "candidates": [{
                    "content": {
                        "parts": [{ "text": generated_json.to_string() }]
                    }
                }]
            }),
        )
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:streamGenerateContent*",
            client::sequence()
                .push(
                    client::response()
                        .header("content-type", "text/event-stream")
                        .body(sse_body),
                )
                .push(
                    client::response()
                        .header("content-type", "text/event-stream")
                        .body(sse_body),
                ),
        )
        .prevent_stray_requests();

    let google_ai = GoogleAiStudioService::new();
    let generated = google_ai
        .generate_study_material(
            "AIzaMultiTypeKey",
            "gemini-2.5-flash",
            "ACID and virtual memory notes",
            0,
            1,
            GenerationMode::QuizOnly,
        )
        .await?;

    assert_eq!(generated.quiz_questions.len(), 2);
    assert_eq!(
        generated.quiz_questions[0].question_type,
        QuizQuestionType::MultipleSelect
    );
    assert_eq!(generated.quiz_questions[1].question_type, QuizQuestionType::Matching);

    app.post(format!("/quiz-questions/{}/explanations", multi_q.id))
        .acting_as(&user)
        .json(json!({ "selected_indices": [0, 1] }))
        .await
        .assert_ok()
        .assert_see("Clarification complete.");

    app.post(format!("/quiz-questions/{}/explanations", match_q.id))
        .acting_as(&user)
        .json(json!({ "selected_matches": [0, 2, 1] }))
        .await
        .assert_ok()
        .assert_see("Clarification complete.");

    app.post(format!("/quiz-questions/{}/explanations", match_q.id))
        .acting_as(&user)
        .json(json!({ "selected_matches": [0] }))
        .await
        .assert_unprocessable();

    http.assert_sent(|req| {
        req.url().contains(":streamGenerateContent")
            && req.data()["contents"][0]["parts"][0]["text"]
                .as_str()
                .is_some_and(|text| text.contains("Multiple-Answer Question:"))
    });
    http.assert_sent(|req| {
        req.url().contains(":streamGenerateContent")
            && req.data()["contents"][0]["parts"][0]["text"]
                .as_str()
                .is_some_and(|text| text.contains("Matching Question:") && text.contains("(Wrong)"))
    });

    Ok(())
}

#[laravel::test]
async fn retries_transient_google_ai_rate_limit_and_succeeds(_app: Application) -> laravel::Result<()> {
    let valid_payload = json!({
        "flashcards": [
            { "front": "What is TLS?", "back": "Transport Layer Security encrypts traffic." }
        ],
        "quiz_questions": []
    });

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            client::sequence()
                .push(client::response().status(429).json(json!({
                    "error": { "code": 429, "message": "Rate limit", "status": "RESOURCE_EXHAUSTED" }
                })))
                .push(json!({
                    "candidates": [{
                        "content": { "parts": [{ "text": valid_payload.to_string() }] }
                    }]
                })),
        )
        .prevent_stray_requests();

    let google_ai = GoogleAiStudioService::new();
    let material = google_ai
        .generate_study_material(
            "AIzaRetryKey",
            "gemini-2.5-flash",
            "TLS notes",
            0,
            1,
            GenerationMode::FlashcardsOnly,
        )
        .await?;

    assert_eq!(material.flashcards.len(), 1);
    http.assert_sent_count(2);

    Ok(())
}

#[laravel::test]
async fn quiz_explanation_returns_422_when_google_api_key_is_missing(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    let deck = create!(Deck {
        user: &user,
        title: "Cloud Quiz",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let question = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;

    app.post(format!("/quiz-questions/{}/explanations", question.id))
        .acting_as(&user)
        .json(json!({ "selected_index": 0 }))
        .await
        .assert_unprocessable();

    Ok(())
}

#[laravel::test]
async fn classifies_google_ai_studio_high_demand_503_errors(app: Application) -> laravel::Result<()> {
    let high_demand_body = json!({
        "error": {
            "code": 503,
            "message": "This model is currently experiencing high demand. Spikes in demand are usually temporary. Please try again later.",
            "status": "UNAVAILABLE"
        }
    });

    let _http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models*",
            client::response().status(503).json(high_demand_body),
        )
        .prevent_stray_requests();

    let google_ai = GoogleAiStudioService::new();

    let list_err = google_ai
        .list_models("AIzaTestKey")
        .await
        .expect_err("expected HighDemand from list_models");
    assert!(matches!(
        list_err,
        GoogleAiStudioError::HighDemand { ref message, .. } if message.contains("high demand")
    ));

    let gen_err = google_ai
        .generate_study_material("AIzaTestKey", "gemini-2.5-flash", "Notes", 0, 1, GenerationMode::Both)
        .await
        .expect_err("expected HighDemand from generate_study_material");
    assert!(matches!(
        gen_err,
        GoogleAiStudioError::HighDemand { ref model, ref message }
            if model == "gemini-2.5-flash" && message.contains("high demand")
    ));

    let user = User::factory().create().await?;
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaExplainKey".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;
    let deck = create!(Deck {
        user: &user,
        title: "High Demand Quiz",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;
    let question = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;

    let response = app
        .post(format!("/quiz-questions/{}/explanations", question.id))
        .acting_as(&user)
        .json(json!({ "selected_index": 0 }))
        .await;
    response.assert_status(503).assert_see("high demand");

    Ok(())
}

#[laravel::test]
async fn workflow_broadcasts_high_demand_notices_on_retry_and_failure(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaWorkflowKey".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    let deck = create!(Deck {
        user: &user,
        title: "Cloud Concurrency",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        status: DeckStatus::Pending,
    })
    .await?;
    create!(Source {
        deck: &deck,
        kind: SourceKind::Paste,
        raw_text: Some("Mutexes protect shared state across concurrent threads.".to_owned()),
    })
    .await?;

    let _http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            client::response().status(503).json(json!({
                "error": {
                    "code": 503,
                    "message": "This model is currently experiencing high demand. Spikes in demand are usually temporary. Please try again later.",
                    "status": "UNAVAILABLE"
                }
            })),
        )
        .prevent_stray_requests();
    let broadcasts = broadcast::fake();

    let run = app.workflow(GenerateStudyDeck::new(deck.id, user.id)).await;
    run.assert_retrying("process-chunk-0");

    let during_retry = Deck::find_or_fail(deck.id).await?;
    assert_eq!(during_retry.status, DeckStatus::Processing);
    assert!(
        during_retry
            .error_message
            .as_deref()
            .is_some_and(|msg| msg.to_ascii_lowercase().contains("high demand"))
    );

    broadcasts.assert_broadcasted_where::<DeckGenerationNotified>(|event| {
        event
            .channels
            .contains(&format!("private-users.{}.notifications", user.id))
            && event.channels.contains(&format!("private-decks.{}", deck.id))
            && event.payload["code"] == "high_demand"
            && event.payload["level"] == "warning"
            && event.payload["retrying"] == true
    });

    app.travel(5.seconds());
    run.advance().await;
    run.assert_retrying("process-chunk-0");

    app.travel(15.seconds());
    run.advance().await;
    run.assert_failed();

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Failed);

    broadcasts.assert_broadcasted_where::<DeckGenerationNotified>(|event| {
        event
            .channels
            .contains(&format!("private-users.{}.notifications", user.id))
            && event.channels.contains(&format!("private-decks.{}", deck.id))
            && event.payload["code"] == "high_demand"
            && event.payload["level"] == "error"
            && event.payload["retrying"] == false
    });

    Ok(())
}

#[laravel::test]
async fn decks_create_hides_provider_models_and_admin_ai_settings_surfaces_provider_api_error(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let user = User::factory().create().await?;
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaCreateKey".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models*",
            client::response().status(503).json(json!({
                "error": {
                    "code": 503,
                    "message": "This model is currently experiencing high demand.",
                    "status": "UNAVAILABLE"
                }
            })),
        )
        .prevent_stray_requests();

    app.get("/decks/create")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Decks/Create")
        .equals("ai_configured", true)
        .missing("default_provider")
        .missing("default_model")
        .missing("provider_models");

    http.assert_sent_count(0);

    let page = app.get("/admin/ai-settings").acting_as(&admin).await.assert_inertia();
    page.component("Admin/AiSettings")
        .deferred("default", &["provider_status"]);

    page.load_deferred_props()
        .await
        .equals("provider_status.google_connected", false)
        .has_count("provider_status.google_models", 0)
        .satisfies("provider_status.google_connection_error", |msg: String| {
            msg.to_ascii_lowercase().contains("high demand")
        });

    Ok(())
}
