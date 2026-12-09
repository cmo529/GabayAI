use std::collections::BTreeSet;

use app::models::{AiProvider, Deck, DeckStatus, QuizQuestion, QuizSessionLog, User, UserSetting};
use app::services::ai::{QuizSummaryStreamFormatter, quiz_summary_max_output_tokens};
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn quiz_page_shuffles_questions_and_returns_recent_session_logs(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).create().await?;

    let mut created_ids = Vec::new();
    for _ in 0..10 {
        let question = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;
        created_ids.push(question.id);
    }

    let first_time = laravel::now().timestamp();
    let older_log = create!(QuizSessionLog {
        user: &user,
        deck: &deck,
        total_questions: 10,
        correct_count: 6,
        wrong_count: 4,
        score_percent: 60,
        completed_at: first_time,
    })
    .await?;

    app.travel(5.minutes());

    let newer_log = create!(QuizSessionLog {
        user: &user,
        deck: &deck,
        total_questions: 10,
        correct_count: 9,
        wrong_count: 1,
        score_percent: 90,
        completed_at: laravel::now().timestamp(),
    })
    .await?;

    let expected_id_set: BTreeSet<u64> = created_ids.iter().copied().collect();
    let mut saw_shuffled_order = false;

    for _ in 0..5 {
        let response = app.get(format!("/decks/{}/quiz", deck.id)).acting_as(&user).await;

        let page = response.assert_inertia();

        page.component("Quiz/Show")
            .has("questions")
            .has_count("session_logs", 2)
            .equals("session_logs.0.id", newer_log.id)
            .equals("session_logs.1.id", older_log.id);

        let mut returned_ids = Vec::new();
        page.satisfies("questions", |questions: Vec<serde_json::Value>| {
            returned_ids = questions
                .iter()
                .map(|item| item["id"].as_u64().expect("question id"))
                .collect();
            true
        });

        assert_eq!(returned_ids.len(), created_ids.len());
        assert_eq!(returned_ids.iter().copied().collect::<BTreeSet<_>>(), expected_id_set);

        if returned_ids != created_ids {
            saw_shuffled_order = true;
            break;
        }
    }

    assert!(saw_shuffled_order, "expected quiz questions to be shuffled");

    Ok(())
}

#[laravel::test]
async fn users_can_log_completed_quiz_sessions_and_view_deck_history(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).create().await?;

    app.post(format!("/decks/{}/quiz", deck.id))
        .acting_as(&user)
        .json(json!({
            "total_questions": 8,
            "correct_count": 6,
            "wrong_count": 2
        }))
        .await
        .assert_created()
        .assert_json(json!({
            "user_id": user.id,
            "deck_id": deck.id,
            "total_questions": 8,
            "correct_count": 6,
            "wrong_count": 2,
            "score_percent": 75
        }));

    app.assert_database_has(
        "quiz_session_logs",
        json!({
            "user_id": user.id,
            "deck_id": deck.id,
            "total_questions": 8,
            "correct_count": 6,
            "wrong_count": 2,
            "score_percent": 75
        }),
    )
    .await;

    let deck_page = app
        .get(format!("/decks/{}", deck.id))
        .acting_as(&user)
        .await
        .assert_inertia();

    deck_page
        .component("Decks/Show")
        .deferred("default", &["flashcards", "quiz_questions", "quiz_session_logs"]);

    deck_page
        .load_deferred_props()
        .await
        .has_count("quiz_session_logs", 1)
        .equals("quiz_session_logs.0.score_percent", 75);

    Ok(())
}

