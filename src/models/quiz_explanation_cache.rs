use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{AiProvider, QuizQuestion, User};

#[model(table = "quiz_explanation_caches")]
pub struct QuizExplanationCache {
    pub id: u64,
    pub user_id: u64,
    pub quiz_question_id: u64,
    pub answer_signature: String,
    pub explanation: String,
    pub ai_provider: AiProvider,
    pub model_name: String,
    #[default]
    pub prompt_tokens: i32,
    #[default]
    pub output_tokens: i32,
    #[default]
    pub hit_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub quiz_question: BelongsTo<QuizQuestion>,
}
