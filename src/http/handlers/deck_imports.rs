use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;

use crate::actions::deck_items::{self, NewFlashcardItem, NewQuizQuestionItem};
use crate::http::handlers::decks;
use crate::models::{Deck, DeckStatus, Tag, User};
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
    pub tag_ids: Option<Vec<u64>>,
    #[validate(each(max_length(60)))]
    pub tag_names: Option<Vec<String>>,
    #[serde(default)]
    pub is_public: bool,
    #[validate(required_without_all(cards_file, cards_text), max_length(2_000_000))]
    pub cards_json: Option<String>,
    #[validate(max_length(2_000_000))]
    pub cards_text: Option<String>,
    #[validate(extensions("json", "csv", "tsv", "txt"), max_kilobytes(5_120))]
    pub cards_file: Option<UploadedFile>,
    #[validate(max_length(16))]
    pub format: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<ImportDeckInput>,
) -> laravel::Result<Redirect> {
    let (parsed, filename, import_source_label) = card_json::parse_uploaded_or_pasted_any(
        input.cards_file,
        input.cards_json,
        input.cards_text,
        input.format.as_deref(),
    )
    .await?;

    let title = input
        .title
        .or(parsed.deck_title)
        .or_else(|| filename.as_deref().and_then(card_json::filename_stem_title))
        .ok_or_else(|| {
            card_json::field_error("title", "Please enter a deck title or include one in the import file.")
        })?;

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
            source_citation: card.source_citation,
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
                source_citation: question.source_citation,
                question_type: question.question_type,
                question: question.question,
                options: question.options,
                correct_index,
                correct_indices: question.correct_indices,
                matching_pairs: question.matching_pairs,
                accepted_answers: question.accepted_answers,
                rationale: question.rationale,
            }
        })
        .collect();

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

    let card_count = flashcard_items.len();
    let quiz_count = quiz_items.len();
    let now = laravel::now().timestamp();

    let deck = db::transaction_with_attempts(5, async |_| {
        let mut deck = create!(Deck {
            user: &user,
            tag_id: resolved_tags.first().map(|tag| tag.id),
            title: &title,
            description: description.clone(),
            is_public: input.is_public,
            model_name: import_source_label,
            status: DeckStatus::Ready,
            total_chunks: 1,
            completed_chunks: 1,
        })
        .await?;

        if !resolved_tags.is_empty() {
            Tag::sync_for_deck(&mut deck, &resolved_tags).await?;
        }

        deck_items::insert_flashcards(deck.id, &flashcard_items, now).await?;
        deck_items::insert_quiz_questions(deck.id, &quiz_items, now).await?;

        Ok::<Deck, laravel::Error>(deck)
    })
    .await?;

    inertia::flash("toast", card_json::import_summary(card_count, quiz_count, &deck.title))?;

    Ok(redirect!(decks::show, &deck))
}
