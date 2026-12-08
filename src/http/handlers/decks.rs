use laravel::broadcast::Channel;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use laravel::{storage, workflow};
use serde::Serialize;

use crate::events::DeckGenerationProgressed;
use crate::http::handlers::dashboard;
use crate::models::{
    AiProvider, Deck, DeckPolicy, DeckStatus, Flashcard, GenerationMode, MAX_TAG_NAME_CHARS, QuizQuestion,
    QuizSessionLog, Source, SourceKind, Tag, User, UserSetting, clean_tag_name,
};
use crate::services::google_ai_studio::GoogleAiModel;
use crate::services::ollama::OllamaModel;
use crate::services::{GoogleAiStudioService, OllamaService};
use crate::workflows::GenerateStudyDeck;

#[derive(Serialize)]
pub struct CreateProviderModels {
    pub provider: AiProvider,
    pub ollama_models: Vec<OllamaModel>,
    pub google_models: Vec<GoogleAiModel>,
    pub error: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDeckInput {
    #[validate(required, max_length(160))]
    pub title: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    pub tag_id: Option<u64>,
    #[validate(max_length(60))]
    pub tag_name: Option<String>,
    pub ai_provider: Option<AiProvider>,
    pub generation_mode: Option<GenerationMode>,
    #[validate(max_length(120))]
    pub model_name: Option<String>,
    #[validate(required_without_all(source_file, photos), max_length(250_000))]
    pub raw_notes: Option<String>,
    #[validate(extensions("pdf", "txt", "md", "docx", "pptx", "ppt"), max_kilobytes(25_600))]
    pub source_file: Option<UploadedFile>,
    #[validate(max_items(20), each(mimes("jpg", "jpeg", "png", "webp"), max_kilobytes(10_240)))]
    pub photos: Option<Vec<UploadedFile>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDeckInput {
    #[validate(required, max_length(160))]
    pub title: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    pub tag_id: Sometimes<Option<u64>>,
    #[validate(max_length(60))]
    pub tag_name: Sometimes<Option<String>>,
}

#[laravel::query]
pub struct CreateDeckQuery {
    pub mode: Option<String>,
    pub tag: Option<u64>,
}

pub async fn create(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<CreateDeckQuery>,
    ollama: Inject<OllamaService>,
    google_ai: Inject<GoogleAiStudioService>,
) -> laravel::Result<Page> {
    let settings = UserSetting::resolved_for_user(user.id).await?;
    let tags = Tag::list_for_user(user.id).await?;
    let initial_tag_id = query.tag.filter(|id| tags.iter().any(|tag| tag.id == *id));
    let initial_mode = match query.mode.as_deref() {
        Some("upload") => "upload",
        Some("photos") => "photos",
        Some("import") => "import",
        _ => "paste",
    };

    let default_provider = settings.ai_provider;
    let default_model = settings.active_default_model().to_owned();
    let google_ai_configured = settings.has_google_api_key();
    let ollama_base_url = settings.ollama_base_url.clone();
    let ollama_default_model = settings.ollama_default_model.clone();
    let google_ai_default_model = settings.google_ai_default_model.clone();

    let ollama_service = (*ollama).clone();
    let google_service = (*google_ai).clone();
    let deferred_ollama_url = settings.ollama_base_url;
    let deferred_google_key = settings.google_ai_api_key;

    Ok(inertia::render(
        "Decks/Create",
        props! {
            default_provider,
            default_model,
            ollama_base_url,
            ollama_default_model,
            google_ai_default_model,
            google_ai_configured,
            initial_mode,
            tags,
            initial_tag_id,
            provider_models => inertia::defer(async move || match default_provider {
                AiProvider::Ollama => match ollama_service.list_models(&deferred_ollama_url).await {
                    Ok(ollama_models) => Ok::<_, laravel::Error>(CreateProviderModels {
                        provider: default_provider,
                        ollama_models,
                        google_models: Vec::new(),
                        error: None,
                    }),
                    Err(err) => Ok(CreateProviderModels {
                        provider: default_provider,
                        ollama_models: Vec::new(),
                        google_models: Vec::new(),
                        error: Some(err.to_string()),
                    }),
                },
                AiProvider::GoogleAiStudio => {
                    if let Some(api_key) = deferred_google_key.as_deref() {
                        match google_service.list_models(api_key).await {
                            Ok(google_models) => Ok(CreateProviderModels {
                                provider: default_provider,
                                ollama_models: Vec::new(),
                                google_models,
                                error: None,
                            }),
                            Err(err) => Ok(CreateProviderModels {
                                provider: default_provider,
                                ollama_models: Vec::new(),
                                google_models: Vec::new(),
                                error: Some(err.to_string()),
                            }),
                        }
                    } else {
                        Ok(CreateProviderModels {
                            provider: default_provider,
                            ollama_models: Vec::new(),
                            google_models: Vec::new(),
                            error: None,
                        })
                    }
                }
            }),
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StoreDeckInput>,
) -> laravel::Result<Redirect> {
    let settings = UserSetting::resolved_for_user(user.id).await?;
    let chosen_provider = input.ai_provider.unwrap_or(settings.ai_provider);
    let generation_mode = input.generation_mode.unwrap_or(GenerationMode::Both);

    if chosen_provider == AiProvider::GoogleAiStudio && !settings.has_google_api_key() {
        invalid!(
            ai_provider => "Google AI Studio API key is not configured. Add it in Settings or set GOOGLE_AI_STUDIO_API_KEY."
        );
    }

    let default_model = settings.default_model_for(chosen_provider);
    let chosen_model = input
        .model_name
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .unwrap_or(default_model)
        .to_owned();

    let cleaned_tag_name = input
        .tag_name
        .as_deref()
        .map(clean_tag_name)
        .filter(|name| !name.is_empty());

    if let Some(ref cleaned) = cleaned_tag_name
        && cleaned.chars().count() > MAX_TAG_NAME_CHARS
    {
        invalid!(tag_name => "Tag name may not exceed 60 characters.");
    }

    if cleaned_tag_name.is_none()
        && let Some(id) = input.tag_id
        && !Tag::query()
            .filter(Tag::id.eq(id) & Tag::user_id.eq(user.id))
            .exists()
            .await?
    {
        invalid!(tag_id => "Selected tag was not found.");
    }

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

    let tx_result = db::transaction(async |_| {
        let resolved_tag = Tag::resolve_for_user(user.id, input.tag_id, cleaned_tag_name.as_deref()).await?;
        let deck = create!(Deck {
            user: &user,
            tag_id: resolved_tag.map(|tag| tag.id),
            title: input.title,
            description: input.description,
            ai_provider: chosen_provider,
            model_name: chosen_model,
            generation_mode,
            status: DeckStatus::Pending,
        })
        .await?;

        if !stored_photos.is_empty() {
            for (client_name, stored_path) in &stored_photos {
                create!(Source {
                    deck: &deck,
                    kind: SourceKind::Image,
                    original_filename: Some(client_name.clone()),
                    storage_path: Some(stored_path.clone()),
                    raw_text: None,
                })
                .await?;
            }
        } else if let Some(prepared) = single_source.clone() {
            create!(Source {
                deck: &deck,
                kind: prepared.kind,
                original_filename: prepared.original_filename,
                storage_path: prepared.storage_path,
                raw_text: prepared.raw_text,
            })
            .await?;
        }

        Ok::<Deck, laravel::Error>(deck)
    })
    .await;

    let mut deck = match tx_result {
        Ok(deck) => deck,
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

    let toast = match generation_mode {
        GenerationMode::Both => {
            format!(
                "Deck queued! Generating flashcards and quiz questions with {}...",
                chosen_provider.label()
            )
        }
        GenerationMode::FlashcardsOnly => {
            format!("Deck queued! Generating flashcards with {}...", chosen_provider.label())
        }
        GenerationMode::QuizOnly => {
            format!(
                "Deck queued! Generating quiz questions with {}...",
                chosen_provider.label()
            )
        }
    };

    inertia::flash("toast", toast)?;

    Ok(redirect!(show, &deck))
}

pub async fn show(Authenticated(user): Authenticated<User>, mut deck: Deck) -> laravel::Result<Page> {
    user.authorize(DeckPolicy::view, &deck).await?;
    deck.load(Deck::tag).await?;

    let deck_id = deck.id;
    let user_id = user.id;
    let deck_channel = Channel::private(format!("decks.{deck_id}"))?;
    let deck_for_prop = deck.clone();

    Ok(inertia::render(
        "Decks/Show",
        props! {
            deck => inertia::lazy(async move || Ok::<_, laravel::Error>(deck_for_prop))
                .live(inertia::on_channel::<DeckGenerationProgressed>(deck_channel.clone()))
                .throttle(500.milliseconds()),
            tags => inertia::lazy(async move || Tag::list_for_user(user_id).await),
            due_count => inertia::lazy(async move || {
                Flashcard::query()
                    .filter(
                        Flashcard::deck_id.eq(deck_id)
                            & Flashcard::next_review_at.le(laravel::now().timestamp()),
                    )
                    .count()
                    .await
            })
            .live(inertia::on_channel::<DeckGenerationProgressed>(deck_channel.clone()))
            .throttle(500.milliseconds()),
            flashcards => inertia::defer(async move || {
                Flashcard::query()
                    .filter(Flashcard::deck_id.eq(deck_id))
                    .order_by(Flashcard::source_chunk_index.asc())
                    .order_by(Flashcard::id.asc())
                    .get()
                    .await
            })
            .live(inertia::on_channel::<DeckGenerationProgressed>(deck_channel.clone()))
            .throttle(500.milliseconds()),
            quiz_questions => inertia::defer(async move || {
                QuizQuestion::query()
                    .filter(QuizQuestion::deck_id.eq(deck_id))
                    .order_by(QuizQuestion::source_chunk_index.asc())
                    .order_by(QuizQuestion::id.asc())
                    .get()
                    .await
            })
            .live(inertia::on_channel::<DeckGenerationProgressed>(deck_channel))
            .throttle(500.milliseconds()),
            quiz_session_logs => inertia::defer(async move || {
                QuizSessionLog::query()
                    .filter(QuizSessionLog::user_id.eq(user_id) & QuizSessionLog::deck_id.eq(deck_id))
                    .order_by(QuizSessionLog::completed_at.desc())
                    .order_by(QuizSessionLog::id.desc())
                    .limit(20)
                    .get()
                    .await
            }),
        },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut deck: Deck,
    Valid(input): Valid<UpdateDeckInput>,
) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    let cleaned_tag_name = input
        .tag_name
        .present()
        .and_then(|opt| opt.as_deref())
        .map(clean_tag_name)
        .filter(|name| !name.is_empty());

    let next_tag_id: Option<Option<u64>> = if let Some(ref cleaned) = cleaned_tag_name {
        if cleaned.chars().count() > MAX_TAG_NAME_CHARS {
            invalid!(tag_name => "Tag name may not exceed 60 characters.");
        }
        let (tag, _) = Tag::find_or_create_for_user(user.id, cleaned).await?;
        Some(Some(tag.id))
    } else {
        match input.tag_id {
            Sometimes::Present(Some(id)) => {
                if !Tag::query()
                    .filter(Tag::id.eq(id) & Tag::user_id.eq(user.id))
                    .exists()
                    .await?
                {
                    invalid!(tag_id => "Selected tag was not found.");
                }
                Some(Some(id))
            }
            Sometimes::Present(None) => Some(None),
            Sometimes::Missing => None,
        }
    };

    let mut query = deck.update().title(input.title).description(input.description);

    if let Some(tag_id) = next_tag_id {
        query = query.tag_id(tag_id);
    }

    query.await?;

    inertia::flash("toast", "Deck updated.")?;

    Ok(Redirect::back())
}

pub async fn destroy(Authenticated(user): Authenticated<User>, deck: Deck) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::delete, &deck).await?;

    let workflow_run_id = deck.workflow_run_id;
    let paths: Vec<String> = Source::query()
        .filter(Source::deck_id.eq(deck.id) & Source::storage_path.is_not_null())
        .pluck(Source::storage_path)
        .await?
        .into_iter()
        .flatten()
        .collect();

    deck.delete().await?;

    if let Some(run_id) = workflow_run_id {
        let _ = workflow::cancel(run_id).reason("Deck deleted").await;
    }

    for path in paths {
        let _ = storage::delete(&path).await;
    }

    inertia::flash("toast", "Deck deleted.")?;

    Ok(redirect!(dashboard::show))
}

#[derive(Clone)]
struct PreparedSingleSource {
    kind: SourceKind,
    original_filename: Option<String>,
    storage_path: Option<String>,
    raw_text: Option<String>,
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
