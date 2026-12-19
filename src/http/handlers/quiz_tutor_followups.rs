use laravel::http::Streamed;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;

use crate::http::handlers::quiz_explanations::{
    map_ai_stream_error, parse_submitted_answer_fields, resolve_tutor_target,
};
use crate::http::handlers::shared_decks;
use crate::models::{AiProvider, AiSetting, Deck, DeckPolicy, QuizQuestion, User};
use crate::services::OllamaService;
use crate::services::ai::{QUIZ_FOLLOWUP_SYSTEM_PROMPT, StreamDelta, TutorMessage, TutorRole, quiz_followup_messages};
use crate::services::google_ai_studio::{GoogleAiStudioError, GoogleAiStudioService};
use crate::services::openai_compatible::OpenAiCompatibleService;

#[laravel::input]
pub struct TutorTurnInput {
    pub role: TutorRole,
    #[validate(required, max_length(2000))]
    pub content: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct QuizTutorFollowupInput {
    #[validate(min_value(0), max_value(5))]
    pub selected_index: Option<u8>,
    #[validate(max_items(6))]
    pub selected_indices: Option<Vec<u8>>,
    #[validate(max_items(8))]
    pub selected_matches: Option<Vec<usize>>,
    #[validate(max_length(500))]
    pub submitted_text: Option<String>,
    pub ai_graded_correct: Option<bool>,
    #[validate(max_length(4000))]
    pub initial_explanation: Option<String>,
    #[serde(default)]
    #[validate(max_items(20))]
    pub history: Vec<TutorTurnInput>,
    #[validate(required, max_length(1000))]
    pub message: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    question: QuizQuestion,
    ollama: Inject<OllamaService>,
    google_ai: Inject<GoogleAiStudioService>,
    openai: Inject<OpenAiCompatibleService>,
    session: Session,
    Valid(input): Valid<QuizTutorFollowupInput>,
) -> laravel::Result<Response> {
    let deck = Deck::find_or_fail(question.deck_id).await?;
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    let submitted = parse_submitted_answer_fields(
        &question,
        input.selected_index,
        input.selected_indices.as_deref(),
        input.selected_matches.as_deref(),
        input.submitted_text.as_deref(),
        input.ai_graded_correct,
    )
    .ok();

    let history: Vec<TutorMessage> = input
        .history
        .into_iter()
        .map(|t| TutorMessage {
            role: t.role,
            content: t.content,
        })
        .collect();
    let messages = quiz_followup_messages(
        &question,
        submitted.as_ref(),
        input.initial_explanation.as_deref(),
        &history,
        &input.message,
    );

    let settings = AiSetting::resolved().await?;
    let (provider, model) = resolve_tutor_target(&settings);

    let mut deltas = match provider {
        AiProvider::Ollama => {
            let response = ollama
                .start_chat_stream(
                    &settings.ollama_base_url,
                    &model,
                    QUIZ_FOLLOWUP_SYSTEM_PROMPT,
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
                .start_chat_stream(api_key, &model, QUIZ_FOLLOWUP_SYSTEM_PROMPT, &messages)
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
                    QUIZ_FOLLOWUP_SYSTEM_PROMPT,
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
