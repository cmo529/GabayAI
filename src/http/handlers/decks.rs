use laravel::broadcast::Channel;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use laravel::{storage, workflow};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::AuditEntry;
use crate::events::DeckGenerationProgressed;
use crate::http::handlers::{dashboard, public_decks, shared_decks};
use crate::models::{
    AiSetting, AuditCategory, AuditSeverity, Deck, DeckBookmark, DeckPolicy, DeckStatus, Flashcard, FlashcardProgress,
    GenerationDensity, GenerationDifficulty, GenerationMode, MAX_TAG_NAME_CHARS, QuizQuestion, QuizSessionLog, Source,
    SourceKind, StarredFlashcard, StarredQuizQuestion, Tag, User, UserRole, clean_tag_name,
};
use crate::workflows::GenerateStudyDeck;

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
    pub tag_ids: Option<Vec<u64>>,
    #[validate(each(max_length(60)))]
    pub tag_names: Option<Vec<String>>,
    #[serde(default)]
    pub is_public: bool,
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
    pub tag_ids: Sometimes<Vec<u64>>,
    #[validate(each(max_length(60)))]
    pub tag_names: Sometimes<Vec<String>>,
    pub is_public: Sometimes<bool>,
}

#[laravel::query]
pub struct CreateDeckQuery {
    pub mode: Option<String>,
    pub tag: Option<u64>,
}

