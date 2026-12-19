use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::quiz_explanations::{map_ai_stream_error, resolve_tutor_target};
use crate::http::handlers::shared_decks;
use crate::models::{AiProvider, AiSetting, Deck, DeckPolicy, QuizQuestion, QuizQuestionType, User};
use crate::services::OllamaService;
use crate::services::ai::matches_short_answer;
use crate::services::card_json::field_error;
use crate::services::google_ai_studio::{GoogleAiStudioError, GoogleAiStudioService};
use crate::services::openai_compatible::OpenAiCompatibleService;

#[laravel::input]
#[validate(authenticated)]
pub struct GradeShortAnswerInput {
    #[validate(required, max_length(500))]
    pub submitted_text: String,
}

#[derive(Serialize)]
pub struct GradeShortAnswerResponse {
    pub is_correct: bool,
    pub graded_by: &'static str,
    pub feedback: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    question: QuizQuestion,
    ollama: Inject<OllamaService>,
    google_ai: Inject<GoogleAiStudioService>,
    openai: Inject<OpenAiCompatibleService>,
    session: Session,
    Valid(input): Valid<GradeShortAnswerInput>,
) -> laravel::Result<Json<GradeShortAnswerResponse>> {
    let deck = Deck::find_or_fail(question.deck_id).await?;
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    if question.question_type != QuizQuestionType::ShortAnswer {
        return Err(field_error(
            "question",
            "Semantic grading is only supported for short-answer questions.",
        ));
    }

    if matches_short_answer(&input.submitted_text, &question.accepted_answers.0) {
        return Ok(Json(GradeShortAnswerResponse {
            is_correct: true,
            graded_by: "local",
            feedback: "Matches accepted answer.".to_owned(),
        }));
    }

    let settings = AiSetting::resolved().await?;
    let (provider, model) = resolve_tutor_target(&settings);

    let result = match provider {
        AiProvider::Ollama => ollama
            .grade_short_answer(&settings.ollama_base_url, &model, &question, &input.submitted_text)
            .await
            .map_err(map_ai_stream_error)?,
        AiProvider::GoogleAiStudio => {
            let Some(api_key) = settings.google_ai_api_key.as_deref() else {
                return Err(map_ai_stream_error(GoogleAiStudioError::MissingApiKey));
            };
            google_ai
                .grade_short_answer(api_key, &model, &question, &input.submitted_text)
                .await
                .map_err(map_ai_stream_error)?
        }
        AiProvider::OpenAiCompatible => openai
            .grade_short_answer(
                &settings.openai_base_url,
                settings.openai_api_key.as_deref(),
                &model,
                &question,
                &input.submitted_text,
            )
            .await
            .map_err(map_ai_stream_error)?,
    };

    Ok(Json(GradeShortAnswerResponse {
        is_correct: result.is_correct,
        graded_by: "ai",
        feedback: result.feedback,
    }))
}
