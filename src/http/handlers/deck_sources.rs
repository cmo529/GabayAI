use laravel::http::UploadedFile;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::{db, storage};

use crate::http::handlers::decks;
use crate::models::{
    AiSetting, Deck, DeckPolicy, DeckStatus, GenerationDensity, GenerationDifficulty, GenerationMode, Source,
    SourceKind, User,
};
use crate::workflows::GenerateStudyDeck;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDeckSourceInput {
    pub generation_mode: Option<GenerationMode>,
    pub difficulty: Option<GenerationDifficulty>,
    pub density: Option<GenerationDensity>,
    #[validate(max_length(60))]
    pub output_language: Option<String>,
    #[validate(max_length(1000))]
    pub custom_instructions: Option<String>,
    #[validate(required_without_all(source_file, photos), max_length(250_000))]
    pub raw_notes: Option<String>,
    #[validate(extensions("pdf", "txt", "md", "docx", "pptx", "ppt"), max_kilobytes(25_600))]
    pub source_file: Option<UploadedFile>,
    #[validate(max_items(20), each(mimes("jpg", "jpeg", "png", "webp"), max_kilobytes(10_240)))]
    pub photos: Option<Vec<UploadedFile>>,
}

#[derive(Clone)]
struct PreparedSingleSource {
    kind: SourceKind,
    original_filename: Option<String>,
    storage_path: Option<String>,
    raw_text: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut deck: Deck,
    Valid(input): Valid<StoreDeckSourceInput>,
) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    if matches!(deck.status, DeckStatus::Pending | DeckStatus::Processing) {
        invalid!(raw_notes => "Wait for the current generation to finish before adding more material.");
    }

    let settings = AiSetting::resolved().await?;
    let chosen_provider = settings.ai_provider;
    if !settings.is_active_provider_configured() {
        invalid!(ai_provider => "AI generation is not configured yet. Please contact an administrator.");
    }

    let chosen_model = settings.active_default_model().to_owned();
    let chosen_mode = input.generation_mode.unwrap_or(deck.generation_mode);
    let difficulty = input.difficulty.unwrap_or(deck.difficulty);
    let density = input.density.unwrap_or(deck.density);
    let output_language = match input
        .output_language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(lang) => lang.to_owned(),
        None if deck.output_language.trim().is_empty() => "English".to_owned(),
        None => deck.output_language.clone(),
    };
    let custom_instructions = match input.custom_instructions {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        }
        None => deck.custom_instructions.clone(),
    };
    let next_deck_mode = if deck.generation_mode != chosen_mode {
        GenerationMode::Both
    } else {
        deck.generation_mode
    };

    let photos = input.photos.unwrap_or_default();
    let mut stored_photos: Vec<(String, String)> = Vec::new();
    let mut single_source: Option<PreparedSingleSource> = None;

    if !photos.is_empty() {
        for photo in photos {
            let client_name = photo.client_name().to_owned();
            match photo.store("sources").await {
                Ok(stored_path) => stored_photos.push((client_name, stored_path)),
                Err(err) => {
                    for (_, path) in stored_photos {
                        let _ = storage::delete(&path).await;
                    }
                    return Err(err);
                }
            }
        }
    } else if let Some(file) = input.source_file {
        let client_name = file.client_name().to_owned();
        let kind = detect_source_kind(&file);
        let stored_path = file.store("sources").await?;

        single_source = Some(PreparedSingleSource {
            kind,
            original_filename: Some(client_name),
            storage_path: Some(stored_path),
            raw_text: None,
        });
    } else if input.raw_notes.as_deref().is_some_and(|notes| !notes.trim().is_empty()) {
        single_source = Some(PreparedSingleSource {
            kind: SourceKind::Paste,
            original_filename: None,
            storage_path: None,
            raw_text: input.raw_notes,
        });
    } else {
        invalid!(raw_notes => "Provide study notes, upload a document, or add at least one photo.");
    }

    let tx_result = db::transaction_with_attempts(5, async |_| {
        let mut created_ids = Vec::new();

        if !stored_photos.is_empty() {
            for (client_name, stored_path) in &stored_photos {
                let source = create!(Source {
                    deck: &deck,
                    kind: SourceKind::Image,
                    original_filename: Some(client_name.clone()),
                    storage_path: Some(stored_path.clone()),
                    raw_text: None,
                })
                .await?;
                created_ids.push(source.id);
            }
        } else if let Some(prepared) = single_source.clone() {
            let source = create!(Source {
                deck: &deck,
                kind: prepared.kind,
                original_filename: prepared.original_filename,
                storage_path: prepared.storage_path,
                raw_text: prepared.raw_text,
            })
            .await?;
            created_ids.push(source.id);
        }

        update!(deck {
            ai_provider: chosen_provider,
            model_name: &chosen_model,
            generation_mode: next_deck_mode,
            difficulty,
            density,
            output_language: &output_language,
            custom_instructions: custom_instructions.clone(),
            status: DeckStatus::Pending,
            completed_chunks: 0,
            error_message: None::<String>,
        })
        .await?;

        Ok::<(Deck, Vec<u64>), laravel::Error>((deck, created_ids))
    })
    .await;

    let (mut deck, new_source_ids) = match tx_result {
        Ok(res) => res,
        Err(err) => {
            for (_, path) in stored_photos {
                let _ = storage::delete(&path).await;
            }
            if let Some(prepared) = single_source
                && let Some(path) = prepared.storage_path
            {
                let _ = storage::delete(&path).await;
            }
            return Err(err);
        }
    };

    let started = match (GenerateStudyDeck {
        deck_id: deck.id,
        user_id: user.id,
        append: true,
        mode_override: Some(chosen_mode),
        source_ids: new_source_ids,
    })
    .start()
    .unique(format!("decks.{}.generate", deck.id))
    .await
    {
        Ok(started) => started,
        Err(err) => {
            let message: String = err.to_string().chars().take(500).collect();
            let _ = update!(deck {
                status: DeckStatus::Failed,
                error_message: Some(message),
            })
            .await;
            return Err(err);
        }
    };

    update!(deck {
        workflow_run_id: Some(started.id()),
    })
    .await?;

    inertia::flash("toast", "Added new source! Generating additional study items…")?;

    Ok(redirect!(decks::show, &deck))
}

fn detect_source_kind(file: &UploadedFile) -> SourceKind {
    match file.client_extension().map(str::to_ascii_lowercase).as_deref() {
        Some("pdf") => SourceKind::Pdf,
        Some("docx") => SourceKind::Docx,
        Some("pptx") => SourceKind::Pptx,
        Some("ppt") => SourceKind::Ppt,
        Some("txt" | "md") => SourceKind::Txt,
        _ if file.extension() == Some("pdf") => SourceKind::Pdf,
        _ => SourceKind::Txt,
    }
}
