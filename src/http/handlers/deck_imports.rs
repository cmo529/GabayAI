use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;

use crate::actions::deck_items::{self, NewFlashcardItem, NewQuizQuestionItem};
use crate::http::handlers::decks;
use crate::models::{Deck, DeckStatus, MAX_TAG_NAME_CHARS, Tag, User, clean_tag_name};
use crate::services::card_json;

const MAX_TITLE_CHARS: usize = 160;
const MAX_DESCRIPTION_CHARS: usize = 1_000;

#[laravel::input]
#[validate(authenticated)]
pub struct ImportDeckInput {
    #[validate(max_length(160))]
    pub title: Option<String>,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    pub tag_id: Option<u64>,
    #[validate(max_length(60))]
    pub tag_name: Option<String>,
    #[validate(required_without(cards_file), max_length(2_000_000))]
    pub cards_json: Option<String>,
    #[validate(extensions("json"), max_kilobytes(5_120))]
    pub cards_file: Option<UploadedFile>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<ImportDeckInput>,
) -> laravel::Result<Redirect> {
    let (parsed, filename) = card_json::parse_uploaded_or_pasted(input.cards_file, input.cards_json).await?;

    let title = input
        .title
        .or(parsed.deck_title)
        .or_else(|| filename.as_deref().and_then(card_json::filename_stem_title))
        .ok_or_else(|| card_json::field_error("title", "Please enter a deck title or include one in the JSON file."))?;

    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(card_json::field_error(
            "title",
            format!("The deck title may not exceed {MAX_TITLE_CHARS} characters."),
        ));
    }

    let description = input.description.or(parsed.deck_description);
    if let Some(ref text) = description
        && text.chars().count() > MAX_DESCRIPTION_CHARS
    {
        return Err(card_json::field_error(
            "description",
            format!("The deck description may not exceed {MAX_DESCRIPTION_CHARS} characters."),
        ));
    }

    let flashcard_items: Vec<NewFlashcardItem> = parsed
        .cards
        .into_iter()
        .map(|card| NewFlashcardItem {
            source_chunk_index: 0,
            front: card.front,
            back: card.back,
            hint: card.hint,
            explanation: card.explanation,
        })
        .collect();

    let quiz_items: Vec<NewQuizQuestionItem> = parsed
        .quiz_questions
        .into_iter()
        .map(|question| {
            let correct_index = question
                .correct_index
                .or_else(|| question.correct_indices.first().copied())
                .unwrap_or(0);
            NewQuizQuestionItem {
                source_chunk_index: 0,
                question_type: question.question_type,
                question: question.question,
                options: question.options,
                correct_index,
                correct_indices: question.correct_indices,
                matching_pairs: question.matching_pairs,
                rationale: question.rationale,
            }
        })
        .collect();

    let cleaned_tag_name = input
        .tag_name
        .as_deref()
        .map(clean_tag_name)
        .filter(|name| !name.is_empty());

    if let Some(ref cleaned) = cleaned_tag_name
        && cleaned.chars().count() > MAX_TAG_NAME_CHARS
    {
        return Err(card_json::field_error(
            "tag_name",
            format!("Tag name may not exceed {MAX_TAG_NAME_CHARS} characters."),
        ));
    }

    if cleaned_tag_name.is_none()
        && let Some(id) = input.tag_id
        && !Tag::query()
            .filter(Tag::id.eq(id) & Tag::user_id.eq(user.id))
            .exists()
            .await?
    {
        return Err(card_json::field_error("tag_id", "Selected tag was not found."));
    }

    let card_count = flashcard_items.len();
    let quiz_count = quiz_items.len();
    let now = laravel::now().timestamp();

    let deck = db::transaction(async |_| {
        let resolved_tag = Tag::resolve_for_user(user.id, input.tag_id, cleaned_tag_name.as_deref()).await?;
        let deck = create!(Deck {
            user: &user,
            tag_id: resolved_tag.map(|tag| tag.id),
            title,
            description,
            model_name: "json-import",
            status: DeckStatus::Ready,
            total_chunks: 1,
            completed_chunks: 1,
        })
        .await?;

        deck_items::insert_flashcards(deck.id, &flashcard_items, now).await?;
        deck_items::insert_quiz_questions(deck.id, &quiz_items, now).await?;

        Ok::<Deck, laravel::Error>(deck)
    })
    .await?;

    inertia::flash("toast", card_json::import_summary(card_count, quiz_count, &deck.title))?;

    Ok(redirect!(decks::show, &deck))
}
