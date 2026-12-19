use laravel::prelude::*;
use serde::Serialize;

use crate::models::{AiSetting, AiSettingPolicy, User};
use crate::services::ollama::{OllamaModel, OllamaService};

#[laravel::query]
pub struct OllamaHealthQuery {
    #[validate(url("http", "https"))]
    pub base_url: Option<String>,
}

#[derive(Serialize)]
pub struct OllamaHealthResponse {
    pub connected: bool,
    pub base_url: String,
    pub models: Vec<OllamaModel>,
    pub error: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<OllamaHealthQuery>,
    ollama: Inject<OllamaService>,
) -> laravel::Result<Json<OllamaHealthResponse>> {
    user.authorize(AiSettingPolicy::manage, ()).await?;

    let settings = AiSetting::resolved().await?;
    let target_url = query.base_url.unwrap_or(settings.ollama_base_url);

    match ollama.list_models(&target_url).await {
        Ok(models) => Ok(Json(OllamaHealthResponse {
            connected: true,
            base_url: target_url,
            models,
            error: None,
        })),
        Err(err) => Ok(Json(OllamaHealthResponse {
            connected: false,
            base_url: target_url,
            models: Vec::new(),
            error: Some(err.to_string()),
        })),
    }
}
