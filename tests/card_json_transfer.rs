use app::http::handlers::decks;
use app::models::{Deck, DeckStatus, Flashcard, MatchingPair, QuizQuestion, QuizQuestionType, User};
use laravel::db;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn users_can_export_deck_cards_as_json(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = create!(Deck {
        user: &user,
        title: "Operating Systems: Virtual Memory",
        description: Some("Lecture 6 notes".to_owned()),
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 2,
        completed_chunks: 2,
    })
    .await?;

    let now = laravel::now().timestamp();

    create!(Flashcard {
        deck: &deck,
        source_chunk_index: 1,
        front: "What is thrashing?",
        back: "Excessive paging activity that degrades system throughput.",
        hint: None::<String>,
        explanation: None::<String>,
        next_review_at: now,
    })
    .await?;

    create!(Flashcard {
        deck: &deck,
        source_chunk_index: 0,
        front: "What is a page fault?",
        back: "An exception raised when accessing an unmapped virtual page.",
        hint: Some("Raised by the MMU".to_owned()),
        explanation: Some("The OS loads the page from backing store into RAM.".to_owned()),
        next_review_at: now,
    })
    .await?;

    create!(QuizQuestion {
        deck: &deck,
        source_chunk_index: 0,
        question: "Which component raises a page fault?",
        options: db::Json(vec![
            "MMU".to_owned(),
            "ALU".to_owned(),
            "DMA".to_owned(),
            "NIC".to_owned(),
        ]),
        correct_index: 0,
        rationale: "The MMU detects unmapped virtual pages during address translation.".to_owned(),
    })
    .await?;

    app.get(format!("/decks/{}/cards/export", deck.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_download("operating-systems-virtual-memory-cards.json")
        .assert_header_contains("content-type", "application/json")
        .assert_json(json!({
            "version": 1,
            "deck": {
                "title": "Operating Systems: Virtual Memory",
                "description": "Lecture 6 notes"
            },
            "cards": [
                {
                    "front": "What is a page fault?",
                    "back": "An exception raised when accessing an unmapped virtual page.",
                    "hint": "Raised by the MMU",
                    "explanation": "The OS loads the page from backing store into RAM."
                },
                {
                    "front": "What is thrashing?",
                    "back": "Excessive paging activity that degrades system throughput.",
                    "hint": null,
                    "explanation": null
                }
            ],
            "quiz_questions": [
                {
                    "question": "Which component raises a page fault?",
                    "options": ["MMU", "ALU", "DMA", "NIC"],
                    "correct_index": 0,
                    "rationale": "The MMU detects unmapped virtual pages during address translation."
                }
            ]
        }));

    Ok(())
}

#[laravel::test]
async fn users_can_round_trip_exported_json_into_another_deck(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let source_deck = create!(Deck {
        user: &user,
        title: "Algorithms",
        description: Some("Sorting & graphs".to_owned()),
        model_name: "llama3.2",
        status: DeckStatus::Ready,
        total_chunks: 1,
        completed_chunks: 1,
    })
    .await?;
    let target_deck = Deck::factory().for_(Deck::user, &user).create().await?;

    create!(Flashcard {
        deck: &source_deck,
        source_chunk_index: 0,
        front: "What is the time complexity of merge sort?",
        back: "O(n log n) in best, average, and worst cases.",
        hint: Some("Divide and conquer".to_owned()),
        explanation: Some("Splits in half log n times and merges in O(n).".to_owned()),
        next_review_at: laravel::now().timestamp(),
    })
    .await?;

    create!(QuizQuestion {
        deck: &source_deck,
        source_chunk_index: 0,
        question: "What is the worst-case time complexity of merge sort?",
        options: db::Json(vec![
            "O(n)".to_owned(),
            "O(n log n)".to_owned(),
            "O(n^2)".to_owned(),
            "O(log n)".to_owned(),
        ]),
        correct_index: 1,
        rationale: "Merge sort always splits in half and merges linearly.".to_owned(),
    })
    .await?;

    let exported = app
        .get(format!("/decks/{}/cards/export", source_deck.id))
        .acting_as(&user)
        .await;
    exported.assert_ok();

    let exported_bytes = exported.text().into_bytes();

    app.post(format!("/decks/{}/cards/import", target_deck.id))
        .acting_as(&user)
        .attach(
            "cards_file",
            Attachment::from_data(exported_bytes, "algorithms-cards.json"),
        )
        .await
        .assert_redirect_to(route!(decks::show, &target_deck)?);

    let imported = Flashcard::query()
        .filter(Flashcard::deck_id.eq(target_deck.id))
        .get()
        .await?;

    assert_eq!(imported.len(), 1);
    assert_eq!(imported[0].front, "What is the time complexity of merge sort?");
    assert_eq!(imported[0].back, "O(n log n) in best, average, and worst cases.");
    assert_eq!(imported[0].hint.as_deref(), Some("Divide and conquer"));
    assert_eq!(
        imported[0].explanation.as_deref(),
        Some("Splits in half log n times and merges in O(n).")
    );

    let imported_questions = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(target_deck.id))
        .get()
        .await?;

    assert_eq!(imported_questions.len(), 1);
    assert_eq!(
        imported_questions[0].question,
        "What is the worst-case time complexity of merge sort?"
    );
    assert_eq!(imported_questions[0].correct_index, 1);
    assert_eq!(imported_questions[0].options.0.len(), 4);
    assert_eq!(
        imported_questions[0].rationale,
        "Merge sort always splits in half and merges linearly."
    );

    Ok(())
}

#[laravel::test]
async fn users_can_import_pasted_json_array_and_flashcards_alias(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).create().await?;

    let array_payload = json!([
        {
            "front": "What does ACID stand for?",
            "back": "Atomicity, Consistency, Isolation, Durability"
        },
        {
            "front": "What is a B-Tree index?",
            "back": "A self-balancing tree structure for sorted key lookups.",
            "hint": "   "
        }
    ])
    .to_string();

    app.post(format!("/decks/{}/cards/import", deck.id))
        .acting_as(&user)
        .form([("cards_json", array_payload.as_str())])
        .await
        .assert_redirect_to(route!(decks::show, &deck)?);

    let bom_alias_payload = format!(
        "\u{feff}{}",
        json!({
            "flashcards": [
                {
                    "front": "What is WAL?",
                    "back": "Write-Ahead Logging records changes before modifying data pages."
                }
            ]
        })
    );

    app.post(format!("/decks/{}/cards/import", deck.id))
        .acting_as(&user)
        .form([("cards_json", bom_alias_payload.as_str())])
        .await
        .assert_redirect_to(route!(decks::show, &deck)?);

    let cards = Flashcard::query()
        .filter(Flashcard::deck_id.eq(deck.id))
        .order_by(Flashcard::id.asc())
        .get()
        .await?;

    assert_eq!(cards.len(), 3);
    assert_eq!(cards[0].front, "What does ACID stand for?");
    assert_eq!(cards[1].hint, None);
    assert_eq!(cards[2].front, "What is WAL?");

    Ok(())
}

