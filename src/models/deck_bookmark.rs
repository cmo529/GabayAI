use std::collections::HashSet;

use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Deck, User};

#[model(table = "deck_bookmarks")]
pub struct DeckBookmark {
    pub id: u64,
    pub user_id: u64,
    pub deck_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub deck: BelongsTo<Deck>,
}

impl DeckBookmark {
    pub async fn bookmarked_ids_for_user(user_id: u64, deck_ids: &[u64]) -> laravel::Result<HashSet<u64>> {
        if deck_ids.is_empty() {
            return Ok(HashSet::new());
        }

        let ids: Vec<u64> = Self::query()
            .filter(Self::user_id.eq(user_id) & Self::deck_id.is_in(deck_ids))
            .pluck(Self::deck_id)
            .await?;

        Ok(ids.into_iter().collect())
    }
}
