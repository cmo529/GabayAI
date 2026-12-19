use std::collections::HashSet;

use laravel::http::Streamed;
use laravel::model::{row, update};
use laravel::prelude::*;
use laravel::stream::TryStreamExt;

use crate::http::handlers::shared_decks;
use crate::models::{
    AiProvider, AiSetting, Deck, DeckPolicy, QuizExplanationCache, QuizQuestion, QuizQuestionType, ResolvedAiSettings,
    User,
};
use crate::services::OllamaService;
use crate::services::ai::{ExplanationStreamFormatter, StreamDelta, SubmittedQuizAnswer, TokenUsage};
use crate::services::google_ai_studio::{GoogleAiStudioError, GoogleAiStudioService};
use crate::services::openai_compatible::OpenAiCompatibleService;

#[laravel::input]
#[validate(authenticated)]
pub struct ExplainQuestionInput {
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

pub fn resolve_tutor_target(settings: &ResolvedAiSettings) -> (AiProvider, String) {
    (settings.ai_provider, settings.active_tutor_model().to_owned())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    question: QuizQuestion,
    ollama: Inject<OllamaService>,
    google_ai: Inject<GoogleAiStudioService>,
    openai: Inject<OpenAiCompatibleService>,
    session: Session,
    Valid(input): Valid<ExplainQuestionInput>,
) -> laravel::Result<Response> {
    let deck = Deck::find_or_fail(question.deck_id).await?;
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    let answer = parse_submitted_answer(&question, &input)?;
    let answer_signature = answer.cache_signature();
    let is_correct = answer.is_correct_for(&question);

    if let Some(mut cached) = QuizExplanationCache::first_where(
        QuizExplanationCache::quiz_question_id.eq(question.id)
            & QuizExplanationCache::answer_signature.eq(&answer_signature),
    )
    .await?
    {
        update!(cached { hit_count += 1 }).await?;

        return Ok(Streamed::channel(async move |sender| {
            sender.send(cached.explanation).await?;
            Ok(())
        })
        .content_type("text/markdown")
        .with_header("x-gabay-cache", "hit")
        .into_response());
    }

    let settings = AiSetting::resolved().await?;
    let (provider, model) = resolve_tutor_target(&settings);

    let mut deltas = match provider {
        AiProvider::Ollama => {
            let response = ollama
                .start_explanation_stream(&settings.ollama_base_url, &model, &question, &answer)
                .await
                .map_err(map_ai_stream_error)?;

            OllamaService::into_stream_deltas(response)
        }
        AiProvider::GoogleAiStudio => {
            let Some(api_key) = settings.google_ai_api_key.as_deref() else {
                return Err(map_ai_stream_error(GoogleAiStudioError::MissingApiKey));
            };

            let response = google_ai
                .start_explanation_stream(api_key, &model, &question, &answer)
                .await
                .map_err(map_ai_stream_error)?;

            GoogleAiStudioService::into_stream_deltas(response)
        }
        AiProvider::OpenAiCompatible => {
            let response = openai
                .start_explanation_stream(
                    &settings.openai_base_url,
                    settings.openai_api_key.as_deref(),
                    &model,
                    &question,
                    &answer,
                )
                .await
                .map_err(map_ai_stream_error)?;

            OpenAiCompatibleService::into_stream_deltas(response)
        }
    };

    let user_id = user.id;
    let question_id = question.id;
    let question_type = question.question_type;

    Ok(Streamed::channel(async move |sender| {
        let mut formatter = ExplanationStreamFormatter::new(question_type, is_correct);
        let mut full_markdown = String::new();
        let mut usage = TokenUsage::default();

        while let Some(delta) = deltas.try_next().await? {
            match delta {
                StreamDelta::Text(raw) => {
                    let formatted = formatter.push(&raw);
                    if !formatted.is_empty() {
                        full_markdown.push_str(&formatted);
                        sender.send(formatted).await?;
                    }
                }
                StreamDelta::Usage(part_usage) => {
                    usage.merge(part_usage);
                }
            }
        }

        let tail = formatter.finish();
        if !tail.is_empty() {
            full_markdown.push_str(&tail);
            sender.send(tail).await?;
        }

        if !full_markdown.trim().is_empty() {
            let rows = row!([QuizExplanationCache {
                user_id,
                quiz_question_id: question_id,
                answer_signature,
                explanation: full_markdown,
                ai_provider: provider,
                model_name: model,
                prompt_tokens: usage.prompt_tokens,
                output_tokens: usage.output_tokens,
            }]);

            if let Err(err) = QuizExplanationCache::upsert(
                rows,
                (
                    QuizExplanationCache::quiz_question_id,
                    QuizExplanationCache::answer_signature,
                ),
                (
                    QuizExplanationCache::explanation,
                    QuizExplanationCache::ai_provider,
                    QuizExplanationCache::model_name,
                    QuizExplanationCache::prompt_tokens,
                    QuizExplanationCache::output_tokens,
                ),
            )
            .await
            {
                tracing::warn!(
                    quiz_question_id = question_id,
                    error = %err,
                    "Failed to persist quiz explanation cache entry"
                );
            }
        }

        Ok(())
    })
    .content_type("text/markdown")
    .with_header("x-gabay-cache", "miss")
    .into_response())
}

fn parse_submitted_answer(
    question: &QuizQuestion,
    input: &ExplainQuestionInput,
) -> laravel::Result<SubmittedQuizAnswer> {
    parse_submitted_answer_fields(
        question,
        input.selected_index,
        input.selected_indices.as_deref(),
        input.selected_matches.as_deref(),
        input.submitted_text.as_deref(),
        input.ai_graded_correct,
    )
}

pub(crate) fn parse_submitted_answer_fields(
    question: &QuizQuestion,
    selected_index: Option<u8>,
    selected_indices: Option<&[u8]>,
    selected_matches: Option<&[usize]>,
    submitted_text: Option<&str>,
    ai_graded_correct: Option<bool>,
) -> laravel::Result<SubmittedQuizAnswer> {
    match question.question_type {
        QuizQuestionType::SingleChoice | QuizQuestionType::TrueFalse => {
            let selected = selected_index.or_else(|| selected_indices.and_then(|indices| indices.first().copied()));

            let Some(idx) = selected else {
                return Err(crate::services::card_json::field_error(
                    "selected_index",
                    "Please select an option before requesting an explanation.",
                ));
            };

            let idx = usize::from(idx);
            if idx >= question.options.0.len() {
                return Err(crate::services::card_json::field_error(
                    "selected_index",
                    "The selected option is out of range for this quiz question.",
                ));
            }

            Ok(SubmittedQuizAnswer::Single(idx))
        }
        QuizQuestionType::MultipleSelect => {
            let raw = match selected_indices {
                Some(indices) if !indices.is_empty() => indices.to_vec(),
                _ => match selected_index {
                    Some(idx) => vec![idx],
                    None => {
                        return Err(crate::services::card_json::field_error(
                            "selected_indices",
                            "Please select at least one option before requesting an explanation.",
                        ));
                    }
                },
            };

            let mut indices = Vec::with_capacity(raw.len());
            for idx in raw {
                let usize_idx = usize::from(idx);
                if usize_idx >= question.options.0.len() {
                    return Err(crate::services::card_json::field_error(
                        "selected_indices",
                        "One or more selected options are out of range for this quiz question.",
                    ));
                }
                indices.push(usize_idx);
            }
            indices.sort_unstable();
            indices.dedup();

            Ok(SubmittedQuizAnswer::Multiple(indices))
        }
        QuizQuestionType::Matching => {
            let pair_count = question.matching_pairs.0.len();
            let Some(matches) = selected_matches else {
                return Err(crate::services::card_json::field_error(
                    "selected_matches",
                    "Please match every item before requesting an explanation.",
                ));
            };

            if matches.len() != pair_count
                || matches.iter().any(|&idx| idx >= pair_count)
                || matches.iter().copied().collect::<HashSet<_>>().len() != pair_count
            {
                return Err(crate::services::card_json::field_error(
                    "selected_matches",
                    "Submitted matches do not match the pairs in this quiz question.",
                ));
            }

            Ok(SubmittedQuizAnswer::Matching(matches.to_vec()))
        }
        QuizQuestionType::ShortAnswer => {
            let text = submitted_text.unwrap_or("").trim().to_owned();
            if text.is_empty() {
                return Err(crate::services::card_json::field_error(
                    "submitted_text",
                    "Please enter an answer before requesting an explanation.",
                ));
            }
            Ok(SubmittedQuizAnswer::ShortAnswer {
                text,
                ai_correct: ai_graded_correct,
            })
        }
    }
}

pub(crate) fn map_ai_stream_error<E: std::error::Error + Send + Sync + 'static>(err: E) -> laravel::Error {
    let message = err.to_string();
    let wrapped: laravel::Error = err.into();
    laravel::abort_with(wrapped.status(), message)
}
