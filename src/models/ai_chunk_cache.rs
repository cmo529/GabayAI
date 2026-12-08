use laravel::db;
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{AiProvider, GenerationMode, User};
use crate::services::ai::GeneratedChunkMaterial;

#[model(table = "ai_chunk_caches")]
pub struct AiChunkCache {
    pub id: u64,
    pub user_id: u64,
    pub content_hash: String,
    pub ai_provider: AiProvider,
    pub model_name: String,
    pub generation_mode: GenerationMode,
    pub payload: db::Json<GeneratedChunkMaterial>,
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
}
