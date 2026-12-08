use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::{Deck, DeckPolicy, Flashcard, User};

#[laravel::query]
pub struct StudyQuery {
    #[default = false]
    pub all: bool,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
    Query(query): Query<StudyQuery>,
) -> laravel::Result<Page> {
    user.authorize(DeckPolicy::view, &deck).await?;

    let now = laravel::now().timestamp();

    let mut cards_query = Flashcard::query().filter(Flashcard::deck_id.eq(deck.id));
    if !query.all {
        cards_query = cards_query.filter(Flashcard::next_review_at.le(now));
    }

    let (cards, total_cards) = tokio::try_join!(
        cards_query
            .order_by(Flashcard::next_review_at.asc())
            .order_by(Flashcard::id.asc())
            .get(),
        Flashcard::query().filter(Flashcard::deck_id.eq(deck.id)).count(),
    )?;

    Ok(inertia::render(
        "Study/Show",
        props! {
            deck,
            cards,
            total_cards,
            practice_all => query.all,
        },
    ))
}
