use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::models::{Deck, DeckPolicy, User};

pub async fn store(Authenticated(user): Authenticated<User>, mut deck: Deck) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    if deck.archived_at.is_none() {
        update!(deck {
            archived_at: Some(laravel::now().timestamp()),
        })
        .await?;
    }

    inertia::flash("toast", "Deck archived.")?;

    Ok(Redirect::back())
}

pub async fn destroy(Authenticated(user): Authenticated<User>, mut deck: Deck) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    if deck.archived_at.is_some() {
        update!(deck {
            archived_at: None::<Timestamp>,
        })
        .await?;
    }

    inertia::flash("toast", "Deck restored from archive.")?;

    Ok(Redirect::back())
}
