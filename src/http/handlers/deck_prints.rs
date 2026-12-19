use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::http::handlers::decks::DeckAuthor;
use crate::http::handlers::shared_decks;
use crate::models::{Deck, DeckPolicy, Flashcard, QuizQuestion, User, UserRole};

pub async fn show(Authenticated(user): Authenticated<User>, mut deck: Deck, session: Session) -> laravel::Result<Page> {
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;
    deck.load((Deck::tag, Deck::tags, Deck::user)).await?;

    let author = deck
        .user
        .try_loaded()
        .map(|owner| DeckAuthor {
            id: owner.id,
            name: owner.name.clone(),
            role: owner.role,
        })
        .unwrap_or_else(|| DeckAuthor {
            id: deck.user_id,
            name: String::from("Unknown"),
            role: UserRole::User,
        });

    let deck_tags = deck.resolved_tags();
    let deck_id = deck.id;

    let (flashcards, quiz_questions) = tokio::try_join!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(deck_id))
            .order_by(Flashcard::source_chunk_index.asc())
            .order_by(Flashcard::id.asc())
            .get(),
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(deck_id))
            .order_by(QuizQuestion::source_chunk_index.asc())
            .order_by(QuizQuestion::id.asc())
            .get(),
    )?;

    let generated_at = laravel::now().timestamp();

    Ok(inertia::render(
        "Decks/Print",
        props! {
            deck,
            author,
            deck_tags,
            flashcards,
            quiz_questions,
            generated_at,
        },
    ))
}