#[laravel::test]
async fn quiz_session_logging_validates_counts_and_enforces_authorization(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &owner).create().await?;

    app.post(format!("/decks/{}/quiz", deck.id))
        .acting_as(&owner)
        .json(json!({
            "total_questions": 5,
            "correct_count": 4,
            "wrong_count": 3
        }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["correct_count"]);

    app.post(format!("/decks/{}/quiz", deck.id))
        .acting_as(&owner)
        .json(json!({
            "total_questions": 0,
            "correct_count": 0,
            "wrong_count": 0
        }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["total_questions"]);

    app.get(format!("/decks/{}/quiz", deck.id))
        .acting_as(&other)
        .await
        .assert_not_found();

    app.post(format!("/decks/{}/quiz", deck.id))
        .acting_as(&other)
        .json(json!({
            "total_questions": 4,
            "correct_count": 3,
            "wrong_count": 1
        }))
        .await
        .assert_not_found();

    app.post(format!("/decks/{}/quiz", deck.id))
        .json(json!({
            "total_questions": 4,
            "correct_count": 3,
            "wrong_count": 1
        }))
        .await
        .assert_unauthorized();

    let logged = QuizSessionLog::query().count().await?;
    assert_eq!(logged, 0);

    Ok(())
}

#[laravel::test]
async fn quiz_page_returns_multi_type_question_fields(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).create().await?;

    QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;
    QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck)
        .multiple_select()
        .create()
        .await?;
    QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck)
        .true_false()
        .create()
        .await?;
    QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck)
        .matching()
        .create()
        .await?;

    let page = app
        .get(format!("/decks/{}/quiz", deck.id))
        .acting_as(&user)
        .await
        .assert_inertia();

    page.component("Quiz/Show").has_count("questions", 4);

    page.satisfies("questions", |questions: Vec<serde_json::Value>| {
        let types: Vec<&str> = questions
            .iter()
            .map(|q| q["question_type"].as_str().expect("question_type"))
            .collect();

        let has_all = ["single_choice", "multiple_select", "true_false", "matching"]
            .iter()
            .all(|t| types.contains(t));

        let multi = questions
            .iter()
            .find(|q| q["question_type"] == "multiple_select")
            .expect("multiple_select present");
        let matching = questions
            .iter()
            .find(|q| q["question_type"] == "matching")
            .expect("matching present");

        has_all
            && multi["correct_indices"] == json!([0, 2])
            && matching["matching_pairs"].as_array().is_some_and(|p| p.len() == 3)
    });

    Ok(())
}

