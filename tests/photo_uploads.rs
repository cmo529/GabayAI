use app::events::DeckGenerationProgressed;
use app::http::handlers::decks;
use app::models::{AiProvider, Deck, DeckStatus, Flashcard, QuizQuestion, Source, SourceKind, User, UserSetting};
use app::services::ai::detect_image_mime_type;
use app::workflows::GenerateStudyDeck;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use laravel::http::Method;
use laravel::http::client::{self, Attachment};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::{broadcast, storage, workflow};

fn sample_jpeg_bytes() -> Vec<u8> {
    vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01,
        0x00, 0x00, 0xFF, 0xD9,
    ]
}

fn sample_webp_bytes() -> Vec<u8> {
    let mut bytes = Vec::from(*b"RIFF");
    bytes.extend_from_slice(&12u32.to_le_bytes());
    bytes.extend_from_slice(b"WEBP");
    bytes.extend_from_slice(b"VP8 ");
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes
}

#[test]
fn detects_supported_image_mime_types_by_magic_bytes() {
    assert_eq!(detect_image_mime_type(&sample_jpeg_bytes()), Some("image/jpeg"));
    assert_eq!(
        detect_image_mime_type(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00]),
        Some("image/png")
    );
    assert_eq!(detect_image_mime_type(&sample_webp_bytes()), Some("image/webp"));
    assert_eq!(detect_image_mime_type(b"not an image"), None);
}

#[laravel::test]
async fn create_page_supports_photos_initial_mode(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/decks/create?mode=photos")
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("Decks/Create")
        .equals("initial_mode", "photos");

    Ok(())
}

#[laravel::test]
async fn users_can_upload_multiple_photos_in_order_and_delete_them(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let workflows = workflow::fake();
    let user = User::factory().create().await?;

    app.post("/decks")
        .acting_as(&user)
        .form([("title", "Biology Lecture Photos"), ("model_name", "gemma3")])
        .attach("photos[]", Attachment::fake_image("page-1.png", 64, 64))
        .attach("photos[]", Attachment::from_data(sample_jpeg_bytes(), "page-2.jpg"))
        .await
        .assert_redirect();

    let deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("Biology Lecture Photos"))
        .await?
        .expect("photo deck created");
    workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == deck.id && run.user_id == user.id);

    let sources = Source::query()
        .filter(Source::deck_id.eq(deck.id))
        .order_by(Source::id.asc())
        .get()
        .await?;
    assert_eq!(sources.len(), 2);
    assert_eq!(sources[0].kind, SourceKind::Image);
    assert_eq!(sources[0].original_filename.as_deref(), Some("page-1.png"));
    assert_eq!(sources[1].kind, SourceKind::Image);
    assert_eq!(sources[1].original_filename.as_deref(), Some("page-2.jpg"));

    let path_0 = sources[0].storage_path.clone().expect("photo 0 path");
    let path_1 = sources[1].storage_path.clone().expect("photo 1 path");
    disk.assert_exists(&path_0).await;
    disk.assert_exists(&path_1).await;

    app.delete(route!(decks::destroy, &deck)?)
        .acting_as(&user)
        .header("x-inertia", "true")
        .await
        .assert_status(303);

    app.assert_database_missing("decks", json!({ "id": deck.id })).await;
    app.assert_database_missing("sources", json!({ "deck_id": deck.id }))
        .await;
    disk.assert_missing(&path_0).await;
    disk.assert_missing(&path_1).await;

    Ok(())
}

#[laravel::test]
async fn photo_uploads_validate_file_type_max_count_and_required_source(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _workflows = workflow::fake();
    let user = User::factory().create().await?;

    // Disguised non-image file in photos[] must be rejected.
    app.post("/decks")
        .acting_as(&user)
        .from("/decks/create?mode=photos")
        .form([("title", "Invalid Photo"), ("model_name", "gemma3")])
        .attach(
            "photos[]",
            Attachment::from_data(b"not really a jpeg".to_vec(), "notes.jpg"),
        )
        .await
        .assert_invalid(&["photos.0"]);

    // More than 20 photos is rejected by the upload limit guard (413 Payload Too Large).
    let mut too_many = app
        .post("/decks")
        .acting_as(&user)
        .from("/decks/create?mode=photos")
        .form([("title", "Too Many Photos"), ("model_name", "gemma3")]);
    for i in 1..=21 {
        too_many = too_many.attach("photos[]", Attachment::fake_image(format!("page-{i}.png"), 16, 16));
    }
    too_many.await.assert_status(413);

    // Submitting with no notes, no source_file, and no photos must be rejected.
    app.post("/decks")
        .acting_as(&user)
        .from("/decks/create")
        .form([("title", "Empty Deck"), ("model_name", "gemma3")])
        .await
        .assert_invalid(&["raw_notes"]);

    Ok(())
}