#[laravel::test]
async fn users_can_import_cards_as_a_new_deck(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let export_payload = json!({
        "version": 1,
        "deck": {
            "title": "Computer Networks",
            "description": "TCP/IP fundamentals"
        },
        "cards": [
            {
                "front": "What is TCP?",
                "back": "Transmission Control Protocol provides reliable ordered delivery.",
                "hint": "Uses a 3-way handshake"
            },
            {
                "front": "What is UDP?",
                "back": "User Datagram Protocol provides lightweight connectionless datagrams."
            }
        ]
    })
    .to_string();

    app.post("/decks/import")
        .acting_as(&user)
        .attach(
            "cards_file",
            Attachment::from_data(export_payload.into_bytes(), "networks-cards.json"),
        )
        .await
        .assert_redirect();

    let imported_deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("Computer Networks"))
        .await?
        .expect("imported deck exists");

    assert_eq!(imported_deck.description.as_deref(), Some("TCP/IP fundamentals"));
    assert_eq!(imported_deck.model_name, "json-import");
    assert_eq!(imported_deck.status, DeckStatus::Ready);

    let count = Flashcard::query()
        .filter(Flashcard::deck_id.eq(imported_deck.id))
        .count()
        .await?;
    assert_eq!(count, 2);

    let array_file = json!([
        {
            "front": "What is mitosis?",
            "back": "Cell division producing two genetically identical daughter cells."
        }
    ])
    .to_string();

    app.post("/decks/import")
        .acting_as(&user)
        .attach(
            "cards_file",
            Attachment::from_data(array_file.into_bytes(), "biology_chapter-3-cards.json"),
        )
        .await
        .assert_redirect();

    let stemmed_deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("biology chapter 3"))
        .await?
        .expect("deck created from filename stem");
    assert_eq!(stemmed_deck.status, DeckStatus::Ready);

    let pasted_array = json!([
        {
            "front": "What is ownership in Rust?",
            "back": "Each value has a single owner responsible for dropping it."
        }
    ])
    .to_string();

    app.post("/decks/import")
        .acting_as(&user)
        .form([
            ("title", "Rust Core"),
            ("description", "Memory safety"),
            ("cards_json", pasted_array.as_str()),
        ])
        .await
        .assert_redirect();

    let pasted_deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("Rust Core"))
        .await?
        .expect("pasted deck exists");
    assert_eq!(pasted_deck.description.as_deref(), Some("Memory safety"));

    Ok(())
}

