use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str as laravel_str;

use crate::models::{Deck, DeckPolicy, User};

pub async fn store(Authenticated(user): Authenticated<User>, mut deck: Deck) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    let token = laravel_str::random(32);
    update!(deck {
        share_token: Some(token),
    })
    .await?;

    inertia::flash("toast", "Unlisted share link created.")?;

    Ok(Redirect::back())
}

pub async fn destroy(Authenticated(user): Authenticated<User>, mut deck: Deck) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    update!(deck {
        share_token: None::<String>,
    })
    .await?;

    inertia::flash("toast", "Unlisted share link revoked.")?;

    Ok(Redirect::back())
}
