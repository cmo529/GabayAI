use laravel::broadcast::Channels;
use laravel::prelude::*;

use crate::models::{Deck, User};

pub fn routes(channel: &mut Channels) {
    channel.private("decks.{deck}", authorize_deck);
    channel.private("users.{user_id}.decks", authorize_user);
    channel.private("users.{user_id}.notifications", authorize_user);
}

async fn authorize_deck(deck: Deck, Authenticated(user): Authenticated<User>) -> bool {
    deck.is_public || deck.user_id == user.id
}

async fn authorize_user(Params(user_id): Params<u64>, Authenticated(user): Authenticated<User>) -> bool {
    user_id == user.id
}
