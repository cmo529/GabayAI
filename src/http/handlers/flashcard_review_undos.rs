use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::http::handlers::shared_decks;
use crate::models::{Deck, DeckPolicy, Flashcard, FlashcardProgress, ReviewLog, User};
use crate::services::spaced_repetition::{DEFAULT_EASE_FACTOR, MIN_EASE_FACTOR};

#[laravel::input]
#[validate(authenticated)]
pub struct UndoReviewInput {
    #[validate(min_value(1))]
    pub review_log_id: u64,
    pub previous_ease_factor: f64,
    #[validate(min_value(0))]
    pub previous_interval_days: i32,
    #[validate(min_value(0))]
    pub previous_repetitions: i32,
    pub previous_next_review_at: Timestamp,
    pub previous_last_reviewed_at: Option<Timestamp>,
    pub had_progress: bool,
    #[serde(default)]
    pub previous_fsrs_stability: f64,
    #[serde(default)]
    pub previous_fsrs_difficulty: f64,
    #[serde(default)]
    pub previous_fsrs_lapses: i32,
}

#[derive(Serialize)]
pub struct RestoredCardResponse {
    pub flashcard_id: u64,
    pub ease_factor: f64,
    pub interval_days: i32,
    pub repetitions: i32,
    pub fsrs_stability: f64,
    pub fsrs_difficulty: f64,
    pub fsrs_lapses: i32,
    pub next_review_at: Timestamp,
    pub last_reviewed_at: Option<Timestamp>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut flashcard: Flashcard,
    session: Session,
    Valid(input): Valid<UndoReviewInput>,
) -> laravel::Result<Json<RestoredCardResponse>> {
    let deck = Deck::find_or_fail(flashcard.deck_id).await?;
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    let Some(review_log) = ReviewLog::first_where(
        ReviewLog::id.eq(input.review_log_id)
            & ReviewLog::user_id.eq(user.id)
            & ReviewLog::flashcard_id.eq(flashcard.id),
    )
    .await?
    else {
        return Err(laravel::abort(404));
    };

    let ease_factor = if input.previous_ease_factor.is_finite() {
        input.previous_ease_factor.max(MIN_EASE_FACTOR)
    } else {
        DEFAULT_EASE_FACTOR
    };
    let interval_days = input.previous_interval_days.max(0);
    let repetitions = input.previous_repetitions.max(0);
    let fsrs_stability = if input.previous_fsrs_stability.is_finite() {
        input.previous_fsrs_stability.max(0.0)
    } else {
        0.0
    };
    let fsrs_difficulty = if input.previous_fsrs_difficulty.is_finite() {
        input.previous_fsrs_difficulty.max(0.0)
    } else {
        0.0
    };
    let fsrs_lapses = input.previous_fsrs_lapses.max(0);
    let next_review_at = input.previous_next_review_at;
    let last_reviewed_at = input.previous_last_reviewed_at;
    let is_owner = user.id == deck.user_id;

    db::transaction(async |_| {
        review_log.delete().await?;

        if input.had_progress {
            if let Some(mut progress) = FlashcardProgress::first_where(
                FlashcardProgress::user_id.eq(user.id) & FlashcardProgress::flashcard_id.eq(flashcard.id),
            )
            .await?
            {
                update!(progress {
                    ease_factor,
                    interval_days,
                    repetitions,
                    fsrs_stability,
                    fsrs_difficulty,
                    fsrs_lapses,
                    next_review_at,
                    last_reviewed_at,
                })
                .await?;
            } else {
                create!(FlashcardProgress {
                    user_id: user.id,
                    deck_id: deck.id,
                    flashcard_id: flashcard.id,
                    ease_factor,
                    interval_days,
                    repetitions,
                    fsrs_stability,
                    fsrs_difficulty,
                    fsrs_lapses,
                    next_review_at,
                    last_reviewed_at,
                })
                .await?;
            }
        } else {
            FlashcardProgress::query()
                .filter(FlashcardProgress::user_id.eq(user.id) & FlashcardProgress::flashcard_id.eq(flashcard.id))
                .delete()
                .await?;
        }

        if is_owner {
            update!(flashcard {
                ease_factor,
                interval_days,
                repetitions,
                fsrs_stability,
                fsrs_difficulty,
                fsrs_lapses,
                next_review_at,
                last_reviewed_at,
            })
            .await?;
        }

        Ok::<(), laravel::Error>(())
    })
    .await?;

    Ok(Json(RestoredCardResponse {
        flashcard_id: flashcard.id,
        ease_factor,
        interval_days,
        repetitions,
        fsrs_stability,
        fsrs_difficulty,
        fsrs_lapses,
        next_review_at,
        last_reviewed_at,
    }))
}
