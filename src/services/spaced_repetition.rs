use laravel::prelude::*;
use laravel::time::{Timestamp, ZonedDateTime};

use crate::models::{ReviewRating, SchedulerAlgorithm};

pub const DEFAULT_EASE_FACTOR: f64 = 2.5;
pub const MIN_EASE_FACTOR: f64 = 1.3;
pub const AGAIN_REQUEUE_MINUTES: i64 = 10;
pub const MAX_INTERVAL_DAYS: i32 = 36_500;

const FSRS_W: [f64; 17] = [
    0.4072, 1.1829, 3.1262, 15.4722, 7.2102, 0.5316, 1.0651, 0.0234, 1.616, 0.1544, 1.0824, 1.9813, 0.0953, 0.2975,
    2.2042, 0.2407, 2.9466,
];
const FSRS_FACTOR: f64 = 19.0 / 81.0;
const FSRS_DECAY: f64 = -0.5;
const FSRS_REQUEST_RETENTION: f64 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardScheduleState {
    pub ease_factor: f64,
    pub interval_days: i32,
    pub repetitions: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CardScheduleResult {
    pub ease_factor: f64,
    pub interval_days: i32,
    pub repetitions: i32,
    pub next_review_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FsrsCardState {
    pub ease_factor: f64,
    pub interval_days: i32,
    pub repetitions: i32,
    pub fsrs_stability: f64,
    pub fsrs_difficulty: f64,
    pub fsrs_lapses: i32,
    pub last_reviewed_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnifiedScheduleResult {
    pub ease_factor: f64,
    pub interval_days: i32,
    pub repetitions: i32,
    pub fsrs_stability: f64,
    pub fsrs_difficulty: f64,
    pub fsrs_lapses: i32,
    pub next_review_at: Timestamp,
}

pub struct SpacedRepetitionService;

impl SpacedRepetitionService {
    pub fn review_with_scheduler(
        state: FsrsCardState,
        rating: ReviewRating,
        scheduler: SchedulerAlgorithm,
        now: ZonedDateTime,
    ) -> UnifiedScheduleResult {
        match scheduler {
            SchedulerAlgorithm::Sm2 => {
                let res = Self::review(
                    CardScheduleState {
                        ease_factor: state.ease_factor,
                        interval_days: state.interval_days,
                        repetitions: state.repetitions,
                    },
                    rating,
                    now,
                );
                UnifiedScheduleResult {
                    ease_factor: res.ease_factor,
                    interval_days: res.interval_days,
                    repetitions: res.repetitions,
                    fsrs_stability: state.fsrs_stability,
                    fsrs_difficulty: state.fsrs_difficulty,
                    fsrs_lapses: state.fsrs_lapses,
                    next_review_at: res.next_review_at,
                }
            }
            SchedulerAlgorithm::Fsrs => Self::review_fsrs(state, rating, now),
        }
    }

    fn review_fsrs(state: FsrsCardState, rating: ReviewRating, now: ZonedDateTime) -> UnifiedScheduleResult {
        let g = fsrs_grade(rating);
        let base_ef = if state.ease_factor.is_finite() {
            state.ease_factor.max(MIN_EASE_FACTOR)
        } else {
            DEFAULT_EASE_FACTOR
        };

        let is_brand_new = state.fsrs_stability <= 0.0
            && state.fsrs_difficulty <= 0.0
            && state.interval_days == 0
            && state.repetitions == 0;

        if is_brand_new {
            let s_init = FSRS_W[rating_index(rating)].max(0.1);
            let d_init = (FSRS_W[4] - (FSRS_W[5] * (g - 1.0)).exp() + 1.0).clamp(1.0, 10.0);

            let (interval_days, repetitions, fsrs_lapses, next_review_at) = if rating == ReviewRating::Again {
                (
                    0,
                    0,
                    state.fsrs_lapses.saturating_add(1),
                    now.plus(AGAIN_REQUEUE_MINUTES.minutes()).timestamp(),
                )
            } else {
                let ivl = fsrs_next_interval(s_init);
                (ivl, 1, state.fsrs_lapses, now.plus(i64::from(ivl).days()).timestamp())
            };

            return UnifiedScheduleResult {
                ease_factor: base_ef,
                interval_days,
                repetitions,
                fsrs_stability: round_two(s_init),
                fsrs_difficulty: round_two(d_init),
                fsrs_lapses,
                next_review_at,
            };
        }

        // Bootstrap FSRS parameters smoothly if the card was previously scheduled under SM-2.
        let (s_prev, d_prev) = if state.fsrs_stability > 0.0 {
            (
                state.fsrs_stability.max(0.1),
                if state.fsrs_difficulty > 0.0 {
                    state.fsrs_difficulty.clamp(1.0, 10.0)
                } else {
                    (11.0 - (base_ef - 1.3) * 3.0).clamp(1.0, 10.0)
                },
            )
        } else {
            let s = f64::from(state.interval_days.max(1));
            let d = (11.0 - (base_ef - 1.3) * 3.0).clamp(1.0, 10.0);
            (s, d)
        };

        let elapsed_days = match state.last_reviewed_at {
            Some(last) => ((now.timestamp().as_second() - last.as_second()) as f64 / 86_400.0).max(0.0),
            None => f64::from(state.interval_days.max(0)),
        };

        let d0_easy = FSRS_W[4] - (FSRS_W[5] * 3.0).exp() + 1.0;
        let next_d_raw = d_prev - FSRS_W[6] * (g - 3.0);
        let d_next = (FSRS_W[7] * d0_easy + (1.0 - FSRS_W[7]) * next_d_raw).clamp(1.0, 10.0);

        let s_next = if elapsed_days < 1.0 {
            (s_prev * (0.4 * (g - 2.5)).exp()).max(0.1)
        } else {
            let r = (1.0 + FSRS_FACTOR * elapsed_days / s_prev).powf(FSRS_DECAY);
            if rating == ReviewRating::Again {
                let s_fail = FSRS_W[11]
                    * d_next.powf(-FSRS_W[12])
                    * ((s_prev + 1.0).powf(FSRS_W[13]) - 1.0)
                    * ((1.0 - r) * FSRS_W[14]).exp();
                s_fail.clamp(0.1, s_prev)
            } else {
                let hard_penalty = if rating == ReviewRating::Hard { FSRS_W[15] } else { 1.0 };
                let easy_bonus = if rating == ReviewRating::Easy { FSRS_W[16] } else { 1.0 };
                let s_recall = s_prev
                    * (1.0
                        + FSRS_W[8].exp()
                            * (11.0 - d_next)
                            * s_prev.powf(-FSRS_W[9])
                            * ((FSRS_W[10] * (1.0 - r)).exp() - 1.0)
                            * hard_penalty
                            * easy_bonus);
                s_recall.max(s_prev + 0.1)
            }
        };

        let (interval_days, repetitions, fsrs_lapses, next_review_at) = if rating == ReviewRating::Again {
            (
                0,
                0,
                state.fsrs_lapses.saturating_add(1),
                now.plus(AGAIN_REQUEUE_MINUTES.minutes()).timestamp(),
            )
        } else {
            let ivl = fsrs_next_interval(s_next);
            (
                ivl,
                state.repetitions.saturating_add(1),
                state.fsrs_lapses,
                now.plus(i64::from(ivl).days()).timestamp(),
            )
        };

        UnifiedScheduleResult {
            ease_factor: base_ef,
            interval_days,
            repetitions,
            fsrs_stability: round_two(s_next),
            fsrs_difficulty: round_two(d_next),
            fsrs_lapses,
            next_review_at,
        }
    }

    pub fn review(current: CardScheduleState, rating: ReviewRating, now: ZonedDateTime) -> CardScheduleResult {
        let q = f64::from(rating.sm2_quality());
        let base_ef = if current.ease_factor.is_finite() {
            current.ease_factor.max(MIN_EASE_FACTOR)
        } else {
            DEFAULT_EASE_FACTOR
        };

        let delta = 0.1 - (5.0 - q) * (0.08 + (5.0 - q) * 0.02);
        let new_ef = ((base_ef + delta).max(MIN_EASE_FACTOR) * 100.0).round() / 100.0;

        match rating {
            ReviewRating::Again => CardScheduleResult {
                ease_factor: new_ef,
                interval_days: 0,
                repetitions: 0,
                next_review_at: now.plus(AGAIN_REQUEUE_MINUTES.minutes()).timestamp(),
            },
            ReviewRating::Hard => {
                let base_interval = current.interval_days.clamp(1, MAX_INTERVAL_DAYS);
                let next_interval = match current.repetitions {
                    0 => 1,
                    1 => 3,
                    _ => {
                        let scaled = (f64::from(base_interval) * 1.2).round() as i64;
                        scaled
                            .max(i64::from(base_interval) + 1)
                            .min(i64::from(MAX_INTERVAL_DAYS)) as i32
                    }
                };

                CardScheduleResult {
                    ease_factor: new_ef,
                    interval_days: next_interval,
                    repetitions: current.repetitions.saturating_add(1),
                    next_review_at: now.plus(i64::from(next_interval).days()).timestamp(),
                }
            }
            ReviewRating::Good => {
                let base_interval = current.interval_days.clamp(1, MAX_INTERVAL_DAYS);
                let next_interval = match current.repetitions {
                    0 => 1,
                    1 => 6,
                    _ => ((f64::from(base_interval) * new_ef).round() as i64).clamp(1, i64::from(MAX_INTERVAL_DAYS))
                        as i32,
                };

                CardScheduleResult {
                    ease_factor: new_ef,
                    interval_days: next_interval,
                    repetitions: current.repetitions.saturating_add(1),
                    next_review_at: now.plus(i64::from(next_interval).days()).timestamp(),
                }
            }
            ReviewRating::Easy => {
                let base_interval = current.interval_days.clamp(1, MAX_INTERVAL_DAYS);
                let next_interval = match current.repetitions {
                    0 => 4,
                    1 => 10,
                    _ => ((f64::from(base_interval) * new_ef * 1.3).round() as i64)
                        .clamp(4, i64::from(MAX_INTERVAL_DAYS)) as i32,
                };

                CardScheduleResult {
                    ease_factor: new_ef,
                    interval_days: next_interval,
                    repetitions: current.repetitions.saturating_add(1),
                    next_review_at: now.plus(i64::from(next_interval).days()).timestamp(),
                }
            }
        }
    }
}

fn rating_index(rating: ReviewRating) -> usize {
    match rating {
        ReviewRating::Again => 0,
        ReviewRating::Hard => 1,
        ReviewRating::Good => 2,
        ReviewRating::Easy => 3,
    }
}

fn fsrs_grade(rating: ReviewRating) -> f64 {
    match rating {
        ReviewRating::Again => 1.0,
        ReviewRating::Hard => 2.0,
        ReviewRating::Good => 3.0,
        ReviewRating::Easy => 4.0,
    }
}

fn fsrs_next_interval(stability: f64) -> i32 {
    let raw = (stability / FSRS_FACTOR) * (FSRS_REQUEST_RETENTION.powf(1.0 / FSRS_DECAY) - 1.0);
    (raw.round() as i64).clamp(1, i64::from(MAX_INTERVAL_DAYS)) as i32
}

fn round_two(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}