#[laravel::test]
async fn importing_cards_validates_payload_and_file_constraints(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).create().await?;
    let deck_url = format!("/decks/{}", deck.id);
    let import_url = format!("/decks/{}/cards/import", deck.id);

    app.post(&import_url)
        .acting_as(&user)
        .from(&deck_url)
        .form([("cards_json", "{ not valid json")])
        .await
        .assert_invalid_messages(&[("cards_json", "Invalid JSON syntax")]);

    app.post(&import_url)
        .acting_as(&user)
        .from(&deck_url)
        .form([("cards_json", "[]")])
        .await
        .assert_invalid_messages(&[("cards_json", "at least one card or quiz question")]);

    let missing_back = json!([
        { "front": "Valid", "back": "Answer" },
        { "front": "Second", "back": "   " }
    ])
    .to_string();

    app.post(&import_url)
        .acting_as(&user)
        .from(&deck_url)
        .form([("cards_json", missing_back.as_str())])
        .await
        .assert_invalid_messages(&[("cards_json", "Card #2")]);

    let bad_version = json!({
        "version": 99,
        "cards": [{ "front": "Q", "back": "A" }]
    })
    .to_string();

    app.post(&import_url)
        .acting_as(&user)
        .from(&deck_url)
        .form([("cards_json", bad_version.as_str())])
        .await
        .assert_invalid_messages(&[("cards_json", "Unsupported export format version 99")]);

    app.post(&import_url)
        .acting_as(&user)
        .from(&deck_url)
        .attach(
            "cards_file",
            Attachment::from_data(vec![0xff, 0xfe, 0x00], "broken.json"),
        )
        .await
        .assert_invalid_messages(&[("cards_file", "valid UTF-8")]);

    app.post(&import_url)
        .acting_as(&user)
        .from(&deck_url)
        .attach("cards_file", Attachment::from_data(b"[]".to_vec(), "notes.txt"))
        .await
        .assert_invalid(&["cards_file"]);

    let bad_quiz_index = json!({
        "quiz_questions": [
            {
                "question": "What is 2 + 2?",
                "options": ["3", "4"],
                "correct_index": 5
            }
        ]
    })
    .to_string();

    app.post(&import_url)
        .acting_as(&user)
        .from(&deck_url)
        .form([("cards_json", bad_quiz_index.as_str())])
        .await
        .assert_invalid_messages(&[("cards_json", "correct_index")]);

    let too_few_options = json!([
        {
            "question": "Only one choice?",
            "options": ["Yes"],
            "correct_index": 0
        }
    ])
    .to_string();

    app.post(&import_url)
        .acting_as(&user)
        .from(&deck_url)
        .form([("cards_json", too_few_options.as_str())])
        .await
        .assert_invalid_messages(&[("cards_json", "between 2 and 6 options")]);

    let untitled_array = json!([{ "front": "Q", "back": "A" }]).to_string();
    app.post("/decks/import")
        .acting_as(&user)
        .from("/decks/create")
        .form([("cards_json", untitled_array.as_str())])
        .await
        .assert_invalid(&["title"]);

    let count = Flashcard::query()
        .filter(Flashcard::deck_id.eq(deck.id))
        .count()
        .await?;
    let quiz_count = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(deck.id))
        .count()
        .await?;
    assert_eq!(count, 0);
    assert_eq!(quiz_count, 0);

    Ok(())
}

