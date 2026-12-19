use app::models::{
    AiChunkCache, AiProvider, AiSetting, Deck, DeckStatus, Flashcard, GLOBAL_AI_SETTING_SCOPE, GenerationMode,
    QuizExplanationCache, QuizQuestion, QuizQuestionType, Source, SourceKind, User,
};
use app::services::DocumentParserService;
use app::services::ai::{ExplanationStreamFormatter, explanation_max_output_tokens};
use app::services::google_ai_studio::{GeminiTask, GoogleAiStudioService};
use app::workflows::GenerateStudyDeck;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::{broadcast, storage};

fn sample_jpeg_bytes() -> Vec<u8> {
    vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01,
        0x00, 0x00, 0xFF, 0xD9,
    ]
}

#[test]
fn explanation_stream_formatter_decodes_chunk_split_json_escapes_and_surrogates() {
    let mut formatter = ExplanationStreamFormatter::new(QuizQuestionType::SingleChoice, false);
    let parts = [
        "  {",
        "\"why_wrong\":\"You picked ",
        "\\\"UDP\\\"\\n",
        "which skips \\u2014 ",
        "handshakes \\uD83D",
        "\\uDE00.\",",
        "\"why_correct\":\"TCP guarantees ",
        "ordered delivery.\"}",
    ];

    let mut out = String::new();
    for part in parts {
        out.push_str(&formatter.push(part));
    }
    out.push_str(&formatter.finish());

    assert_eq!(
        out,
        "- **Why it's wrong:** You picked \"UDP\"\nwhich skips — handshakes 😀.\n- **Why it's correct:** TCP guarantees ordered delivery."
    );
}

#[test]
fn explanation_stream_formatter_supports_all_question_types_and_plain_passthrough() {
    let mut correct_tf = ExplanationStreamFormatter::new(QuizQuestionType::TrueFalse, true);
    let tf_out = format!(
        "{}{}",
        correct_tf.push(r#"{"why_correct":"UDP is connectionless."}"#),
        correct_tf.finish()
    );
    assert_eq!(tf_out, "- **Why it's correct:** UDP is connectionless.");

    let mut multi_wrong = ExplanationStreamFormatter::new(QuizQuestionType::MultipleSelect, false);
    let multi_out = format!(
        "{}{}",
        multi_wrong.push(r#"{"why_wrong":"Sharding is not in ACID.","why_correct":"Atomicity and Durability are."}"#),
        multi_wrong.finish()
    );
    assert_eq!(
        multi_out,
        "- **What was missed or wrong:** Sharding is not in ACID.\n- **Why the correct set fits:** Atomicity and Durability are."
    );

    let mut matching_wrong = ExplanationStreamFormatter::new(QuizQuestionType::Matching, false);
    let matching_out = format!(
        "{}{}",
        matching_wrong.push(r#"{"why_wrong":"DNS and ARP were swapped.","why_correct":"DNS resolves names."}"#),
        matching_wrong.finish()
    );
    assert_eq!(
        matching_out,
        "- **What was mismatched:** DNS and ARP were swapped.\n- **Why the pairs match:** DNS resolves names."
    );

    let mut passthrough = ExplanationStreamFormatter::new(QuizQuestionType::SingleChoice, true);
    let plain_out = format!(
        "{}{}{}",
        passthrough.push("Great "),
        passthrough.push("explanation!"),
        passthrough.finish()
    );
    assert_eq!(plain_out, "Great explanation!");
}

#[test]
fn thinking_config_adapts_safely_by_gemini_model_family() {
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-2.5-flash", GeminiTask::Explanation),
        Some(json!({ "thinkingBudget": 0 }))
    );
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("models/gemini-2.5-flash-lite", GeminiTask::StudyMaterial),
        Some(json!({ "thinkingBudget": 0 }))
    );
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-2.5-pro", GeminiTask::Explanation),
        Some(json!({ "thinkingBudget": 128 }))
    );
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-3-flash-preview", GeminiTask::Explanation),
        Some(json!({ "thinkingLevel": "MINIMAL" }))
    );
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-3-flash-preview", GeminiTask::StudyMaterial),
        Some(json!({ "thinkingLevel": "LOW" }))
    );
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-3-pro-preview", GeminiTask::Explanation),
        Some(json!({ "thinkingLevel": "LOW" }))
    );
    assert_eq!(
        GoogleAiStudioService::thinking_config_for_model("gemini-2.0-flash", GeminiTask::Explanation),
        None
    );
}

