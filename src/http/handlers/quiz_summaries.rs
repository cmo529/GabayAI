use std::collections::{HashMap, HashSet};

use laravel::http::Streamed;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;

use crate::http::handlers::quiz_explanations::{
    map_ai_stream_error, parse_submitted_answer_fields, resolve_tutor_target,
};
use crate::http::handlers::shared_decks;
use crate::models::{AiProvider, AiSetting, Deck, DeckPolicy, QuizQuestion, User};
use crate::services::OllamaService;
use crate::services::ai::{QuizPerformanceItem, QuizSummaryStreamFormatter, StreamDelta};
use crate::services::google_ai_studio::{GoogleAiStudioError, GoogleAiStudioService};
use crate::services::openai_compatible::OpenAiCompatibleService;

#[laravel::input]
pub struct QuizSummaryAnswerInput {
    #[validate(min_value(1))]
    pub question_id: u64,
    #[validate(min_value(0), max_value(5))]
    pub selected_index: Option<u8>,
    #[validate(max_items(6))]
    pub selected_indices: Option<Vec<u8>>,
    #[validate(max_items(8))]
    pub selected_matches: Option<Vec<usize>>,
    #[validate(max_length(500))]
    pub submitted_text: Option<String>,
    pub ai_graded_correct: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SummarizeQuizInput {
    #[validate(min_items(1), max_items(200))]
    pub results: Vec<QuizSummaryAnswerInput>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
    ollama: Inject<OllamaService>,
    google_ai: Inject<GoogleAiStudioService>,
    openai: Inject<OpenAiCompatibleService>,
    session: Session,
    Valid(input): Valid<SummarizeQuizInput>,
) -> laravel::Result<Response> {
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    let deck_questions = QuizQuestion::query()
        .filter(QuizQuestion::deck_id.eq(deck.id))
        .get()
        .await?;

    let question_map: HashMap<u64, QuizQuestion> = deck_questions.into_iter().map(|q| (q.id, q)).collect();
    let mut seen_ids = HashSet::with_capacity(input.results.len());
    let mut performance_items = Vec::with_capacity(input.results.len());

    for item in &input.results {
        if !seen_ids.insert(item.question_id) {
            return Err(crate::services::card_json::field_error(
                "results",
                "Duplicate quiz question submitted in summary results.",
            ));
        }

        let Some(question) = question_map.get(&item.question_id) else {
            return Err(crate::services::card_json::field_error(
                "results",
                "One or more quiz questions do not belong to this deck.",
            ));
        };

        let answer = parse_submitted_answer_fields(
            question,
            item.selected_index,
            item.selected_indices.as_deref(),
            item.selected_matches.as_deref(),
            item.submitted_text.as_deref(),
            item.ai_graded_correct,
        )?;

        performance_items.push(QuizPerformanceItem::from_question_and_answer(question, &answer));
    }

    let has_wrong = performance_items.iter().any(|item| !item.is_correct);
    let settings = AiSetting::resolved().await?;
    let (provider, model) = resolve_tutor_target(&settings);

    let mut deltas = match provider {
        AiProvider::Ollama => {
            let response = ollama
                .start_quiz_summary_stream(&settings.ollama_base_url, &model, &deck.title, &performance_items)
                .await
                .map_err(map_ai_stream_error)?;

            OllamaService::into_stream_deltas(response)
        }
        AiProvider::GoogleAiStudio => {
            let Some(api_key) = settings.google_ai_api_key.as_deref() else {
                return Err(map_ai_stream_error(GoogleAiStudioError::MissingApiKey));
            };

            let response = google_ai
                .start_quiz_summary_stream(api_key, &model, &deck.title, &performance_items)
                .await
                .map_err(map_ai_stream_error)?;

            GoogleAiStudioService::into_stream_deltas(response)
        }
        AiProvider::OpenAiCompatible => {
            let response = openai
                .start_quiz_summary_stream(
                    &settings.openai_base_url,
                    settings.openai_api_key.as_deref(),
                    &model,
                    &deck.title,
                    &performance_items,
                )
                .await
                .map_err(map_ai_stream_error)?;

            OpenAiCompatibleService::into_stream_deltas(response)
        }
    };

    Ok(Streamed::channel(async move |sender| {
        let mut formatter = QuizSummaryStreamFormatter::new(has_wrong);

        while let Some(delta) = deltas.try_next().await? {
            if let StreamDelta::Text(raw) = delta {
                let formatted = formatter.push(&raw);
                if !formatted.is_empty() {
                    sender.send(formatted).await?;
                }
            }
        }

        let tail = formatter.finish();
        if !tail.is_empty() {
            sender.send(tail).await?;
        }

        Ok(())
    })
    .content_type("text/markdown")
    .into_response())
}