#[laravel::test]
async fn users_can_import_quiz_questions_without_flashcards(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).create().await?;

    let quiz_array = json!([
        {
            "question": "Which protocol is connectionless?",
            "options": ["TCP", "UDP", "TLS"],
            "correct_index": 1,
            "rationale": "UDP sends datagrams without establishing a connection."
        }
    ])
    .to_string();

    app.post(format!("/decks/{}/cards/import", deck.id))
        .acting_as(&user)
        .form([("cards_json", quiz_array.as_str())])
        .await
        .assert_redirect_to(route!(decks::show, &deck)?);

    let quiz_envelope = json!({
        "deck": { "title": "Quick Quiz Deck" },
        "questions": [
            {
                "question": "What does HTTP 404 indicate?",
                "options": ["OK", "Not Found"],
                "correct_index": 1
            }
        ]
    })
    .to_string();

    app.post("/decks/import")
        .acting_as(&user)
        .form([("cards_json", quiz_envelope.as_str())])
        .await
        .assert_redirect();

    let existing_quizzes = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(deck.id))
        .get()
        .await?;
    assert_eq!(existing_quizzes.len(), 1);
    assert_eq!(existing_quizzes[0].correct_index, 1);

    let new_deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("Quick Quiz Deck"))
        .await?
        .expect("quiz-only deck created");
    let new_quizzes = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(new_deck.id))
        .get()
        .await?;
    assert_eq!(new_quizzes.len(), 1);
    assert_eq!(new_quizzes[0].question, "What does HTTP 404 indicate?");
    assert_eq!(new_quizzes[0].rationale, "");

    Ok(())
}

#[laravel::test]
async fn users_cannot_export_or_import_another_users_deck_cards(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &owner).create().await?;

    app.get(format!("/decks/{}/cards/export", deck.id))
        .acting_as(&other)
        .await
        .assert_not_found();

    let payload = json!([{ "front": "Q", "back": "A" }]).to_string();
    app.post(format!("/decks/{}/cards/import", deck.id))
        .acting_as(&other)
        .form([("cards_json", payload.as_str())])
        .await
        .assert_not_found();

    let count = Flashcard::query()
        .filter(Flashcard::deck_id.eq(deck.id))
        .count()
        .await?;
    assert_eq!(count, 0);

    Ok(())
}