#[test]
fn document_parser_compacts_whitespace_toc_leaders_dividers_and_page_boilerplate() {
    let parser = DocumentParserService::new();
    let messy = concat!(
        "Operating   Systems\t\tOverview\n",
        "-------------------------\n",
        "Chapter 1 ............. 12\n",
        "Page 1 of 10\n",
        "\n\n\n\n",
        "Virtual memory   maps\u{00A0}\u{00A0}pages...\n",
        "- 2 -\n",
        "=== === ===\n",
        "Paging avoids fragmentation."
    );

    let normalized = parser
        .extract_text_from_bytes(SourceKind::Txt, messy.as_bytes())
        .expect("normalized");

    assert_eq!(
        normalized,
        "Operating Systems Overview\nChapter 1 12\n\nVirtual memory maps pages...\nPaging avoids fragmentation."
    );
}

#[laravel::test]
async fn quiz_explanation_caches_strict_json_responses_in_db_and_skips_repeat_api_calls(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mut setting = create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaCacheKey".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    let deck = create!(Deck {
        user: &user,
        title: "Caching Deck",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let question = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;

    let sse_body = concat!(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"{\\\"why_wrong\\\":\\\"Option B is wrong.\"}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"\\\",\\\"why_correct\\\":\\\"Option A is right.\\\"}\"}]}}],\"usageMetadata\":{\"promptTokenCount\":95,\"candidatesTokenCount\":22,\"thoughtsTokenCount\":0}}\n\n",
    );

    let http = client::fake()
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
                        .body(
                            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"{\\\"why_correct\\\":\\\"Option A fits directly.\\\"}\"}]}}],\"usageMetadata\":{\"promptTokenCount\":80,\"candidatesTokenCount\":14}}\n\n",
                        ),
                ),
        )
        .prevent_stray_requests();

    // 1. First request (wrong answer: index 1) -> cache miss, streams formatted markdown & saves cache
    app.post(format!("/quiz-questions/{}/explanations", question.id))
        .acting_as(&user)
        .json(json!({ "selected_index": 1 }))
        .await
        .assert_ok()
        .assert_header("x-gabay-cache", "miss")
        .assert_see("- **Why it's wrong:** Option B is wrong.")
        .assert_see("- **Why it's correct:** Option A is right.");

    http.assert_sent_count(1);
    http.assert_sent(|req| {
        let cfg = &req.data()["generationConfig"];
        cfg["responseMimeType"] == "application/json"
            && cfg["maxOutputTokens"] == explanation_max_output_tokens(false)
            && cfg["thinkingConfig"]["thinkingBudget"] == 0
            && cfg["responseJsonSchema"]["required"] == json!(["why_wrong", "why_correct"])
    });

    let cached_wrong = QuizExplanationCache::first_where(
        QuizExplanationCache::quiz_question_id.eq(question.id) & QuizExplanationCache::answer_signature.eq("single:1"),
    )
    .await?
    .expect("wrong explanation cached");
    assert_eq!(cached_wrong.prompt_tokens, 95);
    assert_eq!(cached_wrong.output_tokens, 22);
    assert_eq!(cached_wrong.hit_count, 0);

    // Clear the user's Google API key to prove cache hit never touches provider or requires key
    update!(setting {
        google_ai_api_key: None::<String>,
    })
    .await?;

    // 2. Repeat request with same answer -> DB cache hit, 0 new upstream calls
    app.post(format!("/quiz-questions/{}/explanations", question.id))
        .acting_as(&user)
        .json(json!({ "selected_index": 1 }))
        .await
        .assert_ok()
        .assert_header("x-gabay-cache", "hit")
        .assert_see("- **Why it's wrong:** Option B is wrong.")
        .assert_see("- **Why it's correct:** Option A is right.");

    http.assert_sent_count(1);

    let refreshed_wrong = QuizExplanationCache::find_or_fail(cached_wrong.id).await?;
    assert_eq!(refreshed_wrong.hit_count, 1);

    // 3. Different answer (correct: index 0) -> distinct cache key, uses correct-answer token cap
    update!(setting {
        google_ai_api_key: Some("AIzaCacheKey".to_owned()),
    })
    .await?;

    app.post(format!("/quiz-questions/{}/explanations", question.id))
        .acting_as(&user)
        .json(json!({ "selected_index": 0 }))
        .await
        .assert_ok()
        .assert_header("x-gabay-cache", "miss")
        .assert_see("- **Why it's correct:** Option A fits directly.");

    http.assert_sent_count(2);
    http.assert_sent(|req| {
        let cfg = &req.data()["generationConfig"];
        cfg["maxOutputTokens"] == explanation_max_output_tokens(true)
            && cfg["responseJsonSchema"]["required"] == json!(["why_correct"])
    });

    assert_eq!(
        QuizExplanationCache::query()
            .filter(QuizExplanationCache::quiz_question_id.eq(question.id))
            .count()
            .await?,
        2
    );

    Ok(())
}

