use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::http::handlers::decks;
use crate::models::{Deck, DeckPolicy, DeckStatus, User};
use crate::workflows::GenerateStudyDeck;

pub async fn store(Authenticated(user): Authenticated<User>, mut deck: Deck) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    if deck.status != DeckStatus::Failed {
        inertia::flash("toast", "This deck is not in a failed state.")?;
        return Ok(redirect!(decks::show, &deck));
    }

    update!(deck {
        status: DeckStatus::Pending,
        error_message: None::<String>,
    })
    .await?;

    let started = match (GenerateStudyDeck {
        deck_id: deck.id,
        user_id: user.id,
    })
    .start()
    .unique(format!("decks.{}.generate", deck.id))
    .await
    {
        Ok(started) => started,
        Err(err) => {
            let message: String = err.to_string().chars().take(500).collect();
            let _ = update!(deck {
                status: DeckStatus::Failed,
                error_message: Some(message),
            })
            .await;
            return Err(err);
        }
    };

    update!(deck {
        workflow_run_id: Some(started.id()),
    })
    .await?;

    inertia::flash("toast", "Retrying study deck generation...")?;

    Ok(redirect!(decks::show, &deck))
}