#[laravel::test]
async fn workflow_batches_multiple_photos_for_google_ai_studio_with_inline_data_and_deduplication(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let workflows = workflow::fake();
    let user = User::factory().create().await?;

    create!(UserSetting {
        user: &user,
        ai_provider: AiProvider::GoogleAiStudio,
        google_ai_api_key: Some("AIzaPhotoVisionKey".to_owned()),
        google_ai_default_model: "gemini-2.5-flash",
    })
    .await?;

    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "Cell Biology Photos"),
            ("ai_provider", "google_ai_studio"),
            ("model_name", "gemini-2.5-flash"),
        ])
        .attach("photos[]", Attachment::fake_image("slide-1.png", 32, 32))
        .attach("photos[]", Attachment::fake_image("slide-2.png", 32, 32))
        .attach("photos[]", Attachment::fake_image("slide-3.png", 32, 32))
        .attach("photos[]", Attachment::fake_image("slide-4.png", 32, 32))
        .await
        .assert_redirect();

    let deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("Cell Biology Photos"))
        .await?
        .expect("google ai photo deck created");
    workflows.assert_started_where::<GenerateStudyDeck>(|run| run.deck_id == deck.id && run.user_id == user.id);
    drop(workflows);

    let sources = Source::query()
        .filter(Source::deck_id.eq(deck.id))
        .order_by(Source::id.asc())
        .get()
        .await?;
    assert_eq!(sources.len(), 4);
    let first_photo_bytes = disk.get(sources[0].storage_path.as_deref().unwrap()).await?;
    let expected_first_b64 = STANDARD.encode(&first_photo_bytes);

    let batch_0_json = json!({
        "flashcards": [
            {
                "front": "What is mitosis?",
                "back": "Cell division producing two genetically identical daughter cells.",
                "hint": null,
                "explanation": null
            }
        ],
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "Which phase separates sister chromatids?",
                "options": ["Anaphase", "Prophase", "Metaphase", "Telophase"],
                "correct_indices": [0],
                "matching_pairs": [],
                "rationale": "Spindle fibers pull sister chromatids apart during anaphase."
            }
        ]
    });

    let batch_1_json = json!({
        "flashcards": [
            {
                "front": "1. what is mitosis?",
                "back": "Duplicate card across batches that should be deduplicated.",
                "hint": null,
                "explanation": null
            },
            {
                "front": "What is meiosis?",
                "back": "Cell division producing four haploid gametes.",
                "hint": null,
                "explanation": null
            }
        ],
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "How many daughter cells does meiosis produce?",
                "options": ["4", "2", "1", "8"],
                "correct_indices": [0],
                "matching_pairs": [],
                "rationale": "Meiosis goes through two divisions to yield four haploid cells."
            }
        ]
    });

    let http = client::fake()
        .with(
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent",
            client::sequence()
                .push(json!({
                    "candidates": [{
                        "content": { "parts": [{ "text": batch_0_json.to_string() }] }
                    }]
                }))
                .push(json!({
                    "candidates": [{
                        "content": { "parts": [{ "text": batch_1_json.to_string() }] }
                    }]
                })),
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
    run.assert_step_ran("process-photo-batch-0");
    run.assert_step_ran("process-photo-batch-1");
    run.assert_step_ran("finalize-deck");

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Ready);
    assert_eq!(refreshed.total_chunks, 2);
    assert_eq!(refreshed.completed_chunks, 2);

    let cards = Flashcard::query().filter(Flashcard::deck_id.eq(deck.id)).get().await?;
    let questions = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(deck.id))
        .get()
        .await?;
    assert_eq!(cards.len(), 2);
    assert_eq!(questions.len(), 2);

    http.assert_sent_count(2);
    http.assert_sent(|req| {
        if req.method() != Method::POST
            || req.url() != "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent"
            || !req.has_header("x-goog-api-key", "AIzaPhotoVisionKey")
        {
            return false;
        }
        let data = req.data();
        let Some(parts) = data["contents"][0]["parts"].as_array() else {
            return false;
        };
        let inline_parts: Vec<_> = parts.iter().filter(|p| p.get("inlineData").is_some()).collect();
        if inline_parts.len() == 3 {
            inline_parts[0]["inlineData"]["mimeType"] == "image/png"
                && inline_parts[0]["inlineData"]["data"] == expected_first_b64
        } else {
            false
        }
    });
    http.assert_sent(|req| {
        let data = req.data();
        let Some(parts) = data["contents"][0]["parts"].as_array() else {
            return false;
        };
        let inline_parts: Vec<_> = parts.iter().filter(|p| p.get("inlineData").is_some()).collect();
        inline_parts.len() == 1 && inline_parts[0]["inlineData"]["mimeType"] == "image/png"
    });

    broadcasts.assert_broadcasted_where::<DeckGenerationProgressed>(|event| {
        event.channels.contains(&format!("private-decks.{}", deck.id)) && event.payload["status"] == "ready"
    });

    Ok(())
}

