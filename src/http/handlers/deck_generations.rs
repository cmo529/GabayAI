use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::decks;
use crate::models::{AiSetting, Deck, DeckPolicy, DeckStatus, GenerationMode, Source, User};
use crate::workflows::GenerateStudyDeck;

#[laravel::input]
#[validate(authenticated)]
pub struct GenerateMissingModeInput {
    pub mode: GenerationMode,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut deck: Deck,
    Valid(input): Valid<GenerateMissingModeInput>,
) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    if input.mode == GenerationMode::Both {
        invalid!(mode => "Choose either flashcards_only or quiz_only.");
    }

    if matches!(deck.status, DeckStatus::Pending | DeckStatus::Processing) {
        invalid!(mode => "Wait for the current generation to finish first.");
    }

    let settings = AiSetting::resolved().await?;
    if !settings.is_active_provider_configured() {
        invalid!(mode => "AI generation is not configured yet. Please contact an administrator.");
    }

    let has_sources = Source::query().filter(Source::deck_id.eq(deck.id)).exists().await?;
    if !has_sources {
        invalid!(mode => "This deck has no saved study sources. Add new notes or files instead.");
    }

    update!(deck {
        ai_provider: settings.ai_provider,
        model_name: settings.active_default_model().to_owned(),
        generation_mode: GenerationMode::Both,
        status: DeckStatus::Pending,
        completed_chunks: 0,
        error_message: None::<String>,
    })
    .await?;

    let started = match (GenerateStudyDeck {
        deck_id: deck.id,
        user_id: user.id,
        append: true,
        mode_override: Some(input.mode),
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

    let toast = match input.mode {
        GenerationMode::FlashcardsOnly => "Generating flashcards from saved sources…",
        GenerationMode::QuizOnly => "Generating quiz questions from saved sources…",
        GenerationMode::Both => "Generating study material…",
    };
    inertia::flash("toast", toast)?;

    Ok(redirect!(decks::show, &deck))
}
