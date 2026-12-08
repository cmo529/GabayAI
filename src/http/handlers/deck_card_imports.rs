use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia;
use laravel::prelude::*;

use crate::actions::deck_items::{self, NewFlashcardItem, NewQuizQuestionItem};
use crate::http::handlers::decks;
use crate::models::{Deck, DeckPolicy, User};
use crate::services::card_json;

#[laravel::input]
#[validate(authenticated)]
pub struct ImportDeckCardsInput {
    #[validate(required_without(cards_file), max_length(2_000_000))]
    pub cards_json: Option<String>,
    #[validate(extensions("json"), max_kilobytes(5_120))]
    pub cards_file: Option<UploadedFile>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
    Valid(input): Valid<ImportDeckCardsInput>,
) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    let (parsed, _filename) = card_json::parse_uploaded_or_pasted(input.cards_file, input.cards_json).await?;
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

    let card_count = flashcard_items.len();
    let quiz_count = quiz_items.len();
    let now = laravel::now().timestamp();
    let deck_id = deck.id;

    db::transaction(async |_| {
        deck_items::insert_flashcards(deck_id, &flashcard_items, now).await?;
        deck_items::insert_quiz_questions(deck_id, &quiz_items, now).await?;

        Ok::<(), laravel::Error>(())
    })
    .await?;

    inertia::flash("toast", card_json::import_summary(card_count, quiz_count, &deck.title))?;

    Ok(redirect!(decks::show, &deck))
}