pub async fn create(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<CreateDeckQuery>,
) -> laravel::Result<Page> {
    let (settings, tags) = tokio::try_join!(AiSetting::resolved(), Tag::list_for_user(user.id))?;
    let initial_tag_id = query.tag.filter(|id| tags.iter().any(|tag| tag.id == *id));
    let initial_mode = match query.mode.as_deref() {
        Some("upload") => "upload",
        Some("photos") => "photos",
        Some("import") => "import",
        _ => "paste",
    };

    let ai_configured = settings.is_active_provider_configured();

    Ok(inertia::render(
        "Decks/Create",
        props! {
            ai_configured,
            initial_mode,
            tags,
            initial_tag_id,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StoreDeckInput>,
) -> laravel::Result<Redirect> {
    let settings = AiSetting::resolved().await?;
    let chosen_provider = settings.ai_provider;
    let generation_mode = input.generation_mode.unwrap_or(GenerationMode::Both);
    let difficulty = input.difficulty.unwrap_or(GenerationDifficulty::Standard);
    let density = input.density.unwrap_or(GenerationDensity::Normal);
    let output_language = input
        .output_language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("English")
        .to_owned();
    let custom_instructions = input
        .custom_instructions
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    if !settings.is_active_provider_configured() {
        invalid!(
            ai_provider => "AI generation is not configured yet. Please contact an administrator."
        );
    }

    let chosen_model = settings.active_default_model().to_owned();

    let tag_ids_input = input.tag_ids.unwrap_or_default();
    let tag_names_input = input.tag_names.unwrap_or_default();
    let resolved_tags = Tag::resolve_many_for_user(
        user.id,
        &tag_ids_input,
        &tag_names_input,
        input.tag_id,
        input.tag_name.as_deref(),
    )
    .await?;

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
        let mut deck = create!(Deck {
            user: &user,
            tag_id: resolved_tags.first().map(|tag| tag.id),
            title: &input.title,
            description: input.description.clone(),
            is_public: input.is_public,
            ai_provider: chosen_provider,
            model_name: &chosen_model,
            generation_mode,
            difficulty,
            density,
            output_language: &output_language,
            custom_instructions: custom_instructions.clone(),
            status: DeckStatus::Pending,
        })
        .await?;

        if !resolved_tags.is_empty() {
            Tag::sync_for_deck(&mut deck, &resolved_tags).await?;
        }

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

    let started = match GenerateStudyDeck::new(deck.id, user.id)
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
        GenerationMode::Both => "Deck queued! Generating flashcards and quiz questions...",
        GenerationMode::FlashcardsOnly => "Deck queued! Generating flashcards...",
        GenerationMode::QuizOnly => "Deck queued! Generating quiz questions...",
    };

    inertia::flash("toast", toast)?;

    Ok(redirect!(show, &deck))
}

#[derive(Serialize)]
pub struct DeckAbilities {
    pub update: bool,
    pub delete: bool,
    pub duplicate: bool,
}

#[derive(Serialize)]
pub struct DeckAuthor {
    pub id: u64,
    pub name: String,
    pub role: UserRole,
}

pub async fn show(Authenticated(user): Authenticated<User>, mut deck: Deck, session: Session) -> laravel::Result<Page> {
    let session_share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, session_share_token.as_deref()))
        .await?;
    deck.load((Deck::tag, Deck::tags, Deck::user)).await?;

    let can = DeckAbilities {
        update: user.can(DeckPolicy::update, &deck).await?,
        delete: user.can(DeckPolicy::delete, &deck).await?,
        duplicate: user
            .can(
                DeckPolicy::duplicate_with_token,
                (&deck, session_share_token.as_deref()),
            )
            .await?,
    };
    let author = deck
        .user
        .try_loaded()
        .map(|owner| DeckAuthor {
            id: owner.id,
            name: owner.name.clone(),
            role: owner.role,
        })
        .unwrap_or_else(|| DeckAuthor {
            id: deck.user_id,
            name: String::from("Unknown"),
            role: UserRole::User,
        });

    let deck_tags = deck.resolved_tags();
    let share_token = if can.update { deck.share_token.clone() } else { None };
    let via_share_link = !can.update && !deck.is_public;

    let deck_id = deck.id;
    let user_id = user.id;

    let (starred_flashcard_ids, starred_quiz_question_ids, is_bookmarked, has_sources, settings) = tokio::try_join!(
        StarredFlashcard::ids_for_user_in_deck(user_id, deck_id),
        StarredQuizQuestion::ids_for_user_in_deck(user_id, deck_id),
        DeckBookmark::query()
            .filter(DeckBookmark::user_id.eq(user_id) & DeckBookmark::deck_id.eq(deck_id))
            .exists(),
        Source::query().filter(Source::deck_id.eq(deck_id)).exists(),
        AiSetting::resolved(),
    )?;
    let ai_configured = settings.is_active_provider_configured();

    let deck_channel = Channel::private(format!("decks.{deck_id}"))?;
    let deck_for_prop = deck.clone();
    let deck_for_due = deck.clone();
    let user_for_due = user.clone();
    let deck_for_cards = deck;

    Ok(inertia::render(
        "Decks/Show",
        props! {
            deck => inertia::lazy(async move || Ok::<_, laravel::Error>(deck_for_prop))
                .live(inertia::on_channel::<DeckGenerationProgressed>(deck_channel.clone()))
                .throttle(500.milliseconds()),
            can,
            author,
            deck_tags,
            starred_flashcard_ids,
            starred_quiz_question_ids,
            is_bookmarked,
            share_token,
            via_share_link,
            has_sources,
            ai_configured,
            tags => inertia::lazy(async move || Tag::list_for_user(user_id).await),
            due_count => inertia::lazy(async move || {
                FlashcardProgress::due_count_for_deck_with_limits(&user_for_due, &deck_for_due, laravel::now()).await
            })
            .live(inertia::on_channel::<DeckGenerationProgressed>(deck_channel.clone()))
            .throttle(500.milliseconds()),
            flashcards => inertia::defer(async move || {
                let cards = Flashcard::query()
                    .filter(Flashcard::deck_id.eq(deck_id))
                    .order_by(Flashcard::source_chunk_index.asc())
                    .order_by(Flashcard::id.asc())
                    .get()
                    .await?;
                FlashcardProgress::apply_for_user(user_id, &deck_for_cards, cards, laravel::now().timestamp()).await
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

    let has_multi_tag_ids = matches!(input.tag_ids, Sometimes::Present(_));
    let has_multi_tag_names = matches!(input.tag_names, Sometimes::Present(_));

    let next_tags: Option<Vec<Tag>> = if has_multi_tag_ids || has_multi_tag_names {
        let ids = match input.tag_ids {
            Sometimes::Present(ids) => ids,
            Sometimes::Missing => Vec::new(),
        };
        let names = match input.tag_names {
            Sometimes::Present(names) => names,
            Sometimes::Missing => Vec::new(),
        };
        Some(Tag::resolve_many_for_user(user.id, &ids, &names, None, None).await?)
    } else if let Some(ref cleaned) = cleaned_tag_name {
        if cleaned.chars().count() > MAX_TAG_NAME_CHARS {
            invalid!(tag_name => "Tag name may not exceed 60 characters.");
        }
        let (tag, _) = Tag::find_or_create_for_user(user.id, cleaned).await?;
        Some(vec![tag])
    } else {
        match input.tag_id {
            Sometimes::Present(Some(id)) => {
                let Some(tag) = Tag::first_where(Tag::id.eq(id) & Tag::user_id.eq(user.id)).await? else {
                    invalid!(tag_id => "Selected tag was not found.");
                };
                Some(vec![tag])
            }
            Sometimes::Present(None) => Some(Vec::new()),
            Sometimes::Missing => None,
        }
    };

    let mut query = deck.update().title(input.title).description(input.description);

    if let Some(ref tags) = next_tags {
        query = query.tag_id(tags.first().map(|tag| tag.id));
    }

    if let Sometimes::Present(is_public) = input.is_public {
        query = query.is_public(is_public);
    }

    query.await?;

    if let Some(ref tags) = next_tags {
        Tag::sync_for_deck(&mut deck, tags).await?;
    }

    inertia::flash("toast", "Deck updated.")?;

    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
    request: Request,
) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::delete, &deck).await?;

    let deleted_other_users_deck = deck.user_id != user.id;
    let deck_id = deck.id;
    let deck_title = deck.title.clone();
    let deck_owner_id = deck.user_id;
    let was_public = deck.is_public;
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

    if deleted_other_users_deck {
        AuditEntry::new(
            "deck.deleted_by_admin",
            AuditCategory::Moderation,
            format!(
                "{} deleted public deck \"{}\" (owner #{})",
                user.email, deck_title, deck_owner_id
            ),
        )
        .severity(AuditSeverity::Critical)
        .actor(&user)
        .target("deck", deck_id, &deck_title)
        .request(&request)
        .metadata(json!({
            "owner_id": deck_owner_id,
            "was_public": was_public,
        }))
        .record()
        .await?;
    }

    inertia::flash("toast", "Deck deleted.")?;

    if deleted_other_users_deck {
        Ok(redirect!(public_decks::index))
    } else {
        Ok(redirect!(dashboard::show))
    }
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