#[laravel::test]
async fn quiz_explanation_rejects_duplicate_matches_and_oversized_indices(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).create().await?;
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

    app.post(format!("/quiz-questions/{}/explanations", match_q.id))
        .acting_as(&user)
        .json(json!({ "selected_matches": [0, 0, 0] }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["selected_matches"]);

    app.post(format!("/quiz-questions/{}/explanations", multi_q.id))
        .acting_as(&user)
        .json(json!({ "selected_indices": [0, 1, 2, 3, 4, 5, 6] }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["selected_indices"]);

    Ok(())
}

#[test]
fn quiz_summary_stream_formatter_formats_sections_handles_splits_and_passthrough() {
    let mut formatter = QuizSummaryStreamFormatter::new(true);
    let parts = [
        "  {",
        "\"strengths\":[\"  Strong grasp of \\\"TCP\\\"\\n",
        "handshakes \\uD83D",
        "\\uDE00  \",\"\",\"UDP basics\"],",
        "\"weaknesses\":[],",
        "\"ignored\":{\"nested\":[1,2]},",
        "\"weaknesses\":[\"Confused DNS and ARP\"],",
        "\"focus_areas\":[\"Review port numbers\\u2014especially 53 & 80\"]}",
    ];

    let mut out = String::new();
    for part in parts {
        out.push_str(&formatter.push(part));
    }
    out.push_str(&formatter.finish());

    assert_eq!(
        out,
        concat!(
            "### What You Did Well\n",
            "- Strong grasp of \"TCP\" handshakes 😀\n",
            "- UDP basics\n\n",
            "### Areas to Improve\n",
            "- Confused DNS and ARP\n\n",
            "### What to Focus On Next\n",
            "- Review port numbers—especially 53 & 80"
        )
    );

    let mut perfect = QuizSummaryStreamFormatter::new(false);
    let perfect_out = format!(
        "{}{}",
        perfect.push(r#"{"strengths":"Solid mastery of OS paging.","weaknesses":[],"focus_areas":["Try spaced recall in 3 days"]}"#),
        perfect.finish()
    );
    assert_eq!(
        perfect_out,
        "### What You Did Well\n- Solid mastery of OS paging.\n\n### Next Steps to Keep It Fresh\n- Try spaced recall in 3 days"
    );

    let mut passthrough = QuizSummaryStreamFormatter::new(true);
    let plain = format!(
        "{}{}{}",
        passthrough.push("Great "),
        passthrough.push("work!"),
        passthrough.finish()
    );
    assert_eq!(plain, "Great work!");
}

#[laravel::test]
async fn quiz_summary_streams_google_ai_analysis_with_strict_schema(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    create!(UserSetting {
        user: &user,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaSummaryKey".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    let deck = create!(Deck {
        user: &user,
        title: "Networking Fundamentals",
        ai_provider: AiProvider::GoogleAiStudio,
        model_name: "gemini-2.5-flash",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let single_q = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;
    let multi_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck)
        .multiple_select()
        .create()
        .await?;
    let tf_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck)
        .true_false()
        .create()
        .await?;
    let match_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck)
        .matching()
        .create()
        .await?;

    let sse_body = concat!(
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"{\\\"strengths\\\":[\\\"Good recall on single-choice and true/false facts.\\\"],\"}]}}]}\n\n",
        "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"\\\"weaknesses\\\":[\\\"Missed multi-select traits and protocol matching.\\\"],\\\"focus_areas\\\":[\\\"Review protocol roles and multi-trait definitions.\\\"]}\"}]}}]}\n\n",
    );

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:streamGenerateContent*",
            client::response()
                .header("content-type", "text/event-stream")
                .body(sse_body),
        )
        .prevent_stray_requests();

    app.post(format!("/decks/{}/quiz/summaries", deck.id))
        .acting_as(&user)
        .json(json!({
            "results": [
                { "question_id": single_q.id, "selected_index": 0 },
                { "question_id": multi_q.id, "selected_indices": [0] },
                { "question_id": tf_q.id, "selected_index": 0 },
                { "question_id": match_q.id, "selected_matches": [1, 0, 2] }
            ]
        }))
        .await
        .assert_ok()
        .assert_see("### What You Did Well")
        .assert_see("- Good recall on single-choice and true/false facts.")
        .assert_see("### Areas to Improve")
        .assert_see("- Missed multi-select traits and protocol matching.")
        .assert_see("### What to Focus On Next")
        .assert_see("- Review protocol roles and multi-trait definitions.");

    http.assert_sent_count(1);
    http.assert_sent(|req| {
        let cfg = &req.data()["generationConfig"];
        cfg["responseMimeType"] == "application/json"
            && cfg["maxOutputTokens"] == quiz_summary_max_output_tokens(true, true)
            && cfg["thinkingConfig"]["thinkingBudget"] == 0
            && cfg["responseJsonSchema"]["required"] == json!(["strengths", "weaknesses", "focus_areas"])
    });

    Ok(())
}

