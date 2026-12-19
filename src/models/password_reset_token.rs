use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::User;
use crate::services::ai::sha256_hex;

#[model(table = "password_reset_tokens")]
pub struct PasswordResetToken {
    pub id: u64,
    pub user_id: u64,
    pub created_by_user_id: Option<u64>,
    #[serde(skip)]
    pub token_hash: String,
    pub expires_at: Timestamp,
    pub used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl PasswordResetToken {
    pub fn hash_token(raw: &str) -> String {
        sha256_hex(raw.trim().as_bytes())
    }

    pub fn is_usable(&self, now: Timestamp) -> bool {
        self.used_at.is_none() && self.expires_at > now
    }
}
