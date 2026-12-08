use laravel::http::Download;
use laravel::prelude::*;

use crate::models::{Deck, DeckPolicy, Flashcard, QuizQuestion, User};
use crate::services::card_json;

pub async fn show(Authenticated(user): Authenticated<User>, deck: Deck) -> laravel::Result<Download> {
    user.authorize(DeckPolicy::view, &deck).await?;

    let (flashcards, quiz_questions) = tokio::try_join!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(deck.id))
            .order_by(Flashcard::source_chunk_index.asc())
            .order_by(Flashcard::id.asc())
            .get(),
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(deck.id))
            .order_by(QuizQuestion::source_chunk_index.asc())
            .order_by(QuizQuestion::id.asc())
            .get(),
    )?;

    let json = card_json::serialize_deck_cards(&deck, &flashcards, &quiz_questions, laravel::now().timestamp())?;
    let filename = card_json::export_filename(&deck.title);

    Ok(Download::new(filename, json))
}
