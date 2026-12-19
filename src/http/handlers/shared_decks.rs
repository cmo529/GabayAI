use std::collections::HashMap;

use laravel::prelude::*;

use crate::http::handlers::decks;
use crate::models::{Deck, User};

const SHARED_DECK_TOKENS_KEY: &str = "shared_deck_tokens";
const MAX_STORED_SHARE_TOKENS: usize = 50;

pub fn token_for_deck(session: &Session, deck_id: u64) -> Option<String> {
    let map: HashMap<String, String> = session.get(SHARED_DECK_TOKENS_KEY)?;
    map.get(&deck_id.to_string()).cloned()
}

pub fn grant_deck_token(session: &Session, deck_id: u64, token: &str) {
    let mut map: HashMap<String, String> = session.get(SHARED_DECK_TOKENS_KEY).unwrap_or_default();
    let key = deck_id.to_string();
    if !map.contains_key(&key)
        && map.len() >= MAX_STORED_SHARE_TOKENS
        && let Some(oldest_key) = map.keys().next().cloned()
    {
        map.remove(&oldest_key);
    }
    map.insert(key, token.to_owned());
    session.put(SHARED_DECK_TOKENS_KEY, map);
}

pub async fn show(
    Authenticated(_user): Authenticated<User>,
    Params(token): Params<String>,
    session: Session,
) -> laravel::Result<Redirect> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(laravel::abort(404));
    }

    let Some(deck) = Deck::first_where(Deck::share_token.eq(trimmed)).await? else {
        return Err(laravel::abort(404));
    };

    grant_deck_token(&session, deck.id, trimmed);

    Ok(redirect!(decks::show, &deck))
}
