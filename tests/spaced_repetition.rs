use app::models::ReviewRating;
use app::services::spaced_repetition::{
    CardScheduleState, DEFAULT_EASE_FACTOR, MAX_INTERVAL_DAYS, MIN_EASE_FACTOR, SpacedRepetitionService,
};
use laravel::prelude::*;
use laravel::time::ZonedDateTime;

fn fixed_now() -> ZonedDateTime {
    "2026-12-06T08:00:00Z[UTC]".parse().expect("valid fixed UTC timestamp")
}

#[test]
fn good_rating_follows_sm2_progression() {
    let now = fixed_now();
    let initial = CardScheduleState {
        ease_factor: DEFAULT_EASE_FACTOR,
        interval_days: 0,
        repetitions: 0,
    };

    let first = SpacedRepetitionService::review(initial, ReviewRating::Good, now.clone());
    assert_eq!(first.repetitions, 1);
    assert_eq!(first.interval_days, 1);
    assert_eq!(first.ease_factor, 2.5);
    assert_eq!(first.next_review_at, now.plus(1.days()).timestamp());

    let second = SpacedRepetitionService::review(
        CardScheduleState {
            ease_factor: first.ease_factor,
            interval_days: first.interval_days,
            repetitions: first.repetitions,
        },
        ReviewRating::Good,
        now.clone(),
    );
    assert_eq!(second.repetitions, 2);
    assert_eq!(second.interval_days, 6);

    let third = SpacedRepetitionService::review(
        CardScheduleState {
            ease_factor: second.ease_factor,
            interval_days: second.interval_days,
            repetitions: second.repetitions,
        },
        ReviewRating::Good,
        now,
    );
    assert_eq!(third.repetitions, 3);
    assert_eq!(third.interval_days, 15);
}

#[test]
fn again_rating_resets_repetitions_and_requeues_in_ten_minutes() {
    let now = fixed_now();
    let mature = CardScheduleState {
        ease_factor: 2.3,
        interval_days: 14,
        repetitions: 4,
    };

    let result = SpacedRepetitionService::review(mature, ReviewRating::Again, now.clone());
    assert_eq!(result.repetitions, 0);
    assert_eq!(result.interval_days, 0);
    assert!(result.ease_factor < 2.3);
    assert!(result.ease_factor >= MIN_EASE_FACTOR);
    assert_eq!(result.next_review_at, now.plus(10.minutes()).timestamp());
}

#[test]
fn ease_factor_never_drops_below_floor() {
    let now = fixed_now();
    let mut state = CardScheduleState {
        ease_factor: 1.35,
        interval_days: 1,
        repetitions: 1,
    };

    for _ in 0..5 {
        let next = SpacedRepetitionService::review(state, ReviewRating::Again, now.clone());
        assert!(next.ease_factor >= MIN_EASE_FACTOR);
        state = CardScheduleState {
            ease_factor: next.ease_factor,
            interval_days: next.interval_days,
            repetitions: next.repetitions,
        };
    }

    assert_eq!(state.ease_factor, MIN_EASE_FACTOR);
}

#[test]
fn hard_and_easy_scale_intervals_distinctly() {
    let now = fixed_now();
    let mature = CardScheduleState {
        ease_factor: 2.5,
        interval_days: 10,
        repetitions: 3,
    };

    let hard = SpacedRepetitionService::review(mature, ReviewRating::Hard, now.clone());
    let easy = SpacedRepetitionService::review(mature, ReviewRating::Easy, now);

    assert!(hard.interval_days < easy.interval_days);
    assert!(hard.ease_factor < 2.5);
    assert!(easy.ease_factor > 2.5);
}

#[test]
fn repeated_easy_reviews_clamp_interval_without_overflow() {
    let now = fixed_now();
    let mut state = CardScheduleState {
        ease_factor: 3.0,
        interval_days: 30_000,
        repetitions: 10,
    };

    for _ in 0..5 {
        let next = SpacedRepetitionService::review(state, ReviewRating::Easy, now.clone());
        assert_eq!(next.interval_days, MAX_INTERVAL_DAYS);
        state = CardScheduleState {
            ease_factor: next.ease_factor,
            interval_days: next.interval_days,
            repetitions: next.repetitions,
        };
    }
}
