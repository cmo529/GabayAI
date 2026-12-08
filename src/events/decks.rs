use laravel::event::Event;
use serde::{Deserialize, Serialize};

use crate::models::DeckStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckNoticeLevel {
    Warning,
    Error,
}

#[derive(Event)]
#[event(broadcast(private = "decks.{deck_id}", private = "users.{user_id}.decks", immediately,))]
pub struct DeckGenerationProgressed {
    pub deck_id: u64,
    pub user_id: u64,
    pub status: DeckStatus,
    pub completed_chunks: i32,
    pub total_chunks: i32,
}

#[derive(Event)]
#[event(broadcast(private = "decks.{deck_id}", private = "users.{user_id}.notifications", immediately,))]
pub struct DeckGenerationNotified {
    pub deck_id: u64,
    pub user_id: u64,
    pub deck_title: String,
    pub level: DeckNoticeLevel,
    pub code: String,
    pub title: String,
    pub message: String,
    pub retrying: bool,
}
