use std::pin::Pin;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use laravel::errors::Status;
use laravel::http::client::{self, Backoff, Error as HttpError, StreamedResponse};
use laravel::prelude::*;
use laravel::stream::{Stream, TryStreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{GenerationMode, QuizQuestion};
use crate::services::ai::{
    CoverageGap, EXPLANATION_SYSTEM_PROMPT, GenerationOptions, ImageInput, QUIZ_SUMMARY_SYSTEM_PROMPT,
    QuizPerformanceItem, SHORT_ANSWER_GRADING_SYSTEM_PROMPT, ShortAnswerGradeResult, StreamDelta, SubmittedQuizAnswer,
    TokenUsage, TutorMessage, TutorRole, assess_lecture_quiz_quality, coverage_expansion_prompt, detect_coverage_gap,
    explanation_max_output_tokens, explanation_schema, explanation_user_prompt, invalid_json_retry_prompt,
    merge_chunk_materials, quality_refinement_retry_prompt, quiz_summary_max_output_tokens, quiz_summary_schema,
    quiz_summary_user_prompt, short_answer_grading_schema, short_answer_grading_user_prompt, strip_code_fences,
    study_material_photo_user_prompt_with_options, study_material_system_prompt_for,
    study_material_user_prompt_with_options, truncate_error_body, validate_and_normalize,
    validate_and_normalize_supplement,
};
pub use crate::services::ai::{GeneratedChunkMaterial, GeneratedFlashcard, GeneratedQuizQuestion};
use crate::services::study_analyzer::{ChunkAnalysisContext, SourceProfile, analyze_chunk_standalone};

#[derive(Debug, thiserror::Error, Status)]
pub enum OllamaError {
    #[error("Cannot reach Ollama at {base_url}. Ensure `ollama serve` is running.")]
    #[status(503)]
    Unreachable {
        base_url: String,
        #[source]
        source: HttpError,
    },

    #[error("Ollama timed out while generating with model `{model}`.")]
    #[status(504)]
    Timeout {
        model: String,
        #[source]
        source: HttpError,
    },

    #[error("Model `{model}` is not installed in Ollama. Run `ollama pull {model}` first.")]
    #[status(404)]
    ModelNotFound { model: String },

    #[error(
        "Ollama model `{model}` does not support image input. Choose a vision-capable model (such as gemma3, qwen2.5vl, or llama3.2-vision) or switch to Google AI Studio."
    )]
    #[status(422)]
    VisionNotSupported { model: String },

    #[error("Ollama model `{model}` is currently busy or overloaded: {message}")]
    #[status(503)]
    Overloaded { model: String, message: String },

    #[error("Ollama returned HTTP {status}: {body}")]
    #[status(502)]
    HttpStatus { status: u16, body: String },

    #[error("Ollama returned malformed JSON: {message}")]
    #[status(502)]
    MalformedJson { message: String },

    #[error("Ollama response failed validation: {reason}")]
    #[status(502)]
    InvalidContent { reason: String },

    #[error("Invalid Ollama base URL `{base_url}`")]
    #[status(422)]
    InvalidBaseUrl { base_url: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OllamaModel {
    pub name: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub modified_at: String,
}

#[derive(Deserialize)]
struct TagsResponse {
    #[serde(default)]
    models: Vec<OllamaModel>,
}

#[derive(Deserialize)]
struct ChatResponse {
    message: ChatMessage,
    #[serde(default)]
    prompt_eval_count: Option<i32>,
    #[serde(default)]
    eval_count: Option<i32>,
}

#[derive(Deserialize)]
struct ChatMessage {
    content: String,
}

#[derive(Deserialize)]
struct StreamChunkPayload {
    #[serde(default)]
    message: Option<ChatMessage>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    prompt_eval_count: Option<i32>,
    #[serde(default)]
    eval_count: Option<i32>,
}

#[derive(Clone, Default)]
pub struct OllamaService;

impl OllamaService {
    pub fn new() -> Self {
        Self
    }

    pub fn normalize_base_url(base_url: &str) -> Result<String, OllamaError> {
        let trimmed = base_url.trim().trim_end_matches('/');

        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return Err(OllamaError::InvalidBaseUrl {
                base_url: base_url.to_owned(),
            });
        }

        Ok(trimmed.to_owned())
    }

    pub async fn list_models(&self, base_url: &str) -> Result<Vec<OllamaModel>, OllamaError> {
        let base = Self::normalize_base_url(base_url)?;

        let response = client::base_url(&base)
            .accept_json()
            .timeout(5.seconds())
            .get("/api/tags")
            .await
            .map_err(|err| OllamaError::Unreachable {
                base_url: base.clone(),
                source: err,
            })?;

        if response.failed() {
            let status = response.status().as_u16();
            if status == 503 {
                return Err(classify_status_error(status, &response.text(), "ollama", false));
            }
            return Err(OllamaError::HttpStatus {
                status,
                body: truncate_error_body(&response.text()),
            });
        }

        let payload: TagsResponse = response.json().map_err(|err| OllamaError::MalformedJson {
            message: err.to_string(),
        })?;

        Ok(payload.models)
    }

    pub async fn generate_study_material(
        &self,
        base_url: &str,
        model: &str,
        chunk_text: &str,
        chunk_index: usize,
        total_chunks: usize,
        mode: GenerationMode,
    ) -> Result<GeneratedChunkMaterial, OllamaError> {
        let (material, _) = self
            .generate_study_material_with_usage(base_url, model, chunk_text, chunk_index, total_chunks, mode)
            .await?;
        Ok(material)
    }

    pub async fn generate_study_material_with_usage(
        &self,
        base_url: &str,
        model: &str,
        chunk_text: &str,
        chunk_index: usize,
        total_chunks: usize,
        mode: GenerationMode,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), OllamaError> {
        let context = analyze_chunk_standalone(chunk_text);
        self.generate_study_material_with_context_and_usage(
            base_url,
            model,
            chunk_text,
            chunk_index,
            total_chunks,
            mode,
            &context,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_study_material_with_context_and_usage(
        &self,
        base_url: &str,
        model: &str,
        chunk_text: &str,
        chunk_index: usize,
        total_chunks: usize,
        mode: GenerationMode,
        context: &ChunkAnalysisContext,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), OllamaError> {
        self.generate_study_material_with_options_and_usage(
            base_url,
            model,
            chunk_text,
            chunk_index,
            total_chunks,
            mode,
            context,
            &GenerationOptions::default(),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_study_material_with_options_and_usage(
        &self,
        base_url: &str,
        model: &str,
        chunk_text: &str,
        chunk_index: usize,
        total_chunks: usize,
        mode: GenerationMode,
        context: &ChunkAnalysisContext,
        options: &GenerationOptions,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), OllamaError> {
        let user_prompt =
            study_material_user_prompt_with_options(chunk_text, chunk_index, total_chunks, mode, context, options);
        let user_message = json!({ "role": "user", "content": user_prompt });
        self.execute_study_material_chat(
            base_url,
            model,
            user_message,
            mode,
            false,
            context.effective_profile(),
            Some((chunk_text, context)),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_study_material_from_images(
        &self,
        base_url: &str,
        model: &str,
        images: &[ImageInput],
        photo_start_index: usize,
        total_photos: usize,
        batch_index: usize,
        total_batches: usize,
        mode: GenerationMode,
    ) -> Result<GeneratedChunkMaterial, OllamaError> {
        let (material, _) = self
            .generate_study_material_from_images_with_usage(
                base_url,
                model,
                images,
                photo_start_index,
                total_photos,
                batch_index,
                total_batches,
                mode,
            )
            .await?;
        Ok(material)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_study_material_from_images_with_usage(
        &self,
        base_url: &str,
        model: &str,
        images: &[ImageInput],
        photo_start_index: usize,
        total_photos: usize,
        batch_index: usize,
        total_batches: usize,
        mode: GenerationMode,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), OllamaError> {
        self.generate_study_material_from_images_with_options_and_usage(
            base_url,
            model,
            images,
            photo_start_index,
            total_photos,
            batch_index,
            total_batches,
            mode,
            &GenerationOptions::default(),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_study_material_from_images_with_options_and_usage(
        &self,
        base_url: &str,
        model: &str,
        images: &[ImageInput],
        photo_start_index: usize,
        total_photos: usize,
        batch_index: usize,
        total_batches: usize,
        mode: GenerationMode,
        options: &GenerationOptions,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), OllamaError> {
        if images.is_empty() {
            return Err(OllamaError::InvalidContent {
                reason: "No photos provided for study material generation.".to_owned(),
            });
        }

        let user_prompt = study_material_photo_user_prompt_with_options(
            photo_start_index,
            images.len(),
            total_photos,
            batch_index,
            total_batches,
            mode,
            options,
        );
        let encoded_images: Vec<String> = images.iter().map(|img| STANDARD.encode(&img.bytes)).collect();
        let user_message = json!({
            "role": "user",
            "content": user_prompt,
            "images": encoded_images,
        });

        self.execute_study_material_chat(base_url, model, user_message, mode, true, SourceProfile::Mixed, None)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn execute_study_material_chat(
        &self,
        base_url: &str,
        model: &str,
        user_message: Value,
        mode: GenerationMode,
        has_images: bool,
        profile: SourceProfile,
        quality_check_input: Option<(&str, &ChunkAnalysisContext)>,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), OllamaError> {
        let base = Self::normalize_base_url(base_url)?;
        let timeout = laravel::config().section::<crate::config::services::Ollama>().timeout;

        let system_prompt = study_material_system_prompt_for(mode, profile);
        let schema = Self::study_material_schema(mode);

        let mut last_error: Option<OllamaError> = None;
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

            let response = client::base_url(&base)
                .accept_json()
                .timeout(timeout)
                .total_timeout(timeout)
                .retry(2, Backoff::exponential(500.milliseconds()))
                .retry_when(|err, _| matches!(err, HttpError::Connection(c) if !c.is_timeout()))
                .post("/api/chat")
                .json(json!({
                    "model": model,
                    "stream": false,
                    "format": schema,
                    "options": {
                        "temperature": temperature
                    },
                    "messages": messages,
                }))
                .await;

            let response = match response {
                Ok(resp) => resp,
                Err(err) => {
                    if let Some(base_result) = merge_base.or(fallback_valid) {
                        return Ok(base_result);
                    }
                    return Err(classify_http_error_with_images(&base, model, err, has_images));
                }
            };

            if response.failed() {
                if let Some(base_result) = merge_base.or(fallback_valid) {
                    return Ok(base_result);
                }
                return Err(classify_status_error(
                    response.status().as_u16(),
                    &response.text(),
                    model,
                    has_images,
                ));
            }

            let chat: ChatResponse = match response.json() {
                Ok(parsed) => parsed,
                Err(err) => {
                    last_error = Some(OllamaError::MalformedJson {
                        message: err.to_string(),
                    });
                    continue;
                }
            };

            let usage = extract_ollama_usage(chat.prompt_eval_count, chat.eval_count).unwrap_or_default();
            let raw_content = strip_code_fences(chat.message.content.trim());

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
                        Err(reason) => last_error = Some(OllamaError::InvalidContent { reason }),
                    }
                }
                Err(err) => {
                    last_error = Some(OllamaError::MalformedJson {
                        message: err.to_string(),
                    });
                }
            }
        }

        if let Some(base_result) = merge_base.or(fallback_valid) {
            return Ok(base_result);
        }

        Err(last_error.unwrap_or_else(|| OllamaError::InvalidContent {
            reason: "Model returned no usable study items".to_owned(),
        }))
    }

    pub async fn start_explanation_stream(
        &self,
        base_url: &str,
        model: &str,
        question: &QuizQuestion,
        answer: &SubmittedQuizAnswer,
    ) -> Result<StreamedResponse, OllamaError> {
        let base = Self::normalize_base_url(base_url)?;
        let prompt = explanation_user_prompt(question, answer);
        let is_correct = answer.is_correct_for(question);

        let response = client::base_url(&base)
            .accept_json()
            .timeout(90.seconds())
            .post("/api/chat")
            .json(json!({
                "model": model,
                "stream": true,
                "format": explanation_schema(is_correct),
                "options": {
                    "temperature": 0.2,
                    "num_predict": explanation_max_output_tokens(is_correct)
                },
                "messages": [
                    {
                        "role": "system",
                        "content": EXPLANATION_SYSTEM_PROMPT
                    },
                    { "role": "user", "content": prompt }
                ]
            }))
            .stream()
            .await
            .map_err(|err| classify_http_error(&base, model, err))?;

        if response.failed() {
            let status = response.status().as_u16();
            let body = match response.into_response().await {
                Ok(buffered) => buffered.text().into_owned(),
                Err(_) => "Ollama rejected streaming request".to_owned(),
            };

            return Err(classify_status_error(status, &body, model, false));
        }

        Ok(response)
    }

    pub async fn start_quiz_summary_stream(
        &self,
        base_url: &str,
        model: &str,
        deck_title: &str,
        items: &[QuizPerformanceItem],
    ) -> Result<StreamedResponse, OllamaError> {
        let base = Self::normalize_base_url(base_url)?;
        let has_correct = items.iter().any(|item| item.is_correct);
        let has_wrong = items.iter().any(|item| !item.is_correct);
        let prompt = quiz_summary_user_prompt(deck_title, items);

        let response = client::base_url(&base)
            .accept_json()
            .timeout(90.seconds())
            .post("/api/chat")
            .json(json!({
                "model": model,
                "stream": true,
                "format": quiz_summary_schema(has_correct, has_wrong),
                "options": {
                    "temperature": 0.3,
                    "num_predict": quiz_summary_max_output_tokens(has_correct, has_wrong)
                },
                "messages": [
                    {
                        "role": "system",
                        "content": QUIZ_SUMMARY_SYSTEM_PROMPT
                    },
                    { "role": "user", "content": prompt }
                ]
            }))
            .stream()
            .await
            .map_err(|err| classify_http_error(&base, model, err))?;

        if response.failed() {
            let status = response.status().as_u16();
            let body = match response.into_response().await {
                Ok(buffered) => buffered.text().into_owned(),
                Err(_) => "Ollama rejected streaming request".to_owned(),
            };

            return Err(classify_status_error(status, &body, model, false));
        }

        Ok(response)
    }

    pub async fn start_chat_stream(
        &self,
        base_url: &str,
        model: &str,
        system_prompt: &str,
        messages: &[TutorMessage],
    ) -> Result<StreamedResponse, OllamaError> {
        let base = Self::normalize_base_url(base_url)?;
        let mut payload_messages = Vec::with_capacity(1 + messages.len());
        payload_messages.push(json!({ "role": "system", "content": system_prompt }));
        for msg in messages {
            let role = match msg.role {
                TutorRole::User => "user",
                TutorRole::Assistant => "assistant",
            };
            payload_messages.push(json!({ "role": role, "content": msg.content }));
        }

        let response = client::base_url(&base)
            .accept_json()
            .timeout(90.seconds())
            .post("/api/chat")
            .json(json!({
                "model": model,
                "stream": true,
                "options": {
                    "temperature": 0.35,
                    "num_predict": 500
                },
                "messages": payload_messages,
            }))
            .stream()
            .await
            .map_err(|err| classify_http_error(&base, model, err))?;

        if response.failed() {
            let status = response.status().as_u16();
            let body = match response.into_response().await {
                Ok(buffered) => buffered.text().into_owned(),
                Err(_) => "Ollama rejected streaming request".to_owned(),
            };

            return Err(classify_status_error(status, &body, model, false));
        }

        Ok(response)
    }

    pub async fn grade_short_answer(
        &self,
        base_url: &str,
        model: &str,
        question: &QuizQuestion,
        submitted_answer: &str,
    ) -> Result<ShortAnswerGradeResult, OllamaError> {
        let base = Self::normalize_base_url(base_url)?;
        let prompt = short_answer_grading_user_prompt(question, submitted_answer);

        let response = client::base_url(&base)
            .accept_json()
            .timeout(30.seconds())
            .post("/api/chat")
            .json(json!({
                "model": model,
                "stream": false,
                "format": short_answer_grading_schema(),
                "options": {
                    "temperature": 0.0,
                    "num_predict": 120
                },
                "messages": [
                    { "role": "system", "content": SHORT_ANSWER_GRADING_SYSTEM_PROMPT },
                    { "role": "user", "content": prompt }
                ]
            }))
            .await
            .map_err(|err| classify_http_error(&base, model, err))?;

        if response.failed() {
            return Err(classify_status_error(
                response.status().as_u16(),
                &response.text(),
                model,
                false,
            ));
        }

        let chat: ChatResponse = response.json().map_err(|err| OllamaError::MalformedJson {
            message: err.to_string(),
        })?;
        let cleaned = strip_code_fences(chat.message.content.trim());
        serde_json::from_str::<ShortAnswerGradeResult>(cleaned).map_err(|err| OllamaError::MalformedJson {
            message: err.to_string(),
        })
    }

    pub fn into_text_deltas(response: StreamedResponse) -> Pin<Box<dyn Stream<Item = laravel::Result<String>> + Send>> {
        Self::decode_ndjson_stream(response.chunks())
    }

    pub fn into_stream_deltas(
        response: StreamedResponse,
    ) -> Pin<Box<dyn Stream<Item = laravel::Result<StreamDelta>> + Send>> {
        Self::decode_ndjson_stream_events(response.chunks())
    }

    pub fn decode_ndjson_stream<S, B, E>(chunks: S) -> Pin<Box<dyn Stream<Item = laravel::Result<String>> + Send>>
    where
        S: Stream<Item = Result<B, E>> + Send + Unpin + 'static,
        B: AsRef<[u8]> + Send + 'static,
        E: std::error::Error + Send + Sync + 'static,
    {
        Box::pin(laravel::stream::try_stream! {
            let mut events = Self::decode_ndjson_stream_events(chunks);

            while let Some(delta) = events.try_next().await? {
                if let StreamDelta::Text(text) = delta {
                    yield text;
                }
            }
        })
    }

    pub fn decode_ndjson_stream_events<S, B, E>(
        mut chunks: S,
    ) -> Pin<Box<dyn Stream<Item = laravel::Result<StreamDelta>> + Send>>
    where
        S: Stream<Item = Result<B, E>> + Send + Unpin + 'static,
        B: AsRef<[u8]> + Send + 'static,
        E: std::error::Error + Send + Sync + 'static,
    {
        Box::pin(laravel::stream::try_stream! {
            let mut buffer: Vec<u8> = Vec::new();

            while let Some(bytes) = chunks.try_next().await? {
                buffer.extend_from_slice(bytes.as_ref());

                while let Some(newline_pos) = buffer.iter().position(|&b| b == b'\n') {
                    let line_bytes: Vec<u8> = buffer.drain(..=newline_pos).collect();
                    let line = std::str::from_utf8(&line_bytes)?.trim();

                    if line.is_empty() {
                        continue;
                    }

                    let payload: StreamChunkPayload = serde_json::from_str(line)?;
                    if let Some(msg) = payload.message && !msg.content.is_empty() {
                        yield StreamDelta::Text(msg.content);
                    }
                    if let Some(usage) = extract_ollama_usage(payload.prompt_eval_count, payload.eval_count) {
                        yield StreamDelta::Usage(usage);
                    }
                    if payload.done {
                        return;
                    }
                }
            }

            let trailing = std::str::from_utf8(&buffer)?.trim();
            if !trailing.is_empty() {
                let payload: StreamChunkPayload = serde_json::from_str(trailing)?;
                if let Some(msg) = payload.message && !msg.content.is_empty() {
                    yield StreamDelta::Text(msg.content);
                }
                if let Some(usage) = extract_ollama_usage(payload.prompt_eval_count, payload.eval_count) {
                    yield StreamDelta::Usage(usage);
                }
            }
        })
    }

    pub fn study_material_schema(mode: GenerationMode) -> Value {
        let flashcards_schema = json!({
            "type": "array",
            "items": {
                "type": "object",
                "required": ["front", "back"],
                "additionalProperties": false,
                "properties": {
                    "front": { "type": "string", "minLength": 1 },
                    "back": { "type": "string", "minLength": 1 },
                    "hint": { "type": ["string", "null"] },
                    "explanation": { "type": ["string", "null"] }
                }
            }
        });

        let quiz_questions_schema = json!({
            "type": "array",
            "items": {
                "type": "object",
                "required": [
                    "question_type",
                    "question",
                    "rationale"
                ],
                "additionalProperties": false,
                "properties": {
                    "question_type": {
                        "type": "string",
                        "enum": ["single_choice", "multiple_select", "true_false", "matching", "short_answer"]
                    },
                    "question": { "type": "string", "minLength": 1 },
                    "options": {
                        "type": "array",
                        "maxItems": 6,
                        "items": { "type": "string", "minLength": 1 }
                    },
                    "correct_indices": {
                        "type": "array",
                        "maxItems": 6,
                        "items": {
                            "type": "integer",
                            "minimum": 0,
                            "maximum": 5
                        }
                    },
                    "matching_pairs": {
                        "type": "array",
                        "maxItems": 6,
                        "items": {
                            "type": "object",
                            "required": ["left", "right"],
                            "additionalProperties": false,
                            "properties": {
                                "left": { "type": "string", "minLength": 1 },
                                "right": { "type": "string", "minLength": 1 }
                            }
                        }
                    },
                    "accepted_answers": {
                        "type": "array",
                        "maxItems": 6,
                        "items": { "type": "string", "minLength": 1 }
                    },
                    "rationale": { "type": "string", "minLength": 1 }
                }
            }
        });

        let mut required = Vec::new();
        let mut properties = serde_json::Map::new();
        if mode.includes_flashcards() {
            required.push("flashcards");
            properties.insert("flashcards".to_owned(), flashcards_schema);
        }
        if mode.includes_quiz() {
            required.push("quiz_questions");
            properties.insert("quiz_questions".to_owned(), quiz_questions_schema);
        }

        json!({
            "type": "object",
            "required": required,
            "additionalProperties": false,
            "properties": properties
        })
    }
}

fn extract_ollama_usage(prompt_eval_count: Option<i32>, eval_count: Option<i32>) -> Option<TokenUsage> {
    let prompt_tokens = prompt_eval_count.unwrap_or(0).max(0);
    let output_tokens = eval_count.unwrap_or(0).max(0);
    if prompt_tokens == 0 && output_tokens == 0 {
        return None;
    }
    Some(TokenUsage {
        prompt_tokens,
        output_tokens,
    })
}

fn is_vision_unsupported_message(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("missing data required for image")
        || lower.contains("does not support image")
        || lower.contains("vision")
        || lower.contains("multimodal")
        || lower.contains("image input")
}

fn classify_status_error(status: u16, body: &str, model: &str, has_images: bool) -> OllamaError {
    if status == 404 {
        return OllamaError::ModelNotFound {
            model: model.to_owned(),
        };
    }

    if has_images && matches!(status, 400 | 500) && is_vision_unsupported_message(body) {
        return OllamaError::VisionNotSupported {
            model: model.to_owned(),
        };
    }

    let lower = body.to_ascii_lowercase();
    if status == 503 || lower.contains("overloaded") || lower.contains("high demand") || lower.contains("server busy") {
        let trimmed = truncate_error_body(body.trim());
        let message = if trimmed.is_empty() {
            "The local Ollama server is currently busy. Please try again shortly.".to_owned()
        } else {
            trimmed
        };
        return OllamaError::Overloaded {
            model: model.to_owned(),
            message,
        };
    }

    OllamaError::HttpStatus {
        status,
        body: truncate_error_body(body),
    }
}

fn classify_http_error(base_url: &str, model: &str, err: HttpError) -> OllamaError {
    classify_http_error_with_images(base_url, model, err, false)
}

fn classify_http_error_with_images(base_url: &str, model: &str, err: HttpError, has_images: bool) -> OllamaError {
    match err {
        HttpError::Connection(ref conn) if conn.is_timeout() => OllamaError::Timeout {
            model: model.to_owned(),
            source: err,
        },
        HttpError::Status(response) => {
            classify_status_error(response.status().as_u16(), &response.text(), model, has_images)
        }
        other => OllamaError::Unreachable {
            base_url: base_url.to_owned(),
            source: other,
        },
    }
}
