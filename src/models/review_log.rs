use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Deck, Flashcard, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ReviewRating {
    Again,
    Hard,
    Good,
    Easy,
}

impl ReviewRating {
    pub fn score(self) -> i16 {
        match self {
            Self::Again => 1,
            Self::Hard => 2,
            Self::Good => 3,
            Self::Easy => 4,
        }
    }

    pub fn sm2_quality(self) -> u8 {
        match self {
            Self::Again => 1,
            Self::Hard => 3,
            Self::Good => 4,
            Self::Easy => 5,
        }
    }
}

#[model]
pub struct ReviewLog {
    pub id: u64,
    pub user_id: u64,
    pub deck_id: u64,
    pub flashcard_id: u64,
    pub rating: ReviewRating,
    pub rating_score: i16,
    pub previous_ease_factor: f64,
    pub new_ease_factor: f64,
    pub previous_interval_days: i32,
    pub new_interval_days: i32,
    pub reviewed_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub deck: BelongsTo<Deck>,
    #[belongs_to]
    pub flashcard: BelongsTo<Flashcard>,
}
