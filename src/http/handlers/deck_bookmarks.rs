use laravel::model::create;
use laravel::prelude::*;
use serde::Serialize;

use crate::models::{Deck, DeckBookmark, DeckPolicy, User};

#[derive(Serialize)]
pub struct DeckBookmarkResponse {
    pub deck_id: u64,
    pub bookmarked: bool,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
) -> laravel::Result<Json<DeckBookmarkResponse>> {
    user.authorize(DeckPolicy::view, &deck).await?;

    if !deck.is_public {
        return Err(laravel::abort_with(403, "Only public decks can be bookmarked."));
    }

    DeckBookmark::first_or_create(
        DeckBookmark::user_id.eq(user.id) & DeckBookmark::deck_id.eq(deck.id),
        create!(DeckBookmark {
            user: &user,
            deck: &deck,
        }),
    )
    .await?;

    Ok(Json(DeckBookmarkResponse {
        deck_id: deck.id,
        bookmarked: true,
    }))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
) -> laravel::Result<Json<DeckBookmarkResponse>> {
    user.authorize(DeckPolicy::view, &deck).await?;

    DeckBookmark::query()
        .filter(DeckBookmark::user_id.eq(user.id) & DeckBookmark::deck_id.eq(deck.id))
        .delete()
        .await?;

    Ok(Json(DeckBookmarkResponse {
        deck_id: deck.id,
        bookmarked: false,
    }))
}
