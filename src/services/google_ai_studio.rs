use std::pin::Pin;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use laravel::errors::Status;
use laravel::http::client::{self, Backoff, Error as HttpError, StreamedResponse};
use laravel::prelude::*;
use laravel::stream::{Stream, TryStreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::services::GoogleAiStudio;
use crate::models::{GenerationMode, QuizQuestion};
use crate::services::ai::{
    EXPLANATION_SYSTEM_PROMPT, ImageInput, QUIZ_SUMMARY_SYSTEM_PROMPT, QuizPerformanceItem, StreamDelta,
    SubmittedQuizAnswer, TokenUsage, explanation_max_output_tokens, explanation_schema, explanation_user_prompt,
    invalid_json_retry_prompt, quiz_summary_max_output_tokens, quiz_summary_schema, quiz_summary_user_prompt,
    strip_code_fences, study_material_photo_user_prompt, study_material_system_prompt, study_material_user_prompt,
    truncate_error_body, validate_and_normalize,
};
pub use crate::services::ai::{GeneratedChunkMaterial, GeneratedFlashcard, GeneratedQuizQuestion};

#[derive(Debug, thiserror::Error, Status)]
pub enum GoogleAiStudioError {
    #[error("Google AI Studio API key is not configured. Add your key in Settings or set GOOGLE_AI_STUDIO_API_KEY.")]
    #[status(422)]
    MissingApiKey,

    #[error("Google AI Studio rejected the API key: {message}")]
    #[status(401)]
    InvalidApiKey { message: String },

    #[error("Invalid Google AI Studio base URL `{base_url}`")]
    #[status(422)]
    InvalidBaseUrl { base_url: String },

    #[error("Invalid Google AI Studio model `{model}`")]
    #[status(422)]
    InvalidModel { model: String },

    #[error("Cannot reach Google AI Studio at {base_url}.")]
    #[status(503)]
    Unreachable {
        base_url: String,
        #[source]
        source: HttpError,
    },

    #[error("Google AI Studio timed out while generating with model `{model}`.")]
    #[status(504)]
    Timeout {
        model: String,
        #[source]
        source: HttpError,
    },

    #[error("Model `{model}` is not available in Google AI Studio.")]
    #[status(404)]
    ModelNotFound { model: String },

    #[error("Google AI Studio rate limit or quota exceeded: {message}")]
    #[status(429)]
    RateLimited { message: String },

    #[error("Model `{model}` is currently experiencing high demand: {message}")]
    #[status(503)]
    HighDemand { model: String, message: String },

    #[error("Google AI Studio returned HTTP {status}: {body}")]
    #[status(502)]
    HttpStatus { status: u16, body: String },

    #[error("Google AI Studio returned malformed JSON: {message}")]
    #[status(502)]
    MalformedJson { message: String },

    #[error("Google AI Studio response failed validation: {reason}")]
    #[status(502)]
    InvalidContent { reason: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GoogleAiModel {
    pub name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub input_token_limit: u32,
    #[serde(default)]
    pub output_token_limit: u32,
}

#[derive(Deserialize)]
struct ListModelsResponse {
    #[serde(default)]
    models: Vec<RawGoogleModel>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGoogleModel {
    name: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    input_token_limit: u32,
    #[serde(default)]
    output_token_limit: u32,
    #[serde(default)]
    supported_generation_methods: Vec<String>,
}

#[derive(Deserialize)]
struct GenerateContentResponse {
    #[serde(default)]
    candidates: Vec<Candidate>,
    #[serde(default, rename = "usageMetadata")]
    usage_metadata: Option<UsageMetadata>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsageMetadata {
    #[serde(default)]
    prompt_token_count: i32,
    #[serde(default)]
    candidates_token_count: i32,
    #[serde(default)]
    thoughts_token_count: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeminiTask {
    StudyMaterial,
    Explanation,
    QuizSummary,
}

#[derive(Deserialize)]
struct Candidate {
    #[serde(default)]
    content: Option<CandidateContent>,
}

#[derive(Deserialize)]
struct CandidateContent {
    #[serde(default)]
    parts: Vec<ContentPart>,
}

#[derive(Deserialize)]
struct ContentPart {
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    thought: Option<bool>,
}

#[derive(Deserialize)]
struct ApiErrorEnvelope {
    error: ApiErrorBody,
}

#[derive(Deserialize)]
struct ApiErrorBody {
    #[serde(default)]
    message: String,
    #[serde(default)]
    status: String,
}

#[derive(Clone, Default)]
pub struct GoogleAiStudioService;

impl GoogleAiStudioService {
    pub fn new() -> Self {
        Self
    }

    pub fn normalize_base_url(base_url: &str) -> Result<String, GoogleAiStudioError> {
        let trimmed = base_url.trim().trim_end_matches('/');

        if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
            return Err(GoogleAiStudioError::InvalidBaseUrl {
                base_url: base_url.to_owned(),
            });
        }

        Ok(trimmed.to_owned())
    }

    pub fn normalize_model_id(model: &str) -> Result<String, GoogleAiStudioError> {
        let trimmed = model.trim();
        let stripped = trimmed.strip_prefix("models/").unwrap_or(trimmed).trim();

        if stripped.is_empty()
            || !stripped
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
        {
            return Err(GoogleAiStudioError::InvalidModel {
                model: model.to_owned(),
            });
        }

        Ok(stripped.to_owned())
    }

    pub async fn list_models(&self, api_key: &str) -> Result<Vec<GoogleAiModel>, GoogleAiStudioError> {
        let key = require_api_key(api_key)?;
        let app_config = laravel::config();
        let config = app_config.section::<GoogleAiStudio>();
        let base = Self::normalize_base_url(&config.base_url)?;

        let response = client::base_url(&base)
            .header("x-goog-api-key", key)
            .accept_json()
            .timeout(10.seconds())
            .get("/v1beta/models")
            .query([("pageSize", 200)])
            .await
            .map_err(|err| classify_http_error(&base, "models.list", err))?;

        if response.failed() {
            return Err(classify_status_error(
                response.status().as_u16(),
                &response.text(),
                "models.list",
            ));
        }

        let payload: ListModelsResponse = response.json().map_err(|err| GoogleAiStudioError::MalformedJson {
            message: err.to_string(),
        })?;

        let models = payload
            .models
            .into_iter()
            .filter(is_supported_text_model)
            .map(|raw| {
                let name = raw.name.strip_prefix("models/").unwrap_or(&raw.name).to_owned();
                let display_name = if raw.display_name.trim().is_empty() {
                    name.clone()
                } else {
                    raw.display_name
                };

                GoogleAiModel {
                    name,
                    display_name,
                    description: raw.description,
                    input_token_limit: raw.input_token_limit,
                    output_token_limit: raw.output_token_limit,
                }
            })
            .collect();

        Ok(models)
    }

    pub fn thinking_config_for_model(model_id: &str, task: GeminiTask) -> Option<Value> {
        let normalized = model_id
            .trim()
            .strip_prefix("models/")
            .unwrap_or(model_id.trim())
            .to_ascii_lowercase();

        if normalized.starts_with("gemini-2.5-") {
            if normalized.contains("pro") {
                return Some(json!({ "thinkingBudget": 128 }));
            }
            return Some(json!({ "thinkingBudget": 0 }));
        }

        if normalized.starts_with("gemini-3") {
            let level =
                if normalized.contains("flash") && matches!(task, GeminiTask::Explanation | GeminiTask::QuizSummary) {
                    "MINIMAL"
                } else {
                    "LOW"
                };
            return Some(json!({ "thinkingLevel": level }));
        }

        None
    }

    pub async fn generate_study_material(
        &self,
        api_key: &str,
        model: &str,
        chunk_text: &str,
        chunk_index: usize,
        total_chunks: usize,
        mode: GenerationMode,
    ) -> Result<GeneratedChunkMaterial, GoogleAiStudioError> {
        let (material, _) = self
            .generate_study_material_with_usage(api_key, model, chunk_text, chunk_index, total_chunks, mode)
            .await?;
        Ok(material)
    }

    pub async fn generate_study_material_with_usage(
        &self,
        api_key: &str,
        model: &str,
        chunk_text: &str,
        chunk_index: usize,
        total_chunks: usize,
        mode: GenerationMode,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), GoogleAiStudioError> {
        let user_prompt = study_material_user_prompt(chunk_text, chunk_index, total_chunks, mode);
        self.execute_study_material_request(api_key, model, vec![json!({ "text": user_prompt })], mode)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn generate_study_material_from_images(
        &self,
        api_key: &str,
        model: &str,
        images: &[ImageInput],
        photo_start_index: usize,
        total_photos: usize,
        batch_index: usize,
        total_batches: usize,
        mode: GenerationMode,
    ) -> Result<GeneratedChunkMaterial, GoogleAiStudioError> {
        let (material, _) = self
            .generate_study_material_from_images_with_usage(
                api_key,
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
        api_key: &str,
        model: &str,
        images: &[ImageInput],
        photo_start_index: usize,
        total_photos: usize,
        batch_index: usize,
        total_batches: usize,
        mode: GenerationMode,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), GoogleAiStudioError> {
        if images.is_empty() {
            return Err(GoogleAiStudioError::InvalidContent {
                reason: "No photos provided for study material generation.".to_owned(),
            });
        }

        let prompt = study_material_photo_user_prompt(
            photo_start_index,
            images.len(),
            total_photos,
            batch_index,
            total_batches,
            mode,
        );

        let mut parts = Vec::with_capacity(1 + images.len() * 2);
        parts.push(json!({ "text": prompt }));

        for (offset, image) in images.iter().enumerate() {
            let photo_heading = match image.label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(label) => format!("Photo {} ({label}):", photo_start_index + offset + 1),
                None => format!("Photo {}:", photo_start_index + offset + 1),
            };
            parts.push(json!({ "text": photo_heading }));
            parts.push(json!({
                "inlineData": {
                    "mimeType": image.mime_type,
                    "data": STANDARD.encode(&image.bytes),
                }
            }));
        }

        self.execute_study_material_request(api_key, model, parts, mode).await
    }

    async fn execute_study_material_request(
        &self,
        api_key: &str,
        model: &str,
        initial_parts: Vec<Value>,
        mode: GenerationMode,
    ) -> Result<(GeneratedChunkMaterial, TokenUsage), GoogleAiStudioError> {
        let key = require_api_key(api_key)?;
        let model_id = Self::normalize_model_id(model)?;
        let app_config = laravel::config();
        let config = app_config.section::<GoogleAiStudio>();
        let base = Self::normalize_base_url(&config.base_url)?;
        let timeout = config.timeout;

        let system_prompt = study_material_system_prompt(mode);
        let schema = Self::study_material_schema(mode);
        let thinking_config = Self::thinking_config_for_model(&model_id, GeminiTask::StudyMaterial);
        let endpoint = format!("/v1beta/models/{model_id}:generateContent");
        let mut last_error: Option<GoogleAiStudioError> = None;

        for attempt in 0..2 {
            let mut contents = vec![json!({
                "role": "user",
                "parts": &initial_parts,
            })];

            if let Some(prev_err) = &last_error {
                contents.push(json!({
                    "role": "user",
                    "parts": [{ "text": invalid_json_retry_prompt(prev_err, mode) }],
                }));
            }

            let mut generation_config = serde_json::Map::new();
            generation_config.insert("temperature".to_owned(), json!(if attempt == 0 { 0.2 } else { 0.0 }));
            generation_config.insert("responseMimeType".to_owned(), json!("application/json"));
            generation_config.insert("responseJsonSchema".to_owned(), schema.clone());
            if let Some(ref thinking) = thinking_config {
                generation_config.insert("thinkingConfig".to_owned(), thinking.clone());
            }

            let response = client::base_url(&base)
                .header("x-goog-api-key", key)
                .accept_json()
                .timeout(timeout)
                .total_timeout(timeout)
                .retry(2, Backoff::exponential(500.milliseconds()))
                .retry_when(|err, _| match err {
                    HttpError::Connection(c) => !c.is_timeout(),
                    HttpError::Status(resp) => matches!(resp.status().as_u16(), 429 | 503),
                    _ => false,
                })
                .post(&endpoint)
                .json(json!({
                    "systemInstruction": {
                        "parts": [{ "text": system_prompt }]
                    },
                    "contents": contents,
                    "generationConfig": Value::Object(generation_config),
                }))
                .await
                .map_err(|err| classify_http_error(&base, &model_id, err))?;

            if response.failed() {
                return Err(classify_status_error(
                    response.status().as_u16(),
                    &response.text(),
                    &model_id,
                ));
            }

            let parsed: GenerateContentResponse = match response.json() {
                Ok(body) => body,
                Err(err) => {
                    last_error = Some(GoogleAiStudioError::MalformedJson {
                        message: err.to_string(),
                    });
                    continue;
                }
            };

            let usage = extract_usage(&parsed).unwrap_or_default();
            let raw_text = extract_candidate_text(&parsed);
            if raw_text.trim().is_empty() {
                last_error = Some(GoogleAiStudioError::InvalidContent {
                    reason: "Model returned an empty response candidate".to_owned(),
                });
                continue;
            }

            let raw_content = strip_code_fences(raw_text.trim());

            match serde_json::from_str::<GeneratedChunkMaterial>(raw_content) {
                Ok(material) => match validate_and_normalize(material, mode) {
                    Ok(valid) => return Ok((valid, usage)),
                    Err(reason) => last_error = Some(GoogleAiStudioError::InvalidContent { reason }),
                },
                Err(err) => {
                    last_error = Some(GoogleAiStudioError::MalformedJson {
                        message: err.to_string(),
                    });
                }
            }
        }

        Err(last_error.unwrap_or_else(|| GoogleAiStudioError::InvalidContent {
            reason: "Model returned no usable study items".to_owned(),
        }))
    }

    pub async fn start_explanation_stream(
        &self,
        api_key: &str,
        model: &str,
        question: &QuizQuestion,
        answer: &SubmittedQuizAnswer,
    ) -> Result<StreamedResponse, GoogleAiStudioError> {
        let key = require_api_key(api_key)?;
        let model_id = Self::normalize_model_id(model)?;
        let app_config = laravel::config();
        let config = app_config.section::<GoogleAiStudio>();
        let base = Self::normalize_base_url(&config.base_url)?;

        let prompt = explanation_user_prompt(question, answer);
        let is_correct = answer.is_correct_for(question);
        let endpoint = format!("/v1beta/models/{model_id}:streamGenerateContent");

        let mut generation_config = serde_json::Map::new();
        generation_config.insert("temperature".to_owned(), json!(0.2));
        generation_config.insert(
            "maxOutputTokens".to_owned(),
            json!(explanation_max_output_tokens(is_correct)),
        );
        generation_config.insert("responseMimeType".to_owned(), json!("application/json"));
        generation_config.insert("responseJsonSchema".to_owned(), explanation_schema(is_correct));
        if let Some(thinking) = Self::thinking_config_for_model(&model_id, GeminiTask::Explanation) {
            generation_config.insert("thinkingConfig".to_owned(), thinking);
        }

        let response = client::base_url(&base)
            .header("x-goog-api-key", key)
            .accept("text/event-stream")
            .timeout(90.seconds())
            .post(&endpoint)
            .query([("alt", "sse")])
            .json(json!({
                "systemInstruction": {
                    "parts": [{ "text": EXPLANATION_SYSTEM_PROMPT }]
                },
                "contents": [
                    {
                        "role": "user",
                        "parts": [{ "text": prompt }]
                    }
                ],
                "generationConfig": Value::Object(generation_config),
            }))
            .stream()
            .await
            .map_err(|err| classify_http_error(&base, &model_id, err))?;

        if response.failed() {
            let status = response.status().as_u16();
            let body = match response.into_response().await {
                Ok(buffered) => buffered.text().into_owned(),
                Err(_) => "Google AI Studio rejected streaming request".to_owned(),
            };

            return Err(classify_status_error(status, &body, &model_id));
        }

        Ok(response)
    }

    pub async fn start_quiz_summary_stream(
        &self,
        api_key: &str,
        model: &str,
        deck_title: &str,
        items: &[QuizPerformanceItem],
    ) -> Result<StreamedResponse, GoogleAiStudioError> {
        let key = require_api_key(api_key)?;
        let model_id = Self::normalize_model_id(model)?;
        let app_config = laravel::config();
        let config = app_config.section::<GoogleAiStudio>();
        let base = Self::normalize_base_url(&config.base_url)?;

        let has_correct = items.iter().any(|item| item.is_correct);
        let has_wrong = items.iter().any(|item| !item.is_correct);
        let prompt = quiz_summary_user_prompt(deck_title, items);
        let endpoint = format!("/v1beta/models/{model_id}:streamGenerateContent");

        let mut generation_config = serde_json::Map::new();
        generation_config.insert("temperature".to_owned(), json!(0.3));
        generation_config.insert(
            "maxOutputTokens".to_owned(),
            json!(quiz_summary_max_output_tokens(has_correct, has_wrong)),
        );
        generation_config.insert("responseMimeType".to_owned(), json!("application/json"));
        generation_config.insert(
            "responseJsonSchema".to_owned(),
            quiz_summary_schema(has_correct, has_wrong),
        );
        if let Some(thinking) = Self::thinking_config_for_model(&model_id, GeminiTask::QuizSummary) {
            generation_config.insert("thinkingConfig".to_owned(), thinking);
        }

        let response = client::base_url(&base)
            .header("x-goog-api-key", key)
            .accept("text/event-stream")
            .timeout(90.seconds())
            .post(&endpoint)
            .query([("alt", "sse")])
            .json(json!({
                "systemInstruction": {
                    "parts": [{ "text": QUIZ_SUMMARY_SYSTEM_PROMPT }]
                },
                "contents": [
                    {
                        "role": "user",
                        "parts": [{ "text": prompt }]
                    }
                ],
                "generationConfig": Value::Object(generation_config),
            }))
            .stream()
            .await
            .map_err(|err| classify_http_error(&base, &model_id, err))?;

        if response.failed() {
            let status = response.status().as_u16();
            let body = match response.into_response().await {
                Ok(buffered) => buffered.text().into_owned(),
                Err(_) => "Google AI Studio rejected streaming request".to_owned(),
            };

            return Err(classify_status_error(status, &body, &model_id));
        }

        Ok(response)
    }

    pub fn into_text_deltas(response: StreamedResponse) -> Pin<Box<dyn Stream<Item = laravel::Result<String>> + Send>> {
        Box::pin(laravel::stream::try_stream! {
            let mut events = Self::into_stream_deltas(response);

            while let Some(delta) = events.try_next().await? {
                if let StreamDelta::Text(text) = delta {
                    yield text;
                }
            }
        })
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

                let chunk: GenerateContentResponse = serde_json::from_str(data)?;
                let delta = extract_candidate_text(&chunk);
                if !delta.is_empty() {
                    yield StreamDelta::Text(delta);
                }
                if let Some(usage) = extract_usage(&chunk) {
                    yield StreamDelta::Usage(usage);
                }
            }
        })
    }

    pub fn study_material_schema(mode: GenerationMode) -> Value {
        // Omit `minLength` because Gemini's `responseJsonSchema` supports a defined JSON Schema subset...
        let flashcards_schema = json!({
            "type": "array",
            "items": {
                "type": "object",
                "required": ["front", "back"],
                "additionalProperties": false,
                "properties": {
                    "front": { "type": "string" },
                    "back": { "type": "string" },
                    "hint": { "anyOf": [{ "type": "string" }, { "type": "null" }] },
                    "explanation": { "anyOf": [{ "type": "string" }, { "type": "null" }] }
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
                        "enum": ["single_choice", "multiple_select", "true_false", "matching"]
                    },
                    "question": { "type": "string" },
                    "options": {
                        "type": "array",
                        "maxItems": 6,
                        "items": { "type": "string" }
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
                                "left": { "type": "string" },
                                "right": { "type": "string" }
                            }
                        }
                    },
                    "rationale": { "type": "string" }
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

fn require_api_key(api_key: &str) -> Result<&str, GoogleAiStudioError> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return Err(GoogleAiStudioError::MissingApiKey);
    }
    Ok(trimmed)
}

fn is_supported_text_model(model: &RawGoogleModel) -> bool {
    let supports_generate = model
        .supported_generation_methods
        .iter()
        .any(|method| method == "generateContent");
    if !supports_generate {
        return false;
    }

    let id = model
        .name
        .strip_prefix("models/")
        .unwrap_or(&model.name)
        .to_ascii_lowercase();

    !id.contains("embedding")
        && !id.contains("aqa")
        && !id.starts_with("imagen")
        && !id.starts_with("veo")
        && !id.contains("-tts")
        && !id.contains("-image")
        && !id.contains("robotics")
}

fn extract_usage(response: &GenerateContentResponse) -> Option<TokenUsage> {
    let meta = response.usage_metadata.as_ref()?;
    let prompt_tokens = meta.prompt_token_count.max(0);
    let output_tokens = meta
        .candidates_token_count
        .max(0)
        .saturating_add(meta.thoughts_token_count.max(0));
    if prompt_tokens == 0 && output_tokens == 0 {
        return None;
    }
    Some(TokenUsage {
        prompt_tokens,
        output_tokens,
    })
}

fn extract_candidate_text(response: &GenerateContentResponse) -> String {
    let Some(candidate) = response.candidates.first() else {
        return String::new();
    };
    let Some(content) = &candidate.content else {
        return String::new();
    };

    let mut combined = String::new();
    for part in &content.parts {
        // Skip model thinking blocks so internal reasoning never corrupts JSON or streams...
        if part.thought.unwrap_or(false) {
            continue;
        }
        if let Some(text) = &part.text {
            combined.push_str(text);
        }
    }

    combined
}

fn extract_google_error_message(body: &str) -> (String, String) {
    if let Ok(parsed) = serde_json::from_str::<ApiErrorEnvelope>(body) {
        let message = if parsed.error.message.trim().is_empty() {
            truncate_error_body(body)
        } else {
            truncate_error_body(parsed.error.message.trim())
        };
        return (message, parsed.error.status);
    }

    (truncate_error_body(body.trim()), String::new())
}

fn classify_status_error(status: u16, body: &str, model: &str) -> GoogleAiStudioError {
    let (message, api_status) = extract_google_error_message(body);
    let lower_body = body.to_ascii_lowercase();

    if status == 401
        || status == 403
        || (status == 400 && (lower_body.contains("api_key_invalid") || lower_body.contains("api key not valid")))
        || api_status == "UNAUTHENTICATED"
        || api_status == "PERMISSION_DENIED"
    {
        return GoogleAiStudioError::InvalidApiKey { message };
    }

    if status == 404 {
        return GoogleAiStudioError::ModelNotFound {
            model: model.to_owned(),
        };
    }

    if status == 429 || api_status == "RESOURCE_EXHAUSTED" {
        return GoogleAiStudioError::RateLimited { message };
    }

    if status == 503
        || api_status == "UNAVAILABLE"
        || lower_body.contains("high demand")
        || lower_body.contains("overloaded")
    {
        let resolved_message = if message.is_empty() {
            "Spikes in demand are usually temporary. Please try again shortly.".to_owned()
        } else {
            message
        };
        return GoogleAiStudioError::HighDemand {
            model: model.to_owned(),
            message: resolved_message,
        };
    }

    GoogleAiStudioError::HttpStatus { status, body: message }
}

fn classify_http_error(base_url: &str, model: &str, err: HttpError) -> GoogleAiStudioError {
    match err {
        HttpError::Connection(ref conn) if conn.is_timeout() => GoogleAiStudioError::Timeout {
            model: model.to_owned(),
            source: err,
        },
        HttpError::Status(response) => classify_status_error(response.status().as_u16(), &response.text(), model),
        other => GoogleAiStudioError::Unreachable {
            base_url: base_url.to_owned(),
            source: other,
        },
    }
}
