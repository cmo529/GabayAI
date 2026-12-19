use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;

use crate::http::handlers::decks;
use crate::models::{AiSetting, Deck, DeckPolicy, DeckStatus, Flashcard, QuizQuestion, User};
use crate::workflows::GenerateStudyDeck;

pub async fn store(Authenticated(user): Authenticated<User>, mut deck: Deck) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    if deck.status != DeckStatus::Failed {
        inertia::flash("toast", "This deck is not in a failed state.")?;
        return Ok(redirect!(decks::show, &deck));
    }

    let settings = AiSetting::resolved().await?;
    if !settings.is_active_provider_configured() {
        inertia::flash(
            "error",
            "AI generation is not configured yet. Please contact an administrator.",
        )?;
        return Ok(redirect!(decks::show, &deck));
    }

    let (has_cards, has_questions) = tokio::try_join!(
        Flashcard::query().filter(Flashcard::deck_id.eq(deck.id)).exists(),
        QuizQuestion::query().filter(QuizQuestion::deck_id.eq(deck.id)).exists(),
    )?;
    let has_existing_items = has_cards || has_questions;

    update!(deck {
        ai_provider: settings.ai_provider,
        model_name: settings.active_default_model().to_owned(),
        status: DeckStatus::Pending,
        error_message: None::<String>,
    })
    .await?;

    let started = match (GenerateStudyDeck {
        deck_id: deck.id,
        user_id: user.id,
        append: has_existing_items,
        mode_override: None,
        source_ids: Vec::new(),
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
