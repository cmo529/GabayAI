use laravel::prelude::*;
use serde::Serialize;

use crate::models::{AiSetting, AiSettingPolicy, User};
use crate::services::google_ai_studio::{GoogleAiModel, GoogleAiStudioService};

#[laravel::input]
#[validate(authenticated)]
pub struct CheckGoogleAiInput {
    #[validate(max_length(512))]
    pub api_key: Option<String>,
}

#[derive(Serialize)]
pub struct GoogleAiHealthResponse {
    pub connected: bool,
    pub models: Vec<GoogleAiModel>,
    pub error: Option<String>,
    pub key_source: &'static str,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    google_ai: Inject<GoogleAiStudioService>,
    Valid(input): Valid<CheckGoogleAiInput>,
) -> laravel::Result<Json<GoogleAiHealthResponse>> {
    user.authorize(AiSettingPolicy::manage, ()).await?;

    let settings = AiSetting::resolved().await?;

    let submitted_key = input
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);

    let (api_key, key_source) = if let Some(key) = submitted_key {
        (Some(key), "input")
    } else if let Some(key) = settings.google_ai_api_key {
        let source = if settings.has_saved_google_api_key {
            "saved"
        } else {
            "env"
        };
        (Some(key), source)
    } else {
        (None, "none")
    };

    let Some(key) = api_key else {
        return Ok(Json(GoogleAiHealthResponse {
            connected: false,
            models: Vec::new(),
            error: Some(
                "No Google AI Studio API key provided. Enter an API key or configure GOOGLE_AI_STUDIO_API_KEY in .env."
                    .to_owned(),
            ),
            key_source,
        }));
    };

    match google_ai.list_models(&key).await {
        Ok(models) => Ok(Json(GoogleAiHealthResponse {
            connected: true,
            models,
            error: None,
            key_source,
        })),
        Err(err) => Ok(Json(GoogleAiHealthResponse {
            connected: false,
            models: Vec::new(),
            error: Some(err.to_string()),
            key_source,
        })),
    }
}
