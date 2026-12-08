use std::fmt;

use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::config::services::{GoogleAiStudio, Ollama};
use crate::models::User;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    #[default]
    Ollama,
    GoogleAiStudio,
}

impl AiProvider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
            Self::GoogleAiStudio => "Google AI Studio",
        }
    }
}

#[model]
pub struct UserSetting {
    pub id: u64,
    pub user_id: u64,
    #[default]
    pub ai_provider: AiProvider,
    #[default]
    pub ollama_base_url: String,
    #[default]
    pub default_model: String,
    #[serde(skip)]
    pub google_ai_api_key: Option<Encrypted<String>>,
    #[default]
    pub google_ai_default_model: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[derive(Clone)]
pub struct ResolvedAiSettings {
    pub ai_provider: AiProvider,
    pub ollama_base_url: String,
    pub ollama_default_model: String,
    pub google_ai_default_model: String,
    pub google_ai_api_key: Option<String>,
    pub has_saved_google_api_key: bool,
    pub has_env_google_api_key: bool,
    pub google_api_key_preview: Option<String>,
}

impl fmt::Debug for ResolvedAiSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedAiSettings")
            .field("ai_provider", &self.ai_provider)
            .field("ollama_base_url", &self.ollama_base_url)
            .field("ollama_default_model", &self.ollama_default_model)
            .field("google_ai_default_model", &self.google_ai_default_model)
            .field(
                "google_ai_api_key",
                &self.google_ai_api_key.as_ref().map(|_| "[redacted]"),
            )
            .field("has_saved_google_api_key", &self.has_saved_google_api_key)
            .field("has_env_google_api_key", &self.has_env_google_api_key)
            .field("google_api_key_preview", &self.google_api_key_preview)
            .finish()
    }
}

impl ResolvedAiSettings {
    pub fn default_model_for(&self, provider: AiProvider) -> &str {
        match provider {
            AiProvider::Ollama => &self.ollama_default_model,
            AiProvider::GoogleAiStudio => &self.google_ai_default_model,
        }
    }

    pub fn active_default_model(&self) -> &str {
        self.default_model_for(self.ai_provider)
    }

    pub fn has_google_api_key(&self) -> bool {
        self.google_ai_api_key.is_some()
    }
}

impl UserSetting {
    pub async fn resolved_for_user(user_id: u64) -> laravel::Result<ResolvedAiSettings> {
        let config = laravel::config();
        let ollama_defaults = config.section::<Ollama>();
        let google_defaults = config.section::<GoogleAiStudio>();
        let env_api_key = google_defaults.resolved_api_key();
        let has_env_google_api_key = env_api_key.is_some();

        if let Some(setting) = Self::first_where(Self::user_id.eq(user_id)).await? {
            let saved_key = setting
                .google_ai_api_key
                .as_ref()
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            let has_saved_google_api_key = saved_key.is_some();
            let effective_key = saved_key.or(env_api_key);
            let google_api_key_preview = effective_key.as_deref().map(mask_api_key);

            let ollama_base_url = if setting.ollama_base_url.trim().is_empty() {
                ollama_defaults.base_url.clone()
            } else {
                setting.ollama_base_url
            };
            let ollama_default_model = if setting.default_model.trim().is_empty() {
                ollama_defaults.default_model.clone()
            } else {
                setting.default_model
            };
            let google_ai_default_model = if setting.google_ai_default_model.trim().is_empty() {
                google_defaults.default_model.clone()
            } else {
                setting.google_ai_default_model
            };

            return Ok(ResolvedAiSettings {
                ai_provider: setting.ai_provider,
                ollama_base_url,
                ollama_default_model,
                google_ai_default_model,
                google_ai_api_key: effective_key,
                has_saved_google_api_key,
                has_env_google_api_key,
                google_api_key_preview,
            });
        }

        let google_api_key_preview = env_api_key.as_deref().map(mask_api_key);

        Ok(ResolvedAiSettings {
            ai_provider: AiProvider::Ollama,
            ollama_base_url: ollama_defaults.base_url.clone(),
            ollama_default_model: ollama_defaults.default_model.clone(),
            google_ai_default_model: google_defaults.default_model.clone(),
            google_ai_api_key: env_api_key,
            has_saved_google_api_key: false,
            has_env_google_api_key,
            google_api_key_preview,
        })
    }
}

pub fn mask_api_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return "••••••••".to_owned();
    }

    let prefix: String = chars.iter().take(4).collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}••••{suffix}")
}
