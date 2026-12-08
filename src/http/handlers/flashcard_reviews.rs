use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::Serialize;

use crate::models::{Deck, DeckPolicy, Flashcard, ReviewLog, ReviewRating, User};
use crate::services::spaced_repetition::{CardScheduleState, SpacedRepetitionService};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreReviewInput {
    pub rating: ReviewRating,
}

#[derive(Serialize)]
pub struct ReviewResponse {
    pub flashcard_id: u64,
    pub rating: ReviewRating,
    pub ease_factor: f64,
    pub interval_days: i32,
    pub repetitions: i32,
    pub next_review_at: laravel::time::Timestamp,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut flashcard: Flashcard,
    Valid(input): Valid<StoreReviewInput>,
) -> laravel::Result<Json<ReviewResponse>> {
    let deck = Deck::find_or_fail(flashcard.deck_id).await?;
    user.authorize(DeckPolicy::view, &deck).await?;

    let now = laravel::now();
    let prev_ef = flashcard.ease_factor;
    let prev_interval = flashcard.interval_days;

    let scheduled = SpacedRepetitionService::review(
        CardScheduleState {
            ease_factor: flashcard.ease_factor,
            interval_days: flashcard.interval_days,
            repetitions: flashcard.repetitions,
        },
        input.rating,
        now.clone(),
    );

    db::transaction(async |_| {
        update!(flashcard {
            ease_factor: scheduled.ease_factor,
            interval_days: scheduled.interval_days,
            repetitions: scheduled.repetitions,
            next_review_at: scheduled.next_review_at,
            last_reviewed_at: Some(now.timestamp()),
        })
        .await?;

        create!(ReviewLog {
            user: &user,
            deck: &deck,
            flashcard: &flashcard,
            rating: input.rating,
            rating_score: input.rating.score(),
            previous_ease_factor: prev_ef,
            new_ease_factor: scheduled.ease_factor,
            previous_interval_days: prev_interval,
            new_interval_days: scheduled.interval_days,
            reviewed_at: now.timestamp(),
        })
        .await?;

        Ok(())
    })
    .await?;

    Ok(Json(ReviewResponse {
        flashcard_id: flashcard.id,
        rating: input.rating,
        ease_factor: scheduled.ease_factor,
        interval_days: scheduled.interval_days,
        repetitions: scheduled.repetitions,
        next_review_at: scheduled.next_review_at,
    }))
}
