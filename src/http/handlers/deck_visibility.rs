use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::{Deck, DeckPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateDeckVisibilityInput {
    pub is_public: bool,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut deck: Deck,
    Valid(input): Valid<UpdateDeckVisibilityInput>,
) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    update!(deck {
        is_public: input.is_public,
    })
    .await?;

    let message = if input.is_public {
        "Deck is now Public and available to everyone."
    } else {
        "Deck is now Private."
    };
    inertia::flash("toast", message)?;

    Ok(Redirect::back())
}
