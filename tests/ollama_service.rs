use app::models::{GenerationMode, QuizQuestionType};
use app::services::ollama::{OllamaError, OllamaService};
use laravel::http::{Method, client};
use laravel::stream::{self, TryStreamExt};
use laravel::testing::prelude::*;

#[laravel::test]
async fn lists_locally_installed_ollama_models(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "http://localhost:11434/api/tags",
            json!({
                "models": [
                    { "name": "llama3.2:latest", "size": 2_019_393_189u64, "modified_at": "2026-12-01T00:00:00Z" },
                    { "name": "qwen2.5:7b", "size": 4_683_087_332u64, "modified_at": "2026-12-02T00:00:00Z" }
                ]
            }),
        )
        .prevent_stray_requests();

    let ollama = OllamaService::new();
    let models = ollama.list_models("http://localhost:11434/").await?;

    assert_eq!(models.len(), 2);
    assert_eq!(models[0].name, "llama3.2:latest");
    http.assert_sent(|req| req.method() == Method::GET && req.url() == "http://localhost:11434/api/tags");

    Ok(())
}

#[laravel::test]
async fn generates_structured_material_and_retries_malformed_json(_app: Application) -> laravel::Result<()> {
    let valid_payload = json!({
        "flashcards": [
            {
                "front": "What is virtual memory?",
                "back": "An OS abstraction giving each process an isolated, contiguous address space.",
                "hint": "Think paging and page tables.",
                "explanation": "Maps virtual pages to physical frames on demand."
            }
        ],
        "quiz_questions": [
            {
                "question": "Which hardware component accelerates virtual-to-physical address translation?",
                "options": ["TLB", "ALU", "DMA Controller", "Branch Predictor"],
                "correct_index": 0,
                "rationale": "The Translation Lookaside Buffer caches recent page-table translations."
            }
        ]
    });

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::sequence()
                .push(json!({ "message": { "content": "{ not valid json" } }))
                .push(json!({ "message": { "content": valid_payload.to_string() } })),
        )
        .prevent_stray_requests();

    let ollama = OllamaService::new();
    let material = ollama
        .generate_study_material(
            "http://localhost:11434",
            "llama3.2",
            "Virtual memory notes...",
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
            && req.data()["model"] == "llama3.2"
            && req.data()["stream"] == false
            && req.data()["format"]["type"] == "object"
    });

    Ok(())
}

#[laravel::test]
async fn reports_clean_error_when_ollama_is_offline(_app: Application) {
    let _http = client::fake()
        .with("http://localhost:11434/*", client::failed_connection())
        .prevent_stray_requests();

    let ollama = OllamaService::new();
    let err = ollama
        .list_models("http://localhost:11434")
        .await
        .expect_err("expected unreachable error");

    assert!(matches!(err, OllamaError::Unreachable { .. }));
}

#[laravel::test]
async fn reports_missing_model_on_404(_app: Application) {
    let _http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::response()
                .status(404)
                .json(json!({ "error": "model 'missing:latest' not found" })),
        )
        .prevent_stray_requests();

    let ollama = OllamaService::new();
    let err = ollama
        .generate_study_material(
            "http://localhost:11434",
            "missing:latest",
            "Notes",
            0,
            1,
            GenerationMode::Both,
        )
        .await
        .expect_err("expected ModelNotFound");

    assert!(matches!(err, OllamaError::ModelNotFound { .. }));
}

#[laravel::test]
async fn ollama_schema_allows_uncapped_items_in_single_chunk(_app: Application) -> laravel::Result<()> {
    let schema = OllamaService::study_material_schema(GenerationMode::Both);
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

    let flashcards: Vec<_> = (1..=8)
        .map(|i| {
            json!({
                "front": format!("Term {i}"),
                "back": format!("Explanation {i}"),
                "hint": null,
                "explanation": null
            })
        })
        .collect();
    let quiz_questions: Vec<_> = (1..=7)
        .map(|i| {
            json!({
                "question": format!("MCQ {i}?"),
                "options": ["A", "B", "C", "D"],
                "correct_index": 1,
                "rationale": format!("Because {i}")
            })
        })
        .collect();

    let payload = json!({
        "flashcards": flashcards,
        "quiz_questions": quiz_questions
    });

    let _http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            json!({ "message": { "content": payload.to_string() } }),
        )
        .prevent_stray_requests();

    let ollama = OllamaService::new();
    let material = ollama
        .generate_study_material(
            "http://localhost:11434",
            "llama3.2",
            "Dense quiz chunk...",
            0,
            1,
            GenerationMode::Both,
        )
        .await?;

    assert_eq!(material.flashcards.len(), 8);
    assert_eq!(material.quiz_questions.len(), 7);

    Ok(())
}