#[laravel::test]
async fn guests_cannot_export_or_import_cards(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &owner).create().await?;

    app.get(format!("/decks/{}/cards/export", deck.id))
        .header("accept", "application/json")
        .await
        .assert_unauthorized();

    app.post(format!("/decks/{}/cards/import", deck.id))
        .json(json!({ "cards_json": "[]" }))
        .await
        .assert_unauthorized();

    app.post("/decks/import")
        .json(json!({ "title": "Test", "cards_json": "[]" }))
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn users_can_round_trip_multi_type_quiz_questions_and_validate_constraints(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let source_deck = Deck::factory().for_(Deck::user, &user).create().await?;
    let target_deck = Deck::factory().for_(Deck::user, &user).create().await?;

    create!(QuizQuestion {
        deck: &source_deck,
        source_chunk_index: 0,
        question_type: QuizQuestionType::SingleChoice,
        question: "Which layer handles routing?".to_owned(),
        options: db::Json(vec!["Network".to_owned(), "Physical".to_owned()]),
        correct_index: 0,
        correct_indices: db::Json(vec![0]),
        matching_pairs: db::Json(vec![]),
        rationale: "IP routing happens at the network layer.".to_owned(),
    })
    .await?;

    create!(QuizQuestion {
        deck: &source_deck,
        source_chunk_index: 0,
        question_type: QuizQuestionType::MultipleSelect,
        question: "Select two ACID properties.".to_owned(),
        options: db::Json(vec![
            "Atomicity".to_owned(),
            "Sharding".to_owned(),
            "Durability".to_owned(),
            "Caching".to_owned(),
        ]),
        correct_index: 0,
        correct_indices: db::Json(vec![0, 2]),
        matching_pairs: db::Json(vec![]),
        rationale: "Atomicity and Durability are ACID guarantees.".to_owned(),
    })
    .await?;

    create!(QuizQuestion {
        deck: &source_deck,
        source_chunk_index: 0,
        question_type: QuizQuestionType::TrueFalse,
        question: "Binary search works on unsorted arrays.".to_owned(),
        options: db::Json(vec!["True".to_owned(), "False".to_owned()]),
        correct_index: 1,
        correct_indices: db::Json(vec![1]),
        matching_pairs: db::Json(vec![]),
        rationale: "Binary search requires sorted input.".to_owned(),
    })
    .await?;

    create!(QuizQuestion {
        deck: &source_deck,
        source_chunk_index: 0,
        question_type: QuizQuestionType::Matching,
        question: "Match each term to its definition.".to_owned(),
        options: db::Json(vec![]),
        correct_index: 0,
        correct_indices: db::Json(vec![]),
        matching_pairs: db::Json(vec![
            MatchingPair {
                left: "TCP".to_owned(),
                right: "Reliable stream".to_owned(),
            },
            MatchingPair {
                left: "UDP".to_owned(),
                right: "Datagrams".to_owned(),
            },
        ]),
        rationale: "TCP is connection-oriented; UDP is connectionless.".to_owned(),
    })
    .await?;

    let exported = app
        .get(format!("/decks/{}/cards/export", source_deck.id))
        .acting_as(&user)
        .await;
    exported.assert_ok();

    let exported_bytes = exported.text().into_bytes();

    app.post(format!("/decks/{}/cards/import", target_deck.id))
        .acting_as(&user)
        .attach(
            "cards_file",
            Attachment::from_data(exported_bytes, "multi-type-quiz.json"),
        )
        .await
        .assert_redirect_to(route!(decks::show, &target_deck)?);

    let imported = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(target_deck.id))
        .order_by(QuizQuestion::id.asc())
        .get()
        .await?;

    assert_eq!(imported.len(), 4);
    assert_eq!(imported[0].question_type, QuizQuestionType::SingleChoice);
    assert_eq!(imported[1].question_type, QuizQuestionType::MultipleSelect);
    assert_eq!(imported[1].correct_indices.0, vec![0, 2]);
    assert_eq!(imported[2].question_type, QuizQuestionType::TrueFalse);
    assert_eq!(imported[2].correct_index, 1);
    assert_eq!(imported[3].question_type, QuizQuestionType::Matching);
    assert_eq!(imported[3].matching_pairs.0.len(), 2);

    // Infer question_type when omitted (`multiple_select` via correct_indices >= 2, `matching` via `pairs`)
    let inferred_payload = json!({
        "quiz_questions": [
            {
                "question": "Inferred multi-select?",
                "options": ["One", "Two", "Three"],
                "correct_indices": [2, 0]
            },
            {
                "question": "Inferred matching?",
                "pairs": [
                    { "prompt": "L1", "answer": "R1" },
                    { "prompt": "L2", "answer": "R2" }
                ]
            }
        ]
    })
    .to_string();

    let inferred_deck = Deck::factory().for_(Deck::user, &user).create().await?;
    app.post(format!("/decks/{}/cards/import", inferred_deck.id))
        .acting_as(&user)
        .form([("cards_json", inferred_payload.as_str())])
        .await
        .assert_redirect();

    let inferred_questions = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(inferred_deck.id))
        .order_by(QuizQuestion::id.asc())
        .get()
        .await?;
    assert_eq!(inferred_questions.len(), 2);
    assert_eq!(inferred_questions[0].question_type, QuizQuestionType::MultipleSelect);
    assert_eq!(inferred_questions[0].correct_indices.0, vec![0, 2]);
    assert_eq!(inferred_questions[1].question_type, QuizQuestionType::Matching);
    assert_eq!(inferred_questions[1].matching_pairs.0.len(), 2);

    // Validation errors for malformed multi-type payloads
    let deck_url = format!("/decks/{}", target_deck.id);
    let import_url = format!("/decks/{}/cards/import", target_deck.id);

    let invalid_cases = [
        (
            json!({
                "quiz_questions": [{
                    "question_type": "multiple_select",
                    "question": "Only 1 correct index?",
                    "options": ["A", "B", "C"],
                    "correct_indices": [0]
                }]
            }),
            "at least 2 indices",
        ),
        (
            json!({
                "quiz_questions": [{
                    "question_type": "multiple_select",
                    "question": "Duplicate indices?",
                    "options": ["A", "B", "C"],
                    "correct_indices": [1, 1]
                }]
            }),
            "duplicate indices",
        ),
        (
            json!({
                "quiz_questions": [{
                    "question_type": "true_false",
                    "question": "Bad TF options?",
                    "options": ["Yes", "No"],
                    "correct_index": 0
                }]
            }),
            "[\"True\", \"False\"]",
        ),
        (
            json!({
                "quiz_questions": [{
                    "question_type": "matching",
                    "question": "Too few pairs?",
                    "matching_pairs": [{ "left": "A", "right": "1" }]
                }]
            }),
            "between 2 and 8 pairs",
        ),
        (
            json!({
                "quiz_questions": [{
                    "question_type": "matching",
                    "question": "Duplicate right?",
                    "matching_pairs": [
                        { "left": "A", "right": "Same" },
                        { "left": "B", "right": "same" }
                    ]
                }]
            }),
            "duplicate \"right\"",
        ),
    ];

    for (payload, expected_msg) in invalid_cases {
        let serialized = payload.to_string();
        app.post(&import_url)
            .acting_as(&user)
            .from(&deck_url)
            .form([("cards_json", serialized.as_str())])
            .await
            .assert_invalid_messages(&[("cards_json", expected_msg)]);
    }

    Ok(())
}
