use laravel::prelude::*;
use serde::Serialize;

use crate::models::{AiSetting, AiSettingPolicy, User};
use crate::services::openai_compatible::{OpenAiCompatibleService, OpenAiModel};

#[laravel::input]
#[validate(authenticated)]
pub struct CheckOpenAiInput {
    #[validate(required, url("http", "https"), max_length(255))]
    pub base_url: String,
    #[validate(max_length(512))]
    pub api_key: Option<String>,
}

#[derive(Serialize)]
pub struct OpenAiHealthResponse {
    pub connected: bool,
    pub models: Vec<OpenAiModel>,
    pub error: Option<String>,
    pub key_source: &'static str,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    openai: Inject<OpenAiCompatibleService>,
    Valid(input): Valid<CheckOpenAiInput>,
) -> laravel::Result<Json<OpenAiHealthResponse>> {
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
    } else if let Some(key) = settings.openai_api_key {
        let source = if settings.has_saved_openai_api_key {
            "saved"
        } else {
            "env"
        };
        (Some(key), source)
    } else {
        (None, "none")
    };

    match openai.list_models(&input.base_url, api_key.as_deref()).await {
        Ok(models) => Ok(Json(OpenAiHealthResponse {
            connected: true,
            models,
            error: None,
            key_source,
        })),
        Err(err) => Ok(Json(OpenAiHealthResponse {
            connected: false,
            models: Vec::new(),
            error: Some(err.to_string()),
            key_source,
        })),
    }
}