#[laravel::test]
async fn ollama_supports_flashcards_only_and_quiz_only_modes(_app: Application) -> laravel::Result<()> {
    let cards_schema = OllamaService::study_material_schema(GenerationMode::FlashcardsOnly);
    assert_eq!(cards_schema["required"], json!(["flashcards"]));
    assert!(cards_schema["properties"].get("flashcards").is_some());
    assert!(cards_schema["properties"].get("quiz_questions").is_none());

    let quiz_schema = OllamaService::study_material_schema(GenerationMode::QuizOnly);
    assert_eq!(quiz_schema["required"], json!(["quiz_questions"]));
    assert!(quiz_schema["properties"].get("quiz_questions").is_some());
    assert!(quiz_schema["properties"].get("flashcards").is_none());

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::sequence()
                .push(json!({
                    "message": {
                        "content": json!({
                            "flashcards": [
                                { "front": "What is TCP?", "back": "Connection-oriented transport protocol.", "hint": null, "explanation": null }
                            ]
                        }).to_string()
                    }
                }))
                .push(json!({
                    "message": {
                        "content": json!({
                            "quiz_questions": [
                                {
                                    "question": "Which protocol provides reliable ordered delivery?",
                                    "options": ["TCP", "UDP", "ICMP", "ARP"],
                                    "correct_index": 0,
                                    "rationale": "TCP uses acknowledgments and sequence numbers."
                                }
                            ]
                        }).to_string()
                    }
                }))
                // Empty quiz_questions in QuizOnly mode should fail after 2 attempts
                .push(json!({
                    "message": { "content": json!({ "quiz_questions": [] }).to_string() }
                }))
                .push(json!({
                    "message": { "content": json!({ "quiz_questions": [] }).to_string() }
                })),
        )
        .prevent_stray_requests();

    let ollama = OllamaService::new();

    let cards_only = ollama
        .generate_study_material(
            "http://localhost:11434",
            "llama3.2",
            "TCP notes",
            0,
            1,
            GenerationMode::FlashcardsOnly,
        )
        .await?;
    assert_eq!(cards_only.flashcards.len(), 1);
    assert!(cards_only.quiz_questions.is_empty());

    let quiz_only = ollama
        .generate_study_material(
            "http://localhost:11434",
            "llama3.2",
            "TCP notes",
            0,
            1,
            GenerationMode::QuizOnly,
        )
        .await?;
    assert!(quiz_only.flashcards.is_empty());
    assert_eq!(quiz_only.quiz_questions.len(), 1);

    let empty_err = ollama
        .generate_study_material(
            "http://localhost:11434",
            "llama3.2",
            "TCP notes",
            0,
            1,
            GenerationMode::QuizOnly,
        )
        .await
        .expect_err("expected InvalidContent for empty quiz_questions in QuizOnly mode");
    assert!(matches!(empty_err, OllamaError::InvalidContent { .. }));

    http.assert_sent_count(4);

    Ok(())
}

