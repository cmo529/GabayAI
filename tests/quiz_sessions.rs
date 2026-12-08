use std::collections::BTreeSet;

use app::models::{Deck, QuizQuestion, QuizSessionLog, User};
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
