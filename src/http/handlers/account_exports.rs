use laravel::http::Download;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::actions::audit::AuditEntry;
use crate::models::{
    AuditCategory, AuditSeverity, Deck, DeckBookmark, DeckStatus, DeckTagBrief, Flashcard, FlashcardProgress,
    GenerationDensity, GenerationDifficulty, GenerationMode, QuizQuestion, QuizSessionLog, ReviewLog,
    SchedulerAlgorithm, SourceKind, StarredFlashcard, StarredQuizQuestion, Tag, User, UserRole,
};

#[derive(Serialize)]
struct AccountDataExport {
    version: u32,
    exported_at: Timestamp,
    profile: ExportedProfile,
    tags: Vec<ExportedTag>,
    decks: Vec<ExportedDeck>,
    bookmarked_deck_ids: Vec<u64>,
    starred_flashcard_ids: Vec<u64>,
    starred_quiz_question_ids: Vec<u64>,
    flashcard_progress: Vec<FlashcardProgress>,
    review_logs: Vec<ReviewLog>,
    quiz_session_logs: Vec<QuizSessionLog>,
}

#[derive(Serialize)]
struct ExportedProfile {
    id: u64,
    name: String,
    email: String,
    role: UserRole,
    scheduler: SchedulerAlgorithm,
    daily_new_limit: Option<i32>,
    daily_review_limit: Option<i32>,
    email_verified_at: Option<Timestamp>,
    created_at: Timestamp,
}

#[derive(Serialize)]
struct ExportedTag {
    id: u64,
    name: String,
    created_at: Timestamp,
}

#[derive(Serialize)]
struct ExportedSource {
    id: u64,
    kind: SourceKind,
    original_filename: Option<String>,
    char_count: i32,
    created_at: Timestamp,
}

#[derive(Serialize)]
struct ExportedDeck {
    id: u64,
    title: String,
    description: Option<String>,
    is_public: bool,
    archived_at: Option<Timestamp>,
    status: DeckStatus,
    generation_mode: GenerationMode,
    difficulty: GenerationDifficulty,
    density: GenerationDensity,
    output_language: String,
    custom_instructions: Option<String>,
    tags: Vec<DeckTagBrief>,
    sources: Vec<ExportedSource>,
    flashcards: Vec<Flashcard>,
    quiz_questions: Vec<QuizQuestion>,
    created_at: Timestamp,
    updated_at: Timestamp,
}

pub async fn show(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Download> {
    let user_id = user.id;

    let (
        tags,
        decks,
        bookmarked_deck_ids,
        starred_flashcard_ids,
        starred_quiz_question_ids,
        flashcard_progress,
        review_logs,
        quiz_session_logs,
    ) = tokio::try_join!(
        Tag::query()
            .filter(Tag::user_id.eq(user_id))
            .order_by(Tag::id.asc())
            .get(),
        Deck::query()
            .filter(Deck::user_id.eq(user_id))
            .with((
                Deck::tag,
                Deck::tags,
                Deck::sources,
                Deck::flashcards,
                Deck::quiz_questions,
            ))
            .order_by(Deck::id.asc())
            .get(),
        DeckBookmark::query()
            .filter(DeckBookmark::user_id.eq(user_id))
            .order_by(DeckBookmark::deck_id.asc())
            .pluck(DeckBookmark::deck_id),
        StarredFlashcard::query()
            .filter(StarredFlashcard::user_id.eq(user_id))
            .order_by(StarredFlashcard::flashcard_id.asc())
            .pluck(StarredFlashcard::flashcard_id),
        StarredQuizQuestion::query()
            .filter(StarredQuizQuestion::user_id.eq(user_id))
            .order_by(StarredQuizQuestion::quiz_question_id.asc())
            .pluck(StarredQuizQuestion::quiz_question_id),
        FlashcardProgress::query()
            .filter(FlashcardProgress::user_id.eq(user_id))
            .order_by(FlashcardProgress::id.asc())
            .get(),
        ReviewLog::query()
            .filter(ReviewLog::user_id.eq(user_id))
            .order_by(ReviewLog::reviewed_at.asc())
            .order_by(ReviewLog::id.asc())
            .get(),
        QuizSessionLog::query()
            .filter(QuizSessionLog::user_id.eq(user_id))
            .order_by(QuizSessionLog::completed_at.asc())
            .order_by(QuizSessionLog::id.asc())
            .get(),
    )?;

    let now = laravel::now();
    let exported_decks: Vec<ExportedDeck> = decks
        .into_iter()
        .map(|deck| {
            let resolved_tags = deck.resolved_tags();
            let sources = deck
                .sources
                .try_loaded()
                .map(|items| {
                    items
                        .iter()
                        .map(|s| ExportedSource {
                            id: s.id,
                            kind: s.kind,
                            original_filename: s.original_filename.clone(),
                            char_count: s.char_count,
                            created_at: s.created_at,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let flashcards = deck
                .flashcards
                .try_loaded()
                .map(<[Flashcard]>::to_vec)
                .unwrap_or_default();
            let quiz_questions = deck
                .quiz_questions
                .try_loaded()
                .map(<[QuizQuestion]>::to_vec)
                .unwrap_or_default();

            ExportedDeck {
                id: deck.id,
                title: deck.title,
                description: deck.description,
                is_public: deck.is_public,
                archived_at: deck.archived_at,
                status: deck.status,
                generation_mode: deck.generation_mode,
                difficulty: deck.difficulty,
                density: deck.density,
                output_language: deck.output_language,
                custom_instructions: deck.custom_instructions,
                tags: resolved_tags,
                sources,
                flashcards,
                quiz_questions,
                created_at: deck.created_at,
                updated_at: deck.updated_at,
            }
        })
        .collect();

    let payload = AccountDataExport {
        version: 1,
        exported_at: now.timestamp(),
        profile: ExportedProfile {
            id: user.id,
            name: user.name.clone(),
            email: user.email.clone(),
            role: user.role,
            scheduler: user.scheduler,
            daily_new_limit: user.daily_new_limit,
            daily_review_limit: user.daily_review_limit,
            email_verified_at: user.email_verified_at,
            created_at: user.created_at,
        },
        tags: tags
            .into_iter()
            .map(|tag| ExportedTag {
                id: tag.id,
                name: tag.name,
                created_at: tag.created_at,
            })
            .collect(),
        decks: exported_decks,
        bookmarked_deck_ids,
        starred_flashcard_ids,
        starred_quiz_question_ids,
        flashcard_progress,
        review_logs,
        quiz_session_logs,
    };

    let json_body = serde_json::to_string_pretty(&payload)?;
    let filename = format!("gabayai-data-export-{}.json", now.format("%Y-%m-%d"));

    AuditEntry::new(
        "account.data_exported",
        AuditCategory::Account,
        format!("{} exported a personal data archive", user.email),
    )
    .severity(AuditSeverity::Info)
    .actor(&user)
    .target("user", user.id, format!("{} ({})", user.name, user.email))
    .request(&request)
    .record()
    .await?;

    Ok(Download::new(filename, json_body).with_header("content-type", "application/json; charset=utf-8"))
}