#[laravel::test]
async fn ollama_explanation_uses_strict_json_num_predict_and_db_cache(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = create!(Deck {
        user: &user,
        title: "Ollama Cache Deck",
        ai_provider: AiProvider::Ollama,
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let question = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;

    let ndjson_body = concat!(
        "{\"message\":{\"content\":\"{\\\"why_correct\\\":\\\"\"},\"done\":false}\n",
        "{\"message\":{\"content\":\"Option A matches.\"},\"done\":false}\n",
        "{\"message\":{\"content\":\"\\\"}\"},\"done\":true,\"prompt_eval_count\":70,\"eval_count\":12}\n",
    );

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::response()
                .header("content-type", "application/x-ndjson")
                .body(ndjson_body),
        )
        .prevent_stray_requests();

    app.post(format!("/quiz-questions/{}/explanations", question.id))
        .acting_as(&user)
        .json(json!({ "selected_index": 0 }))
        .await
        .assert_ok()
        .assert_header("x-gabay-cache", "miss")
        .assert_see("- **Why it's correct:** Option A matches.");

    http.assert_sent_count(1);
    http.assert_sent(|req| {
        req.data()["format"]["required"] == json!(["why_correct"])
            && req.data()["options"]["num_predict"] == explanation_max_output_tokens(true)
    });

    app.post(format!("/quiz-questions/{}/explanations", question.id))
        .acting_as(&user)
        .json(json!({ "selected_index": 0 }))
        .await
        .assert_ok()
        .assert_header("x-gabay-cache", "hit")
        .assert_see("- **Why it's correct:** Option A matches.");

    http.assert_sent_count(1);

    let cached = QuizExplanationCache::first_where(QuizExplanationCache::quiz_question_id.eq(question.id))
        .await?
        .expect("ollama explanation cached");
    assert_eq!(cached.prompt_tokens, 70);
    assert_eq!(cached.output_tokens, 12);
    assert_eq!(cached.hit_count, 1);

    Ok(())
}

#[laravel::test]
async fn workflow_caches_identical_text_and_photo_chunks_per_user_and_isolates_across_users(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let _broadcasts = broadcast::fake();
    let user_a = User::factory().create().await?;
    let user_b = User::factory().create().await?;

    let payload = json!({
        "flashcards": [
            { "front": "What is DNS?", "back": "Translates domain names to IP addresses." }
        ],
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "Which protocol maps domain names to IP addresses?",
                "options": ["DNS", "ARP", "ICMP", "TCP"],
                "correct_indices": [0],
                "rationale": "DNS resolves hostnames."
            }
        ]
    });

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::sequence()
                .push(json!({
                    "message": { "content": payload.to_string() },
                    "prompt_eval_count": 320,
                    "eval_count": 95
                }))
                .push(json!({
                    "message": { "content": payload.to_string() },
                    "prompt_eval_count": 310,
                    "eval_count": 90
                }))
                .push(json!({
                    "message": { "content": payload.to_string() },
                    "prompt_eval_count": 500,
                    "eval_count": 80
                })),
        )
        .prevent_stray_requests();

    // Deck 1 for User A (text) -> miss (call #1)
    let deck_a1 = Deck::factory().for_(Deck::user, &user_a).pending().create().await?;
    create!(Source {
        deck: &deck_a1,
        kind: SourceKind::Paste,
        raw_text: Some("DNS translates human-readable domain names into IP addresses.".to_owned()),
    })
    .await?;

    app.workflow(GenerateStudyDeck::new(deck_a1.id, user_a.id))
        .await
        .assert_completed();
    http.assert_sent_count(1);

    // Deck 2 for User A (identical text) -> cache hit (0 new calls!)
    let deck_a2 = Deck::factory().for_(Deck::user, &user_a).pending().create().await?;
    create!(Source {
        deck: &deck_a2,
        kind: SourceKind::Paste,
        raw_text: Some("DNS translates human-readable domain names into IP addresses.".to_owned()),
    })
    .await?;

    app.workflow(GenerateStudyDeck::new(deck_a2.id, user_a.id))
        .await
        .assert_completed();
    http.assert_sent_count(1);
    assert_eq!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(deck_a2.id))
            .count()
            .await?,
        1
    );

    let chunk_cache_a = AiChunkCache::first_where(AiChunkCache::user_id.eq(user_a.id))
        .await?
        .expect("chunk cache stored for user A");
    assert_eq!(chunk_cache_a.hit_count, 1);
    assert_eq!(chunk_cache_a.prompt_tokens, 320);
    assert_eq!(chunk_cache_a.output_tokens, 95);

    // Deck 1 for User B (same text) -> isolated per user, so cache miss (call #2)
    let deck_b1 = Deck::factory().for_(Deck::user, &user_b).pending().create().await?;
    create!(Source {
        deck: &deck_b1,
        kind: SourceKind::Paste,
        raw_text: Some("DNS translates human-readable domain names into IP addresses.".to_owned()),
    })
    .await?;

    app.workflow(GenerateStudyDeck::new(deck_b1.id, user_b.id))
        .await
        .assert_completed();
    http.assert_sent_count(2);

    // Photo batch caching for User A -> Deck 1 misses (call #3), Deck 2 hits (still 3 calls!)
    let photo_bytes = sample_jpeg_bytes();
    disk.put("photos/a.jpg", &photo_bytes).await?;
    disk.put("photos/b.jpg", &photo_bytes).await?;

    let photo_deck_1 = Deck::factory().for_(Deck::user, &user_a).pending().create().await?;
    create!(Source {
        deck: &photo_deck_1,
        kind: SourceKind::Image,
        original_filename: Some("a.jpg".to_owned()),
        storage_path: Some("photos/a.jpg".to_owned()),
    })
    .await?;
    app.workflow(GenerateStudyDeck::new(photo_deck_1.id, user_a.id))
        .await
        .assert_completed();
    http.assert_sent_count(3);

    let photo_deck_2 = Deck::factory().for_(Deck::user, &user_a).pending().create().await?;
    create!(Source {
        deck: &photo_deck_2,
        kind: SourceKind::Image,
        original_filename: Some("b.jpg".to_owned()),
        storage_path: Some("photos/b.jpg".to_owned()),
    })
    .await?;
    app.workflow(GenerateStudyDeck::new(photo_deck_2.id, user_a.id))
        .await
        .assert_completed();
    http.assert_sent_count(3);

    Ok(())
}