#[laravel::test]
async fn quiz_summary_streams_ollama_perfect_score_summary(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = create!(Deck {
        user: &user,
        title: "Ollama Mastery Deck",
        ai_provider: AiProvider::Ollama,
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;

    let single_q = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;
    let match_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &deck)
        .matching()
        .create()
        .await?;

    let ndjson_body = concat!(
        "{\"message\":{\"content\":\"{\\\"strengths\\\":[\\\"Accurate protocol matching\\\"],\"},\"done\":false}\n",
        "{\"message\":{\"content\":\"\\\"focus_areas\\\":[\\\"Revisit flashcards in 3 days\\\"]}\"},\"done\":true}\n",
    );

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::response()
                .header("content-type", "application/x-ndjson")
                .body(ndjson_body),
        )
        .prevent_stray_requests();

    app.post(format!("/decks/{}/quiz/summaries", deck.id))
        .acting_as(&user)
        .json(json!({
            "results": [
                { "question_id": single_q.id, "selected_index": 0 },
                { "question_id": match_q.id, "selected_matches": [0, 1, 2] }
            ]
        }))
        .await
        .assert_ok()
        .assert_see("### What You Did Well")
        .assert_see("- Accurate protocol matching")
        .assert_see("### Next Steps to Keep It Fresh")
        .assert_see("- Revisit flashcards in 3 days");

    http.assert_sent_count(1);
    http.assert_sent(|req| {
        req.data()["format"]["required"] == json!(["strengths", "focus_areas"])
            && req.data()["options"]["num_predict"] == quiz_summary_max_output_tokens(true, false)
    });

    Ok(())
}