#[laravel::test]
async fn ollama_validates_and_normalizes_multiple_select_true_false_and_matching_questions(
    _app: Application,
) -> laravel::Result<()> {
    let payload = json!({
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "Which protocol provides reliable delivery?",
                "options": ["TCP", "UDP", "ICMP", "ARP"],
                "correct_indices": [0],
                "matching_pairs": [],
                "rationale": "TCP uses sequence numbers and acknowledgments."
            },
            {
                "question_type": "multiple_select",
                "question": "Which two protocols operate at the transport layer?",
                "options": ["TCP", "IP", "UDP", "DNS"],
                "correct_indices": [2, 0],
                "matching_pairs": [],
                "rationale": "TCP and UDP are transport-layer protocols."
            },
            {
                "question_type": "true_false",
                "question": "UDP establishes a three-way handshake before sending data.",
                "options": ["False", "True"],
                "correct_indices": [0],
                "matching_pairs": [],
                "rationale": "UDP is connectionless and sends datagrams without a handshake."
            },
            {
                "question_type": "matching",
                "question": "Match each protocol to its purpose.",
                "options": [],
                "correct_indices": [],
                "matching_pairs": [
                    { "left": "DNS", "right": "Resolves domain names" },
                    { "left": "ARP", "right": "Resolves IP to MAC addresses" },
                    { "left": "DHCP", "right": "Assigns IP configuration" }
                ],
                "rationale": "Each protocol handles a distinct addressing or configuration task."
            },
            {
                "question_type": "multiple_select",
                "question": "Invalid multi-select with only 1 answer",
                "options": ["A", "B", "C", "D"],
                "correct_indices": [1],
                "matching_pairs": [],
                "rationale": "Should be dropped."
            },
            {
                "question_type": "matching",
                "question": "Invalid matching with duplicate left item",
                "options": [],
                "correct_indices": [],
                "matching_pairs": [
                    { "left": "TCP", "right": "Stream" },
                    { "left": "tcp", "right": "Datagram" }
                ],
                "rationale": "Should be dropped."
            }
        ]
    });

    let _http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            json!({ "message": { "content": payload.to_string() } }),
        )
        .prevent_stray_requests();

    let ollama = OllamaService::new();
    let material = ollama
        .generate_study_material(
            "http://localhost:11434",
            "llama3.2",
            "Networking protocols...",
            0,
            1,
            GenerationMode::QuizOnly,
        )
        .await?;

    assert_eq!(material.quiz_questions.len(), 4);

    assert_eq!(material.quiz_questions[0].question_type, QuizQuestionType::SingleChoice);
    assert_eq!(material.quiz_questions[0].correct_indices, vec![0]);

    assert_eq!(
        material.quiz_questions[1].question_type,
        QuizQuestionType::MultipleSelect
    );
    assert_eq!(material.quiz_questions[1].correct_indices, vec![0, 2]);
    assert_eq!(material.quiz_questions[1].correct_index, 0);

    assert_eq!(material.quiz_questions[2].question_type, QuizQuestionType::TrueFalse);
    assert_eq!(material.quiz_questions[2].options, vec!["True", "False"]);
    assert_eq!(material.quiz_questions[2].correct_index, 1);
    assert_eq!(material.quiz_questions[2].correct_indices, vec![1]);

    assert_eq!(material.quiz_questions[3].question_type, QuizQuestionType::Matching);
    assert!(material.quiz_questions[3].options.is_empty());
    assert_eq!(material.quiz_questions[3].matching_pairs.len(), 3);

    Ok(())
}

#[laravel::test]
async fn ollama_ndjson_stream_preserves_multibyte_utf8_across_chunk_boundaries(
    _app: Application,
) -> laravel::Result<()> {
    // "A → B — résumé" where "→" (E2 86 92) is split across two network chunks.
    let line = format!(
        "{}\n{}\n",
        json!({ "message": { "content": "A → B — résumé" }, "done": false }),
        json!({ "message": { "content": "!" }, "done": true }),
    );
    let raw = line.into_bytes();
    let arrow_pos = raw
        .windows(3)
        .position(|w| w == [0xE2, 0x86, 0x92])
        .expect("utf-8 arrow");
    let split_at = arrow_pos + 1;

    let chunk_a = raw[..split_at].to_vec();
    let chunk_b = raw[split_at..].to_vec();

    let input = stream::iter(vec![
        Ok::<Vec<u8>, std::io::Error>(chunk_a),
        Ok::<Vec<u8>, std::io::Error>(chunk_b),
    ]);

    let mut deltas = OllamaService::decode_ndjson_stream(input);
    let mut collected = String::new();
    while let Some(part) = deltas.try_next().await? {
        collected.push_str(&part);
    }

    assert_eq!(collected, "A → B — résumé!");
    assert!(!collected.contains('\u{FFFD}'));

    Ok(())
}

#[laravel::test]
async fn reports_overloaded_on_503(_app: Application) {
    let _http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::response()
                .status(503)
                .json(json!({ "error": "server overloaded, experiencing high demand" })),
        )
        .prevent_stray_requests();

    let ollama = OllamaService::new();
    let err = ollama
        .generate_study_material(
            "http://localhost:11434",
            "llama3.2",
            "Notes",
            0,
            1,
            GenerationMode::Both,
        )
        .await
        .expect_err("expected Overloaded");

    assert!(matches!(err, OllamaError::Overloaded { ref model, .. } if model == "llama3.2"));
}
