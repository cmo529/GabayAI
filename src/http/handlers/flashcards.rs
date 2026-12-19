use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Deck, DeckPolicy, Flashcard, User};
use crate::services::spaced_repetition::DEFAULT_EASE_FACTOR;

#[laravel::input]
#[validate(authenticated)]
pub struct FlashcardInput {
    #[validate(required, max_length(2000))]
    pub front: String,
    #[validate(required, max_length(5000))]
    pub back: String,
    #[validate(max_length(1000))]
    pub hint: Option<String>,
    #[validate(max_length(5000))]
    pub explanation: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
    Valid(input): Valid<FlashcardInput>,
) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    let (front, back, hint, explanation) = normalize_flashcard_input(input)?;
    let now = laravel::now().timestamp();

    create!(Flashcard {
        deck: &deck,
        source_chunk_index: 0,
        front,
        back,
        hint,
        explanation,
        ease_factor: DEFAULT_EASE_FACTOR,
        interval_days: 0,
        repetitions: 0,
        next_review_at: now,
    })
    .await?;

    inertia::flash("toast", "Flashcard added.")?;

    Ok(Redirect::back())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut flashcard: Flashcard,
    Valid(input): Valid<FlashcardInput>,
) -> laravel::Result<Redirect> {
    let deck = Deck::find_or_fail(flashcard.deck_id).await?;
    user.authorize(DeckPolicy::update, &deck).await?;

    let (front, back, hint, explanation) = normalize_flashcard_input(input)?;

    update!(flashcard {
        front,
        back,
        hint,
        explanation,
    })
    .await?;

    inertia::flash("toast", "Flashcard updated.")?;

    Ok(Redirect::back())
}

pub async fn destroy(Authenticated(user): Authenticated<User>, flashcard: Flashcard) -> laravel::Result<Redirect> {
    let deck = Deck::find_or_fail(flashcard.deck_id).await?;
    user.authorize(DeckPolicy::update, &deck).await?;

    flashcard.delete().await?;

    inertia::flash("toast", "Flashcard deleted.")?;

    Ok(Redirect::back())
}

fn normalize_flashcard_input(
    input: FlashcardInput,
) -> laravel::Result<(String, String, Option<String>, Option<String>)> {
    let front = input.front.trim().to_owned();
    if front.is_empty() {
        invalid!(front => "Front prompt cannot be empty.");
    }

    let back = input.back.trim().to_owned();
    if back.is_empty() {
        invalid!(back => "Back answer cannot be empty.");
    }

    Ok((
        front,
        back,
        normalize_optional(input.hint),
        normalize_optional(input.explanation),
    ))
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value.and_then(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}
