use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::shared_decks;
use crate::models::{Deck, DeckPolicy, Flashcard, FlashcardProgress, ReviewLog, ReviewRating, User};
use crate::services::spaced_repetition::{DEFAULT_EASE_FACTOR, FsrsCardState, SpacedRepetitionService};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreReviewInput {
    pub rating: ReviewRating,
}

#[derive(Serialize)]
pub struct PreviousCardState {
    pub ease_factor: f64,
    pub interval_days: i32,
    pub repetitions: i32,
    pub fsrs_stability: f64,
    pub fsrs_difficulty: f64,
    pub fsrs_lapses: i32,
    pub next_review_at: laravel::time::Timestamp,
    pub last_reviewed_at: Option<laravel::time::Timestamp>,
    pub had_progress: bool,
}

#[derive(Serialize)]
pub struct ReviewResponse {
    pub review_log_id: u64,
    pub flashcard_id: u64,
    pub rating: ReviewRating,
    pub ease_factor: f64,
    pub interval_days: i32,
    pub repetitions: i32,
    pub fsrs_stability: f64,
    pub fsrs_difficulty: f64,
    pub fsrs_lapses: i32,
    pub next_review_at: laravel::time::Timestamp,
    pub previous_state: PreviousCardState,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut flashcard: Flashcard,
    session: Session,
    Valid(input): Valid<StoreReviewInput>,
) -> laravel::Result<Json<ReviewResponse>> {
    let deck = Deck::find_or_fail(flashcard.deck_id).await?;
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    let existing_progress = FlashcardProgress::first_where(
        FlashcardProgress::user_id.eq(user.id) & FlashcardProgress::flashcard_id.eq(flashcard.id),
    )
    .await?;

    let now = laravel::now();
    let now_ts = now.timestamp();
    let is_owner = user.id == deck.user_id;
    let had_progress = existing_progress.is_some();
    let (
        prev_ef,
        prev_interval,
        prev_repetitions,
        prev_stability,
        prev_difficulty,
        prev_lapses,
        prev_next_review_at,
        prev_last_reviewed_at,
    ) = if let Some(progress) = existing_progress {
        (
            progress.ease_factor,
            progress.interval_days,
            progress.repetitions,
            progress.fsrs_stability,
            progress.fsrs_difficulty,
            progress.fsrs_lapses,
            progress.next_review_at,
            progress.last_reviewed_at,
        )
    } else if is_owner {
        (
            flashcard.ease_factor,
            flashcard.interval_days,
            flashcard.repetitions,
            flashcard.fsrs_stability,
            flashcard.fsrs_difficulty,
            flashcard.fsrs_lapses,
            flashcard.next_review_at,
            flashcard.last_reviewed_at,
        )
    } else {
        (DEFAULT_EASE_FACTOR, 0, 0, 0.0, 0.0, 0, now_ts, None)
    };

    let scheduled = SpacedRepetitionService::review_with_scheduler(
        FsrsCardState {
            ease_factor: prev_ef,
            interval_days: prev_interval,
            repetitions: prev_repetitions,
            fsrs_stability: prev_stability,
            fsrs_difficulty: prev_difficulty,
            fsrs_lapses: prev_lapses,
            last_reviewed_at: prev_last_reviewed_at,
        },
        input.rating,
        user.scheduler,
        now,
    );

    let review_log = db::transaction(async |_| {
        if let Some(mut progress) = FlashcardProgress::first_where(
            FlashcardProgress::user_id.eq(user.id) & FlashcardProgress::flashcard_id.eq(flashcard.id),
        )
        .await?
        {
            update!(progress {
                ease_factor: scheduled.ease_factor,
                interval_days: scheduled.interval_days,
                repetitions: scheduled.repetitions,
                fsrs_stability: scheduled.fsrs_stability,
                fsrs_difficulty: scheduled.fsrs_difficulty,
                fsrs_lapses: scheduled.fsrs_lapses,
                next_review_at: scheduled.next_review_at,
                last_reviewed_at: Some(now_ts),
            })
            .await?;
        } else {
            create!(FlashcardProgress {
                user_id: user.id,
                deck_id: deck.id,
                flashcard_id: flashcard.id,
                ease_factor: scheduled.ease_factor,
                interval_days: scheduled.interval_days,
                repetitions: scheduled.repetitions,
                fsrs_stability: scheduled.fsrs_stability,
                fsrs_difficulty: scheduled.fsrs_difficulty,
                fsrs_lapses: scheduled.fsrs_lapses,
                next_review_at: scheduled.next_review_at,
                last_reviewed_at: Some(now_ts),
            })
            .await?;
        }

        if is_owner {
            update!(flashcard {
                ease_factor: scheduled.ease_factor,
                interval_days: scheduled.interval_days,
                repetitions: scheduled.repetitions,
                fsrs_stability: scheduled.fsrs_stability,
                fsrs_difficulty: scheduled.fsrs_difficulty,
                fsrs_lapses: scheduled.fsrs_lapses,
                next_review_at: scheduled.next_review_at,
                last_reviewed_at: Some(now_ts),
            })
            .await?;
        }

        let log = create!(ReviewLog {
            user: &user,
            deck: &deck,
            flashcard: &flashcard,
            rating: input.rating,
            rating_score: input.rating.score(),
            previous_ease_factor: prev_ef,
            new_ease_factor: scheduled.ease_factor,
            previous_interval_days: prev_interval,
            new_interval_days: scheduled.interval_days,
            reviewed_at: now_ts,
        })
        .await?;

        Ok::<ReviewLog, laravel::Error>(log)
    })
    .await?;

    Ok(Json(ReviewResponse {
        review_log_id: review_log.id,
        flashcard_id: flashcard.id,
        rating: input.rating,
        ease_factor: scheduled.ease_factor,
        interval_days: scheduled.interval_days,
        repetitions: scheduled.repetitions,
        fsrs_stability: scheduled.fsrs_stability,
        fsrs_difficulty: scheduled.fsrs_difficulty,
        fsrs_lapses: scheduled.fsrs_lapses,
        next_review_at: scheduled.next_review_at,
        previous_state: PreviousCardState {
            ease_factor: prev_ef,
            interval_days: prev_interval,
            repetitions: prev_repetitions,
            fsrs_stability: prev_stability,
            fsrs_difficulty: prev_difficulty,
            fsrs_lapses: prev_lapses,
            next_review_at: prev_next_review_at,
            last_reviewed_at: prev_last_reviewed_at,
            had_progress,
        },
    }))
}