#[laravel::test]
async fn provider_aware_chunk_sizing_uses_fewer_chunks_for_google_ai_than_ollama(
    app: Application,
) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let user = User::factory().create().await?;
    create!(AiSetting {
        scope: GLOBAL_AI_SETTING_SCOPE,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaChunkSizingKey".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    // 1. QuizBank (~6,400 chars): fits into 1 Gemini chunk (7,500 chars) vs 3 Ollama chunks (2,800 chars, 300 overlap)
    let quiz_bank_text = (1..=42)
        .map(|i| {
            format!(
                "{i}. Virtual memory question {i} about page translation and frame allocation?\n\
                 A. Option alpha {i}\nB. Option beta {i}\nC. Option gamma {i}\nD. Option delta {i}\nAnswer: A"
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    assert!(quiz_bank_text.chars().count() > 6_000);
    assert!(quiz_bank_text.chars().count() < 7_400);

    // 2. Lecture (~5,400 chars): Gemini uses 3,200-char chunks (2 chunks) vs Ollama's 2,000-char chunks (4 chunks)
    let lecture_text = (1..=60)
        .map(|i| format!("Paragraph {i}: Virtual memory paging maps virtual pages to physical frames efficiently."))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(lecture_text.chars().count() > 5_000);
    assert!(lecture_text.chars().count() < 6_000);

    let topics = [
        (
            "Translation Lookaside Buffer",
            "Hardware cache storing recent virtual-to-physical page mappings",
            "memory lookup",
        ),
        (
            "Page Fault Handler",
            "Kernel routine invoked when a referenced page is absent from RAM",
            "page miss",
        ),
        (
            "Demand Paging",
            "Strategy loading virtual pages into physical frames only upon access",
            "process launch",
        ),
        (
            "Working Set Model",
            "Tracks active pages used within a recent window to prevent thrashing",
            "concurrency spike",
        ),
        (
            "Clock Replacement",
            "Approximates least-recently-used eviction using reference bits",
            "frame eviction",
        ),
        (
            "Multi-Level Page Table",
            "Hierarchical directory avoiding contiguous allocation of unused entries",
            "sparse address space",
        ),
        (
            "Internal Fragmentation",
            "Unused memory inside an allocated fixed-size page frame",
            "small allocation",
        ),
        (
            "Dirty Bit Tracking",
            "Flags modified pages so clean frames can be discarded without disk writes",
            "page replacement",
        ),
    ];
    let flashcards: Vec<_> = topics
        .iter()
        .map(|(term, desc, _)| json!({ "front": format!("What is {term}?"), "back": desc }))
        .collect();
    let quiz_questions: Vec<_> = topics
        .iter()
        .enumerate()
        .map(|(idx, (term, desc, trigger))| {
            json!({
                "question_type": "single_choice",
                "question": format!("During a {trigger}, which mechanism provides: {desc}?"),
                "options": [
                    (*term),
                    format!("Interrupt Controller {idx}"),
                    format!("DMA Ring Buffer {idx}"),
                    format!("Bus Arbiter {idx}")
                ],
                "correct_indices": [0],
                "rationale": format!("{term} directly handles {trigger}.")
            })
        })
        .collect();
    let valid_json = json!({
        "flashcards": flashcards,
        "quiz_questions": quiz_questions
    });

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            json!({
                "candidates": [{ "content": { "parts": [{ "text": valid_json.to_string() }] } }]
            }),
        )
        .with(
            "http://localhost:11434/api/chat",
            json!({ "message": { "content": valid_json.to_string() } }),
        )
        .prevent_stray_requests();

    let gemini_quiz_deck = create!(Deck {
        user: &user,
        title: "Gemini Quiz Bank Large Chunk",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        status: DeckStatus::Pending,
    })
    .await?;
    create!(Source {
        deck: &gemini_quiz_deck,
        kind: SourceKind::Paste,
        raw_text: Some(quiz_bank_text.clone()),
    })
    .await?;

    app.workflow(GenerateStudyDeck::new(gemini_quiz_deck.id, user.id))
        .await
        .assert_completed();

    let gemini_quiz_refreshed = Deck::find_or_fail(gemini_quiz_deck.id).await?;
    assert_eq!(gemini_quiz_refreshed.total_chunks, 1);

    let ollama_quiz_deck = create!(Deck {
        user: &user,
        title: "Ollama Quiz Bank Smaller Chunks",
        ai_provider: AiProvider::Ollama,
        model_name: "llama3.2",
        status: DeckStatus::Pending,
    })
    .await?;
    create!(Source {
        deck: &ollama_quiz_deck,
        kind: SourceKind::Paste,
        raw_text: Some(quiz_bank_text),
    })
    .await?;

    app.workflow(GenerateStudyDeck::new(ollama_quiz_deck.id, user.id))
        .await
        .assert_completed();

    let ollama_quiz_refreshed = Deck::find_or_fail(ollama_quiz_deck.id).await?;
    assert_eq!(ollama_quiz_refreshed.total_chunks, 3);

    let gemini_lecture_deck = create!(Deck {
        user: &user,
        title: "Gemini Lecture Focused Chunks",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        status: DeckStatus::Pending,
    })
    .await?;
    create!(Source {
        deck: &gemini_lecture_deck,
        kind: SourceKind::Paste,
        raw_text: Some(lecture_text.clone()),
    })
    .await?;

    app.workflow(GenerateStudyDeck::new(gemini_lecture_deck.id, user.id))
        .await
        .assert_completed();

    let gemini_lecture_refreshed = Deck::find_or_fail(gemini_lecture_deck.id).await?;
    assert!(gemini_lecture_refreshed.total_chunks >= 2);

    let ollama_lecture_deck = create!(Deck {
        user: &user,
        title: "Ollama Lecture Smaller Chunks",
        ai_provider: AiProvider::Ollama,
        model_name: "llama3.2",
        status: DeckStatus::Pending,
    })
    .await?;
    create!(Source {
        deck: &ollama_lecture_deck,
        kind: SourceKind::Paste,
        raw_text: Some(lecture_text),
    })
    .await?;

    app.workflow(GenerateStudyDeck::new(ollama_lecture_deck.id, user.id))
        .await
        .assert_completed();

    let ollama_lecture_refreshed = Deck::find_or_fail(ollama_lecture_deck.id).await?;
    assert!(gemini_lecture_refreshed.total_chunks < ollama_lecture_refreshed.total_chunks);
    http.assert_sent_count(
        (gemini_quiz_refreshed.total_chunks
            + ollama_quiz_refreshed.total_chunks
            + gemini_lecture_refreshed.total_chunks
            + ollama_lecture_refreshed.total_chunks) as usize,
    );

    Ok(())
}

#[laravel::test]
async fn admin_ai_settings_exposes_global_token_cache_stats_and_clears_all_caches(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;

    let owner_deck = Deck::factory().for_(Deck::user, &owner).create().await?;
    let other_deck = Deck::factory().for_(Deck::user, &other).create().await?;
    let owner_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &owner_deck)
        .create()
        .await?;
    let other_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &other_deck)
        .create()
        .await?;

    create!(QuizExplanationCache {
        user: &owner,
        quiz_question: &owner_q,
        answer_signature: "single:0",
        explanation: "- **Why it's correct:** Cached owner answer.",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        prompt_tokens: 100,
        output_tokens: 30,
        hit_count: 2,
    })
    .await?;

    create!(AiChunkCache {
        user: &owner,
        content_hash: "ownerhash123",
        ai_provider: AiProvider::Ollama,
        model_name: "llama3.2",
        generation_mode: GenerationMode::Both,
        payload: (laravel::db::Json(app::services::ai::GeneratedChunkMaterial {
            flashcards: vec![],
            quiz_questions: vec![],
        })),
        prompt_tokens: 400,
        output_tokens: 150,
        hit_count: 1,
    })
    .await?;

    create!(QuizExplanationCache {
        user: &other,
        quiz_question: &other_q,
        answer_signature: "single:0",
        explanation: "- **Why it's correct:** Cached other answer.",
        ai_provider: AiProvider::Ollama,
        model_name: "llama3.2",
        prompt_tokens: 90,
        output_tokens: 20,
        hit_count: 1,
    })
    .await?;

    // Unauthenticated DELETE is rejected; regular user DELETE is forbidden
    app.delete("/admin/ai-settings/cache")
        .header("accept", "application/json")
        .await
        .assert_unauthorized();

    app.delete("/admin/ai-settings/cache")
        .acting_as(&owner)
        .await
        .assert_forbidden();

    let page = app.get("/admin/ai-settings").acting_as(&admin).await.assert_inertia();
    page.component("Admin/AiSettings")
        .equals("token_cache_stats.explanation_entries", 2)
        .equals("token_cache_stats.explanation_hits", 3)
        .equals("token_cache_stats.chunk_entries", 1)
        .equals("token_cache_stats.chunk_hits", 1)
        // (100+30)*2 + (90+20)*1 + (400+150)*1 = 920
        .equals("token_cache_stats.estimated_tokens_saved", 920);

    app.delete("/admin/ai-settings/cache")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/ai-settings");

    assert_eq!(QuizExplanationCache::query().count().await?, 0);
    assert_eq!(AiChunkCache::query().count().await?, 0);

    Ok(())
}
