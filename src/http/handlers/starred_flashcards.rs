use laravel::model::create;
use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::shared_decks;
use crate::models::{Deck, DeckPolicy, Flashcard, StarredFlashcard, User};

#[derive(Serialize)]
pub struct StarredFlashcardResponse {
    pub flashcard_id: u64,
    pub starred: bool,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    flashcard: Flashcard,
    session: Session,
) -> laravel::Result<Json<StarredFlashcardResponse>> {
    let deck = Deck::find_or_fail(flashcard.deck_id).await?;
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    StarredFlashcard::first_or_create(
        StarredFlashcard::user_id.eq(user.id) & StarredFlashcard::flashcard_id.eq(flashcard.id),
        create!(StarredFlashcard {
            user: &user,
            flashcard: &flashcard,
        }),
    )
    .await?;

    Ok(Json(StarredFlashcardResponse {
        flashcard_id: flashcard.id,
        starred: true,
    }))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    flashcard: Flashcard,
    session: Session,
) -> laravel::Result<Json<StarredFlashcardResponse>> {
    let deck = Deck::find_or_fail(flashcard.deck_id).await?;
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    StarredFlashcard::query()
        .filter(StarredFlashcard::user_id.eq(user.id) & StarredFlashcard::flashcard_id.eq(flashcard.id))
        .delete()
        .await?;

    Ok(Json(StarredFlashcardResponse {
        flashcard_id: flashcard.id,
        starred: false,
    }))
}