#[laravel::test]
async fn quiz_summary_validates_payload_and_enforces_deck_ownership(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;

    let owner_deck = Deck::factory().for_(Deck::user, &owner).create().await?;
    let other_deck = Deck::factory().for_(Deck::user, &other).create().await?;

    let owner_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &owner_deck)
        .create()
        .await?;
    let owner_match_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &owner_deck)
        .matching()
        .create()
        .await?;
    let other_q = QuizQuestion::factory()
        .for_(QuizQuestion::deck, &other_deck)
        .create()
        .await?;

    app.post(format!("/decks/{}/quiz/summaries", owner_deck.id))
        .json(json!({ "results": [{ "question_id": owner_q.id, "selected_index": 0 }] }))
        .await
        .assert_unauthorized();

    app.post(format!("/decks/{}/quiz/summaries", owner_deck.id))
        .acting_as(&other)
        .json(json!({ "results": [{ "question_id": owner_q.id, "selected_index": 0 }] }))
        .await
        .assert_not_found();

    app.post(format!("/decks/{}/quiz/summaries", owner_deck.id))
        .acting_as(&owner)
        .json(json!({ "results": [] }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["results"]);

    app.post(format!("/decks/{}/quiz/summaries", owner_deck.id))
        .acting_as(&owner)
        .json(json!({
            "results": [
                { "question_id": owner_q.id, "selected_index": 0 },
                { "question_id": owner_q.id, "selected_index": 1 }
            ]
        }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["results"]);

    app.post(format!("/decks/{}/quiz/summaries", owner_deck.id))
        .acting_as(&owner)
        .json(json!({
            "results": [{ "question_id": other_q.id, "selected_index": 0 }]
        }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["results"]);

    app.post(format!("/decks/{}/quiz/summaries", owner_deck.id))
        .acting_as(&owner)
        .json(json!({
            "results": [{ "question_id": owner_match_q.id, "selected_matches": [0, 0, 0] }]
        }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["selected_matches"]);

    Ok(())
}

#[laravel::test]
async fn quiz_tutor_follows_user_settings_instead_of_deck_provider(app: Application) -> laravel::Result<()> {
    {
        let ollama_user = User::factory().create().await?;
        create!(UserSetting {
            user: &ollama_user,
            ai_provider: AiProvider::Ollama,
            default_model: "qwen2.5:7b",
        })
        .await?;

        let deck = create!(Deck {
            user: &ollama_user,
            title: "Google Deck With Ollama Settings",
            ai_provider: AiProvider::GoogleAiStudio,
            model_name: "gemini-2.5-flash",
            status: DeckStatus::Ready,
            total_chunks: 1,
            completed_chunks: 1,
        })
        .await?;
        let question = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;

        app.get(format!("/decks/{}/quiz", deck.id))
            .acting_as(&ollama_user)
            .await
            .assert_inertia()
            .component("Quiz/Show")
            .equals("tutor_provider", "ollama")
            .equals("tutor_model", "qwen2.5:7b");

        let explain_ndjson =
            "{\"message\":{\"content\":\"{\\\"why_correct\\\":\\\"Ollama explained this.\\\"}\"},\"done\":true}\n";
        let summary_ndjson =
            "{\"message\":{\"content\":\"{\\\"strengths\\\":[\\\"Good recall\\\"],\\\"focus_areas\\\":[\\\"Keep practicing\\\"]}\"},\"done\":true}\n";

        let http = client::fake()
            .with(
                "http://localhost:11434/api/chat",
                client::sequence()
                    .push(
                        client::response()
                            .header("content-type", "application/x-ndjson")
                            .body(explain_ndjson),
                    )
                    .push(
                        client::response()
                            .header("content-type", "application/x-ndjson")
                            .body(summary_ndjson),
                    ),
            )
            .prevent_stray_requests();

        app.post(format!("/quiz-questions/{}/explanations", question.id))
            .acting_as(&ollama_user)
            .json(json!({ "selected_index": 0 }))
            .await
            .assert_ok()
            .assert_see("Ollama explained this.");

        app.post(format!("/decks/{}/quiz/summaries", deck.id))
            .acting_as(&ollama_user)
            .json(json!({
                "results": [{ "question_id": question.id, "selected_index": 0 }]
            }))
            .await
            .assert_ok()
            .assert_see("Good recall");

        http.assert_sent_count(2);
        http.assert_sent(|req| {
            req.url() == "http://localhost:11434/api/chat" && req.data()["model"] == "qwen2.5:7b"
        });
    }

    {
        let google_user = User::factory().create().await?;
        create!(UserSetting {
            user: &google_user,
            ai_provider: AiProvider::GoogleAiStudio,
            google_ai_api_key: Some("AIzaTutorKey".to_owned()),
            google_ai_default_model: "gemini-2.5-flash-lite",
        })
        .await?;

        let deck = create!(Deck {
            user: &google_user,
            title: "Ollama Deck With Google Settings",
            ai_provider: AiProvider::Ollama,
            model_name: "llama3.2",
            status: DeckStatus::Ready,
            total_chunks: 1,
            completed_chunks: 1,
        })
        .await?;
        let question = QuizQuestion::factory().for_(QuizQuestion::deck, &deck).create().await?;

        app.get(format!("/decks/{}/quiz", deck.id))
            .acting_as(&google_user)
            .await
            .assert_inertia()
            .component("Quiz/Show")
            .equals("tutor_provider", "google_ai_studio")
            .equals("tutor_model", "gemini-2.5-flash-lite");

        let explain_sse = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"{\\\"why_correct\\\":\\\"Google AI explained this.\\\"}\"}]}}]}\n\n";
        let summary_sse = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"{\\\"strengths\\\":[\\\"Strong grasp\\\"],\\\"focus_areas\\\":[\\\"Review tomorrow\\\"]}\"}]}}]}\n\n";

        let http = client::fake()
            .with(
                "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash-lite:streamGenerateContent*",
                client::sequence()
                    .push(
                        client::response()
                            .header("content-type", "text/event-stream")
                            .body(explain_sse),
                    )
                    .push(
                        client::response()
                            .header("content-type", "text/event-stream")
                            .body(summary_sse),
                    ),
            )
            .prevent_stray_requests();

        app.post(format!("/quiz-questions/{}/explanations", question.id))
            .acting_as(&google_user)
            .json(json!({ "selected_index": 0 }))
            .await
            .assert_ok()
            .assert_see("Google AI explained this.");

        app.post(format!("/decks/{}/quiz/summaries", deck.id))
            .acting_as(&google_user)
            .json(json!({
                "results": [{ "question_id": question.id, "selected_index": 0 }]
            }))
            .await
            .assert_ok()
            .assert_see("Strong grasp");

        http.assert_sent_count(2);
        http.assert_sent(|req| {
            req.url()
                .contains("/models/gemini-2.5-flash-lite:streamGenerateContent")
                && req.has_header("x-goog-api-key", "AIzaTutorKey")
        });
    }

    Ok(())
}
