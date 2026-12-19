use laravel::http::Streamed;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;

use crate::http::handlers::quiz_explanations::{map_ai_stream_error, resolve_tutor_target};
use crate::http::handlers::quiz_tutor_followups::TutorTurnInput;
use crate::http::handlers::shared_decks;
use crate::models::{AiProvider, AiSetting, Deck, DeckPolicy, Flashcard, User};
use crate::services::OllamaService;
use crate::services::ai::{FLASHCARD_TUTOR_SYSTEM_PROMPT, StreamDelta, TutorMessage, flashcard_tutor_messages};
use crate::services::google_ai_studio::{GoogleAiStudioError, GoogleAiStudioService};
use crate::services::openai_compatible::OpenAiCompatibleService;

#[laravel::input]
#[validate(authenticated)]
pub struct FlashcardTutorInput {
    #[serde(default)]
    #[validate(max_items(20))]
    pub history: Vec<TutorTurnInput>,
    #[validate(required, max_length(1000))]
    pub message: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    flashcard: Flashcard,
    ollama: Inject<OllamaService>,
    google_ai: Inject<GoogleAiStudioService>,
    openai: Inject<OpenAiCompatibleService>,
    session: Session,
    Valid(input): Valid<FlashcardTutorInput>,
) -> laravel::Result<Response> {
    let deck = Deck::find_or_fail(flashcard.deck_id).await?;
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    let history: Vec<TutorMessage> = input
        .history
        .into_iter()
        .map(|t| TutorMessage {
            role: t.role,
            content: t.content,
        })
        .collect();
    let messages = flashcard_tutor_messages(&flashcard, &deck.title, &history, &input.message);

    let settings = AiSetting::resolved().await?;
    let (provider, model) = resolve_tutor_target(&settings);

    let mut deltas = match provider {
        AiProvider::Ollama => {
            let response = ollama
                .start_chat_stream(
                    &settings.ollama_base_url,
                    &model,
                    FLASHCARD_TUTOR_SYSTEM_PROMPT,
                    &messages,
                )
                .await
                .map_err(map_ai_stream_error)?;

            OllamaService::into_stream_deltas(response)
        }
        AiProvider::GoogleAiStudio => {
            let Some(api_key) = settings.google_ai_api_key.as_deref() else {
                return Err(map_ai_stream_error(GoogleAiStudioError::MissingApiKey));
            };
            let response = google_ai
                .start_chat_stream(api_key, &model, FLASHCARD_TUTOR_SYSTEM_PROMPT, &messages)
                .await
                .map_err(map_ai_stream_error)?;

            GoogleAiStudioService::into_stream_deltas(response)
        }
        AiProvider::OpenAiCompatible => {
            let response = openai
                .start_chat_stream(
                    &settings.openai_base_url,
                    settings.openai_api_key.as_deref(),
                    &model,
                    FLASHCARD_TUTOR_SYSTEM_PROMPT,
                    &messages,
                )
                .await
                .map_err(map_ai_stream_error)?;

            OpenAiCompatibleService::into_stream_deltas(response)
        }
    };

    Ok(Streamed::channel(async move |sender| {
        while let Some(delta) = deltas.try_next().await? {
            if let StreamDelta::Text(text) = delta
                && !text.is_empty()
            {
                sender.send(text).await?;
            }
        }
        Ok(())
    })
    .content_type("text/markdown")
    .into_response())
}