#[laravel::test]
async fn workflow_batches_multiple_photos_for_ollama_vision_models(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let workflows = workflow::fake();
    let user = User::factory().create().await?;

    app.post("/decks")
        .acting_as(&user)
        .form([
            ("title", "Chemistry Lab Notes"),
            ("ai_provider", "ollama"),
            ("model_name", "gemma3"),
        ])
        .attach("photos[]", Attachment::fake_image("lab-1.png", 32, 32))
        .attach("photos[]", Attachment::fake_image("lab-2.png", 32, 32))
        .attach("photos[]", Attachment::from_data(sample_jpeg_bytes(), "lab-3.jpg"))
        .await
        .assert_redirect();

    let deck = Deck::first_where(Deck::user_id.eq(user.id) & Deck::title.eq("Chemistry Lab Notes"))
        .await?
        .expect("ollama photo deck created");
    drop(workflows);

    let batch_0 = json!({
        "flashcards": [
            { "front": "What is Boyle's Law?", "back": "Pressure is inversely proportional to volume at constant T.", "hint": null, "explanation": null }
        ],
        "quiz_questions": [
            {
                "question_type": "true_false",
                "question": "At constant temperature, halving gas volume doubles pressure.",
                "options": ["True", "False"],
                "correct_indices": [0],
                "matching_pairs": [],
                "rationale": "P1*V1 = P2*V2 at constant temperature."
            }
        ]
    });
    let batch_1 = json!({
        "flashcards": [
            { "front": "What is Charles's Law?", "back": "Volume is directly proportional to Kelvin temperature at constant P.", "hint": null, "explanation": null }
        ],
        "quiz_questions": [
            {
                "question_type": "single_choice",
                "question": "Which temperature scale must be used in Charles's Law?",
                "options": ["Kelvin", "Celsius", "Fahrenheit", "Rankine only"],
                "correct_indices": [0],
                "matching_pairs": [],
                "rationale": "Gas laws require absolute temperature in Kelvin."
            }
        ]
    });

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::sequence()
                .push(json!({ "message": { "content": batch_0.to_string() } }))
                .push(json!({ "message": { "content": batch_1.to_string() } })),
        )
        .prevent_stray_requests();

    let run = app
        .workflow(GenerateStudyDeck {
            deck_id: deck.id,
            user_id: user.id,
        })
        .await;

    run.assert_completed();
    run.assert_step_ran("process-photo-batch-0");
    run.assert_step_ran("process-photo-batch-1");
    run.assert_step_ran("finalize-deck");

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Ready);
    assert_eq!(refreshed.total_chunks, 2);
    assert_eq!(refreshed.completed_chunks, 2);

    assert_eq!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(deck.id))
            .count()
            .await?,
        2
    );
    assert_eq!(
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(deck.id))
            .count()
            .await?,
        2
    );

    http.assert_sent_count(2);
    http.assert_sent(|req| {
        req.data()["model"] == "gemma3"
            && req.data()["messages"][1]["images"]
                .as_array()
                .is_some_and(|imgs| imgs.len() == 2)
    });
    http.assert_sent(|req| {
        req.data()["model"] == "gemma3"
            && req.data()["messages"][1]["images"]
                .as_array()
                .is_some_and(|imgs| imgs.len() == 1)
    });

    Ok(())
}

#[laravel::test]
async fn workflow_fails_fatally_when_ollama_model_does_not_support_vision(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    let user = User::factory().create().await?;
    let deck = Deck::factory().for_(Deck::user, &user).pending().create().await?;

    let stored_path = "sources/text-only-test.jpg";
    disk.put(stored_path, sample_jpeg_bytes()).await?;
    create!(Source {
        deck: &deck,
        kind: SourceKind::Image,
        original_filename: Some("note.jpg".to_owned()),
        storage_path: Some(stored_path.to_owned()),
    })
    .await?;

    let http = client::fake()
        .with(
            "http://localhost:11434/api/chat",
            client::response()
                .status(400)
                .json(json!({ "error": "missing data required for image input" })),
        )
        .prevent_stray_requests();

    let run = app
        .workflow(GenerateStudyDeck {
            deck_id: deck.id,
            user_id: user.id,
        })
        .await;

    run.assert_failed();
    http.assert_sent_count(1);

    let refreshed = Deck::find_or_fail(deck.id).await?;
    assert_eq!(refreshed.status, DeckStatus::Failed);
    let err = refreshed.error_message.unwrap_or_default();
    assert!(err.contains("does not support image input"));

    Ok(())
}
