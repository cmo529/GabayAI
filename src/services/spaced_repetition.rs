use laravel::prelude::*;
use laravel::time::{Timestamp, ZonedDateTime};

use crate::models::ReviewRating;

pub const DEFAULT_EASE_FACTOR: f64 = 2.5;
pub const MIN_EASE_FACTOR: f64 = 1.3;
pub const AGAIN_REQUEUE_MINUTES: i64 = 10;
pub const MAX_INTERVAL_DAYS: i32 = 36_500;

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

pub struct SpacedRepetitionService;

impl SpacedRepetitionService {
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
