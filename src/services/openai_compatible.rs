use std::pin::Pin;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use laravel::errors::Status;
use laravel::http::client::{self, Backoff, Error as HttpError, StreamedResponse};
use laravel::prelude::*;
use laravel::stream::{Stream, TryStreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::services::OpenAiCompatible;
use crate::models::{GenerationMode, QuizQuestion};
use crate::services::ai::{
    CoverageGap, EXPLANATION_SYSTEM_PROMPT, GenerationOptions, ImageInput, QUIZ_SUMMARY_SYSTEM_PROMPT,
    QuizPerformanceItem, SHORT_ANSWER_GRADING_SYSTEM_PROMPT, ShortAnswerGradeResult, StreamDelta, SubmittedQuizAnswer,
    TokenUsage, TutorMessage, TutorRole, assess_lecture_quiz_quality, coverage_expansion_prompt, detect_coverage_gap,
    explanation_max_output_tokens, explanation_user_prompt, invalid_json_retry_prompt, merge_chunk_materials,
    quality_refinement_retry_prompt, quiz_summary_max_output_tokens, quiz_summary_user_prompt,
    short_answer_grading_user_prompt, strip_code_fences, study_material_photo_user_prompt_with_options,
    study_material_system_prompt_for, study_material_user_prompt_with_options, truncate_error_body,
    validate_and_normalize, validate_and_normalize_supplement,
};
pub use crate::services::ai::{GeneratedChunkMaterial, GeneratedFlashcard, GeneratedQuizQuestion};
use crate::services::study_analyzer::{ChunkAnalysisContext, SourceProfile};

#[derive(Debug, thiserror::Error, Status)]
pub enum OpenAiCompatibleError {
    #[error("Invalid OpenAI-compatible base URL `{base_url}`")]
    #[status(422)]
    InvalidBaseUrl { base_url: String },

    #[error("OpenAI-compatible model cannot be empty.")]
    #[status(422)]
    InvalidModel,

    #[error("Cannot reach OpenAI-compatible endpoint at {base_url}.")]
    #[status(503)]
    Unreachable {
        base_url: String,
        #[source]
        source: HttpError,
    },

    #[error("OpenAI-compatible provider timed out while using model `{model}`.")]
    #[status(504)]
    Timeout {
        model: String,
        #[source]
        source: HttpError,
    },

    #[error("OpenAI-compatible provider rejected the API key: {message}")]
    #[status(401)]
    InvalidApiKey { message: String },

    #[error("Model `{model}` was not found on the OpenAI-compatible provider.")]
    #[status(404)]
    ModelNotFound { model: String },

    #[error("OpenAI-compatible provider rate limit exceeded: {message}")]
    #[status(429)]
    RateLimited { message: String },

    #[error("OpenAI-compatible provider is overloaded: {message}")]
    #[status(503)]
    HighDemand { model: String, message: String },

    #[error("OpenAI-compatible provider returned HTTP {status}: {body}")]
    #[status(502)]
    HttpStatus { status: u16, body: String },

    #[error("OpenAI-compatible provider returned malformed JSON: {message}")]
    #[status(502)]
    MalformedJson { message: String },

    #[error("OpenAI-compatible provider response failed validation: {reason}")]
    #[status(502)]
    InvalidContent { reason: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpenAiModel {
    pub id: String,
    #[serde(default)]
    pub owned_by: String,
}

#[derive(Deserialize)]
struct ModelsListResponse {
    #[serde(default)]
    data: Vec<RawOpenAiModel>,
}

#[derive(Deserialize)]
struct RawOpenAiModel {
    id: String,
    #[serde(default)]
    owned_by: String,
}

#[derive(Deserialize)]
struct ChatCompletionsResponse {
    #[serde(default)]
    choices: Vec<ChatChoice>,
    #[serde(default)]
    usage: Option<OpenAiUsage>,
}

#[derive(Deserialize)]
struct ChatChoice {
    #[serde(default)]
    message: Option<ChatChoiceMessage>,
}

#[derive(Deserialize)]
struct ChatChoiceMessage {
    #[serde(default)]
    content: Option<String>,
}

#[derive(Deserialize)]
struct OpenAiUsage {
    #[serde(default)]
    prompt_tokens: i32,
    #[serde(default)]
    completion_tokens: i32,
}

#[derive(Deserialize)]
struct ChatCompletionChunk {
    #[serde(default)]
    choices: Vec<ChatChunkChoice>,
    #[serde(default)]
    usage: Option<OpenAiUsage>,
}

#[derive(Deserialize)]
struct ChatChunkChoice {
    #[serde(default)]
    delta: Option<ChatChunkDelta>,
}

#[derive(Deserialize)]
struct ChatChunkDelta {
    #[serde(default)]
    content: Option<String>,
}

#[derive(Deserialize)]
struct OpenAiErrorEnvelope {
    error: OpenAiErrorBody,
}

#[derive(Deserialize)]
struct OpenAiErrorBody {
    #[serde(default)]
    message: String,
    #[serde(default, rename = "type")]
    error_type: String,
    #[serde(default)]
    code: Option<String>,
}

#[derive(Clone, Default)]
pub struct OpenAiCompatibleService;

impl OpenAiCompatibleService {
    pub fn new() -> Self {
        Self
    }

    pub fn normalize_base_url(base_url: &str) -> Result<String, OpenAiCompatibleError> {
        let trimmed = base_url.trim().trim_end_matches('/');

        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return Err(OpenAiCompatibleError::InvalidBaseUrl {
                base_url: base_url.to_owned(),
            });
        }

        Ok(trimmed.to_owned())
    }

    pub async fn list_models(
        &self,
        base_url: &str,
        api_key: Option<&str>,
    ) -> Result<Vec<OpenAiModel>, OpenAiCompatibleError> {
        let base = Self::normalize_base_url(base_url)?;
        let mut req = client::base_url(&base).accept_json().timeout(10.seconds());
        if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
            req = req.header("Authorization", format!("Bearer {key}"));
        }

        let response = req
            .get("/models")
            .await
            .map_err(|err| classify_http_error(&base, "models.list", err))?;

        if response.failed() {
            return Err(classify_status_error(
                response.status().as_u16(),
                &response.text(),
                "models.list",
            ));
        }

        let payload: ModelsListResponse = response.json().map_err(|err| OpenAiCompatibleError::MalformedJson {
            message: err.to_string(),
        })?;

        let mut models: Vec<OpenAiModel> = payload
            .data
            .into_iter()
            .filter(|m| !m.id.trim().is_empty())
            .map(|m| OpenAiModel {
                id: m.id,
                owned_by: m.owned_by,
            })
            .collect();
        models.sort_by(|a, b| a.id.cmp(&b.id));

        Ok(models)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_study_material_with_options_and_usage(
        &self,
        base_url: &str,
        api_key: Option<&str>,
        model: &str,
        chunk_text: &str,
        chunk_index: usize,
        total_chunks: usize,
        mode: GenerationMode,
        context: &ChunkAnalysisContext,
        options: &GenerationOptions,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), OpenAiCompatibleError> {
        let user_prompt =
            study_material_user_prompt_with_options(chunk_text, chunk_index, total_chunks, mode, context, options);
        let user_message = json!({ "role": "user", "content": user_prompt });
        self.execute_study_material_request(
            base_url,
            api_key,
            model,
            user_message,
            mode,
            context.effective_profile(),
            Some((chunk_text, context)),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_study_material_from_images_with_options_and_usage(
        &self,
        base_url: &str,
        api_key: Option<&str>,
        model: &str,
        images: &[ImageInput],
        photo_start_index: usize,
        total_photos: usize,
        batch_index: usize,
        total_batches: usize,
        mode: GenerationMode,
        options: &GenerationOptions,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), OpenAiCompatibleError> {
        if images.is_empty() {
            return Err(OpenAiCompatibleError::InvalidContent {
                reason: "No photos provided for study material generation.".to_owned(),
            });
        }

        let prompt = study_material_photo_user_prompt_with_options(
            photo_start_index,
            images.len(),
            total_photos,
            batch_index,
            total_batches,
            mode,
            options,
        );
        let mut content_parts = Vec::with_capacity(1 + images.len() * 2);
        content_parts.push(json!({ "type": "text", "text": prompt }));

        for (offset, image) in images.iter().enumerate() {
            let photo_heading = match image.label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(label) => format!("Photo {} ({label}):", photo_start_index + offset + 1),
                None => format!("Photo {}:", photo_start_index + offset + 1),
            };
            content_parts.push(json!({ "type": "text", "text": photo_heading }));
            content_parts.push(json!({
                "type": "image_url",
                "image_url": {
                    "url": format!("data:{};base64,{}", image.mime_type, STANDARD.encode(&image.bytes))
                }
            }));
        }

        let user_message = json!({ "role": "user", "content": content_parts });
        self.execute_study_material_request(base_url, api_key, model, user_message, mode, SourceProfile::Mixed, None)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_study_material_request(
        &self,
        base_url: &str,
        api_key: Option<&str>,
        model: &str,
        user_message: Value,
        mode: GenerationMode,
        profile: SourceProfile,
        quality_check_input: Option<(&str, &ChunkAnalysisContext)>,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), OpenAiCompatibleError> {
        let base = Self::normalize_base_url(base_url)?;
        let model_id = model.trim();
        if model_id.is_empty() {
            return Err(OpenAiCompatibleError::InvalidModel);
        }

        let timeout = laravel::config().section::<OpenAiCompatible>().timeout;
        let system_prompt = format!(
            "{}\n\nReturn ONLY a single JSON object matching the expected schema keys (`flashcards`, `quiz_questions`).",
            study_material_system_prompt_for(mode, profile)
        );

        let mut last_error: Option<OpenAiCompatibleError> = None;
        let mut fallback_valid: Option<(GeneratedChunkMaterial, TokenUsage)> = None;
        let mut merge_base: Option<(GeneratedChunkMaterial, TokenUsage)> = None;
        let mut pending_quality_critique: Option<String> = None;
        let mut pending_coverage_gap: Option<CoverageGap> = None;

        for attempt in 0..2 {
            let mut messages = vec![
                json!({ "role": "system", "content": system_prompt }),
                user_message.clone(),
            ];

            if let Some(gap) = &pending_coverage_gap
                && let Some((_, context)) = quality_check_input
            {
                messages.push(json!({
                    "role": "user",
                    "content": coverage_expansion_prompt(gap, context, mode, None)
                }));
            } else if let Some(critique) = &pending_quality_critique
                && let Some((_, context)) = quality_check_input
            {
                messages.push(json!({
                    "role": "user",
                    "content": quality_refinement_retry_prompt(critique, context, mode)
                }));
            } else if let Some(prev_err) = &last_error {
                messages.push(json!({
                    "role": "user",
                    "content": invalid_json_retry_prompt(prev_err, mode)
                }));
            }

            let temperature = if attempt == 0 {
                match profile {
                    SourceProfile::QuizBank => 0.15,
                    SourceProfile::LectureDocument | SourceProfile::Mixed => 0.3,
                }
            } else if pending_coverage_gap.is_some() {
                0.35
            } else if pending_quality_critique.is_some() {
                0.2
            } else {
                0.0
            };

            let mut req = client::base_url(&base)
                .accept_json()
                .timeout(timeout)
                .total_timeout(timeout)
                .retry(2, Backoff::exponential(500.milliseconds()))
                .retry_when(|err, _| match err {
                    HttpError::Connection(c) => !c.is_timeout(),
                    HttpError::Status(resp) => matches!(resp.status().as_u16(), 429 | 503),
                    _ => false,
                });
            if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
                req = req.header("Authorization", format!("Bearer {key}"));
            }

            let response = req
                .post("/chat/completions")
                .json(json!({
                    "model": model_id,
                    "temperature": temperature,
                    "response_format": { "type": "json_object" },
                    "messages": messages,
                }))
                .await;

            let response = match response {
                Ok(resp) => resp,
                Err(err) => {
                    if let Some(base_result) = merge_base.or(fallback_valid) {
                        return Ok(base_result);
                    }
                    return Err(classify_http_error(&base, model_id, err));
                }
            };

            if response.failed() {
                if let Some(base_result) = merge_base.or(fallback_valid) {
                    return Ok(base_result);
                }
                return Err(classify_status_error(
                    response.status().as_u16(),
                    &response.text(),
                    model_id,
                ));
            }

            let parsed: ChatCompletionsResponse = match response.json() {
                Ok(body) => body,
                Err(err) => {
                    last_error = Some(OpenAiCompatibleError::MalformedJson {
                        message: err.to_string(),
                    });
                    continue;
                }
            };

            let usage = extract_usage(parsed.usage.as_ref()).unwrap_or_default();
            let raw_text = parsed
                .choices
                .into_iter()
                .next()
                .and_then(|c| c.message)
                .and_then(|m| m.content)
                .unwrap_or_default();
            if raw_text.trim().is_empty() {
                last_error = Some(OpenAiCompatibleError::InvalidContent {
                    reason: "Model returned an empty completion".to_owned(),
                });
                continue;
            }

            let raw_content = strip_code_fences(raw_text.trim());
            match serde_json::from_str::<GeneratedChunkMaterial>(raw_content) {
                Ok(material) => {
                    if let Some((base_material, mut base_usage)) = merge_base.take() {
                        return match validate_and_normalize_supplement(material, mode) {
                            Ok(supplement) => {
                                base_usage.add(usage);
                                Ok((merge_chunk_materials(base_material, supplement, mode), base_usage))
                            }
                            Err(_) => Ok((base_material, base_usage)),
                        };
                    }

                    match validate_and_normalize(material, mode) {
                        Ok(valid) => {
                            if attempt == 0
                                && let Some((chunk_text, context)) = quality_check_input
                            {
                                if let Some(critique) = assess_lecture_quiz_quality(chunk_text, context, &valid, mode) {
                                    fallback_valid = Some((valid, usage));
                                    pending_quality_critique = Some(critique);
                                    last_error = None;
                                    continue;
                                }
                                if let Some(gap) = detect_coverage_gap(chunk_text, context, &valid, mode, None) {
                                    merge_base = Some((valid, usage));
                                    pending_coverage_gap = Some(gap);
                                    last_error = None;
                                    continue;
                                }
                            }
                            if let Some((ref fb, _)) = fallback_valid
                                && let Some((chunk_text, context)) = quality_check_input
                                && valid.quiz_questions.len() < fb.quiz_questions.len()
                                && assess_lecture_quiz_quality(chunk_text, context, &valid, mode).is_some()
                            {
                                return Ok(fallback_valid.expect("checked Some"));
                            }
                            return Ok((valid, usage));
                        }
                        Err(reason) => last_error = Some(OpenAiCompatibleError::InvalidContent { reason }),
                    }
                }
                Err(err) => {
                    last_error = Some(OpenAiCompatibleError::MalformedJson {
                        message: err.to_string(),
                    });
                }
            }
        }

        if let Some(base_result) = merge_base.or(fallback_valid) {
            return Ok(base_result);
        }

        Err(last_error.unwrap_or_else(|| OpenAiCompatibleError::InvalidContent {
            reason: "Model returned no usable study items".to_owned(),
        }))
    }

    pub async fn start_explanation_stream(
        &self,
        base_url: &str,
        api_key: Option<&str>,
        model: &str,
        question: &QuizQuestion,
        answer: &SubmittedQuizAnswer,
    ) -> Result<StreamedResponse, OpenAiCompatibleError> {
        let prompt = explanation_user_prompt(question, answer);
        let is_correct = answer.is_correct_for(question);
        self.start_json_completion_stream(
            base_url,
            api_key,
            model,
            EXPLANATION_SYSTEM_PROMPT,
            &prompt,
            0.2,
            explanation_max_output_tokens(is_correct),
        )
        .await
    }

    pub async fn start_quiz_summary_stream(
        &self,
        base_url: &str,
        api_key: Option<&str>,
        model: &str,
        deck_title: &str,
        items: &[QuizPerformanceItem],
    ) -> Result<StreamedResponse, OpenAiCompatibleError> {
        let has_correct = items.iter().any(|item| item.is_correct);
        let has_wrong = items.iter().any(|item| !item.is_correct);
        let prompt = quiz_summary_user_prompt(deck_title, items);
        self.start_json_completion_stream(
            base_url,
            api_key,
            model,
            QUIZ_SUMMARY_SYSTEM_PROMPT,
            &prompt,
            0.3,
            quiz_summary_max_output_tokens(has_correct, has_wrong),
        )
        .await
    }

    pub async fn start_chat_stream(
        &self,
        base_url: &str,
        api_key: Option<&str>,
        model: &str,
        system_prompt: &str,
        messages: &[TutorMessage],
    ) -> Result<StreamedResponse, OpenAiCompatibleError> {
        let base = Self::normalize_base_url(base_url)?;
        let model_id = model.trim();
        if model_id.is_empty() {
            return Err(OpenAiCompatibleError::InvalidModel);
        }

        let mut payload_messages = Vec::with_capacity(1 + messages.len());
        payload_messages.push(json!({ "role": "system", "content": system_prompt }));
        for msg in messages {
            let role = match msg.role {
                TutorRole::User => "user",
                TutorRole::Assistant => "assistant",
            };
            payload_messages.push(json!({ "role": role, "content": msg.content }));
        }

        let mut req = client::base_url(&base)
            .accept("text/event-stream")
            .timeout(90.seconds());
        if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
            req = req.header("Authorization", format!("Bearer {key}"));
        }

        let response = req
            .post("/chat/completions")
            .json(json!({
                "model": model_id,
                "stream": true,
                "temperature": 0.35,
                "max_tokens": 500,
                "messages": payload_messages,
            }))
            .stream()
            .await
            .map_err(|err| classify_http_error(&base, model_id, err))?;

        if response.failed() {
            let status = response.status().as_u16();
            let body = match response.into_response().await {
                Ok(buffered) => buffered.text().into_owned(),
                Err(_) => "OpenAI-compatible provider rejected streaming request".to_owned(),
            };
            return Err(classify_status_error(status, &body, model_id));
        }

        Ok(response)
    }

    pub async fn grade_short_answer(
        &self,
        base_url: &str,
        api_key: Option<&str>,
        model: &str,
        question: &QuizQuestion,
        submitted_answer: &str,
    ) -> Result<ShortAnswerGradeResult, OpenAiCompatibleError> {
        let base = Self::normalize_base_url(base_url)?;
        let model_id = model.trim();
        if model_id.is_empty() {
            return Err(OpenAiCompatibleError::InvalidModel);
        }

        let prompt = short_answer_grading_user_prompt(question, submitted_answer);
        let mut req = client::base_url(&base).accept_json().timeout(30.seconds());
        if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
            req = req.header("Authorization", format!("Bearer {key}"));
        }

        let response = req
            .post("/chat/completions")
            .json(json!({
                "model": model_id,
                "temperature": 0.0,
                "max_tokens": 120,
                "response_format": { "type": "json_object" },
                "messages": [
                    { "role": "system", "content": SHORT_ANSWER_GRADING_SYSTEM_PROMPT },
                    { "role": "user", "content": prompt }
                ],
            }))
            .await
            .map_err(|err| classify_http_error(&base, model_id, err))?;

        if response.failed() {
            return Err(classify_status_error(
                response.status().as_u16(),
                &response.text(),
                model_id,
            ));
        }

        let parsed: ChatCompletionsResponse = response.json().map_err(|err| OpenAiCompatibleError::MalformedJson {
            message: err.to_string(),
        })?;
        let raw_text = parsed
            .choices
            .into_iter()
            .next()
            .and_then(|c| c.message)
            .and_then(|m| m.content)
            .unwrap_or_default();
        let cleaned = strip_code_fences(raw_text.trim());
        serde_json::from_str::<ShortAnswerGradeResult>(cleaned).map_err(|err| OpenAiCompatibleError::MalformedJson {
            message: err.to_string(),
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn start_json_completion_stream(
        &self,
        base_url: &str,
        api_key: Option<&str>,
        model: &str,
        system_prompt: &str,
        user_prompt: &str,
        temperature: f64,
        max_tokens: u32,
    ) -> Result<StreamedResponse, OpenAiCompatibleError> {
        let base = Self::normalize_base_url(base_url)?;
        let model_id = model.trim();
        if model_id.is_empty() {
            return Err(OpenAiCompatibleError::InvalidModel);
        }

        let mut req = client::base_url(&base)
            .accept("text/event-stream")
            .timeout(90.seconds());
        if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
            req = req.header("Authorization", format!("Bearer {key}"));
        }

        let response = req
            .post("/chat/completions")
            .json(json!({
                "model": model_id,
                "stream": true,
                "temperature": temperature,
                "max_tokens": max_tokens,
                "response_format": { "type": "json_object" },
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": user_prompt }
                ],
            }))
            .stream()
            .await
            .map_err(|err| classify_http_error(&base, model_id, err))?;

        if response.failed() {
            let status = response.status().as_u16();
            let body = match response.into_response().await {
                Ok(buffered) => buffered.text().into_owned(),
                Err(_) => "OpenAI-compatible provider rejected streaming request".to_owned(),
            };
            return Err(classify_status_error(status, &body, model_id));
        }

        Ok(response)
    }

    pub fn into_stream_deltas(
        response: StreamedResponse,
    ) -> Pin<Box<dyn Stream<Item = laravel::Result<StreamDelta>> + Send>> {
        Box::pin(laravel::stream::try_stream! {
            let mut events = response.events();

            while let Some(event) = events.try_next().await? {
                let data = event.data().trim();
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }

                let chunk: ChatCompletionChunk = serde_json::from_str(data)?;
                if let Some(delta_text) = chunk
                    .choices
                    .into_iter()
                    .next()
                    .and_then(|c| c.delta)
                    .and_then(|d| d.content)
                    && !delta_text.is_empty()
                {
                    yield StreamDelta::Text(delta_text);
                }
                if let Some(usage) = extract_usage(chunk.usage.as_ref()) {
                    yield StreamDelta::Usage(usage);
                }
            }
        })
    }
}

fn extract_usage(usage: Option<&OpenAiUsage>) -> Option<TokenUsage> {
    let usage = usage?;
    let prompt_tokens = usage.prompt_tokens.max(0);
    let output_tokens = usage.completion_tokens.max(0);
    if prompt_tokens == 0 && output_tokens == 0 {
        return None;
    }
    Some(TokenUsage {
        prompt_tokens,
        output_tokens,
    })
}

fn classify_status_error(status: u16, body: &str, model: &str) -> OpenAiCompatibleError {
    let (message, err_type, code) = if let Ok(parsed) = serde_json::from_str::<OpenAiErrorEnvelope>(body) {
        let msg = if parsed.error.message.trim().is_empty() {
            truncate_error_body(body)
        } else {
            truncate_error_body(parsed.error.message.trim())
        };
        (msg, parsed.error.error_type, parsed.error.code.unwrap_or_default())
    } else {
        (truncate_error_body(body.trim()), String::new(), String::new())
    };

    if status == 401 || status == 403 || code == "invalid_api_key" {
        return OpenAiCompatibleError::InvalidApiKey { message };
    }
    if status == 404 || code == "model_not_found" {
        return OpenAiCompatibleError::ModelNotFound {
            model: model.to_owned(),
        };
    }
    if status == 429 || err_type == "rate_limit_exceeded" {
        return OpenAiCompatibleError::RateLimited { message };
    }
    if status == 503 || err_type == "server_error" {
        return OpenAiCompatibleError::HighDemand {
            model: model.to_owned(),
            message,
        };
    }

    OpenAiCompatibleError::HttpStatus { status, body: message }
}

fn classify_http_error(base_url: &str, model: &str, err: HttpError) -> OpenAiCompatibleError {
    match err {
        HttpError::Connection(ref conn) if conn.is_timeout() => OpenAiCompatibleError::Timeout {
            model: model.to_owned(),
            source: err,
        },
        HttpError::Status(response) => classify_status_error(response.status().as_u16(), &response.text(), model),
        other => OpenAiCompatibleError::Unreachable {
            base_url: base_url.to_owned(),
            source: other,
        },
    }
}
