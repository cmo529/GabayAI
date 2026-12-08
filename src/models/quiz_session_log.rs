use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Deck, User};

#[model]
pub struct QuizSessionLog {
    pub id: u64,
    pub user_id: u64,
    pub deck_id: u64,
    pub total_questions: i32,
    pub correct_count: i32,
    pub wrong_count: i32,
    pub score_percent: i16,
    pub completed_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub deck: BelongsTo<Deck>,
}
