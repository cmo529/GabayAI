use std::fmt;

use laravel::auth::policy;
use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::config::services::{GoogleAiStudio, Ollama, OpenAiCompatible};
use crate::models::User;

pub const GLOBAL_AI_SETTING_SCOPE: &str = "global";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    #[default]
    Ollama,
    GoogleAiStudio,
    #[serde(rename = "openai_compatible")]
    OpenAiCompatible,
}

impl AiProvider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama",
            Self::GoogleAiStudio => "Google AI Studio",
            Self::OpenAiCompatible => "OpenAI-Compatible",
        }
    }
}

#[model]
pub struct AiSetting {
    pub id: u64,
    #[default]
    pub scope: String,
    #[default]
    pub ai_provider: AiProvider,
    #[default]
    pub ollama_base_url: String,
    #[default]
    pub default_model: String,
    #[default]
    pub ollama_tutor_model: String,
    #[serde(skip)]
    pub google_ai_api_key: Option<Encrypted<String>>,
    #[default]
    pub google_ai_default_model: String,
    #[default]
    pub google_ai_tutor_model: String,
    #[default]
    pub openai_base_url: String,
    #[serde(skip)]
    pub openai_api_key: Option<Encrypted<String>>,
    #[default]
    pub openai_default_model: String,
    #[default]
    pub openai_tutor_model: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone)]
pub struct ResolvedAiSettings {
    pub ai_provider: AiProvider,
    pub ollama_base_url: String,
    pub ollama_default_model: String,
    pub ollama_tutor_model: Option<String>,
    pub google_ai_default_model: String,
    pub google_ai_tutor_model: Option<String>,
    pub google_ai_api_key: Option<String>,
    pub has_saved_google_api_key: bool,
    pub has_env_google_api_key: bool,
    pub google_api_key_preview: Option<String>,
    pub openai_base_url: String,
    pub openai_default_model: String,
    pub openai_tutor_model: Option<String>,
    pub openai_api_key: Option<String>,
    pub has_saved_openai_api_key: bool,
    pub has_env_openai_api_key: bool,
    pub openai_api_key_preview: Option<String>,
}

impl fmt::Debug for ResolvedAiSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ResolvedAiSettings")
            .field("ai_provider", &self.ai_provider)
            .field("ollama_base_url", &self.ollama_base_url)
            .field("ollama_default_model", &self.ollama_default_model)
            .field("ollama_tutor_model", &self.ollama_tutor_model)
            .field("google_ai_default_model", &self.google_ai_default_model)
            .field("google_ai_tutor_model", &self.google_ai_tutor_model)
            .field(
                "google_ai_api_key",
                &self.google_ai_api_key.as_ref().map(|_| "[redacted]"),
            )
            .field("has_saved_google_api_key", &self.has_saved_google_api_key)
            .field("has_env_google_api_key", &self.has_env_google_api_key)
            .field("google_api_key_preview", &self.google_api_key_preview)
            .field("openai_base_url", &self.openai_base_url)
            .field("openai_default_model", &self.openai_default_model)
            .field("openai_tutor_model", &self.openai_tutor_model)
            .field("openai_api_key", &self.openai_api_key.as_ref().map(|_| "[redacted]"))
            .field("has_saved_openai_api_key", &self.has_saved_openai_api_key)
            .field("has_env_openai_api_key", &self.has_env_openai_api_key)
            .field("openai_api_key_preview", &self.openai_api_key_preview)
            .finish()
    }
}

impl ResolvedAiSettings {
    pub fn default_model_for(&self, provider: AiProvider) -> &str {
        match provider {
            AiProvider::Ollama => &self.ollama_default_model,
            AiProvider::GoogleAiStudio => &self.google_ai_default_model,
            AiProvider::OpenAiCompatible => &self.openai_default_model,
        }
    }

    pub fn tutor_model_for(&self, provider: AiProvider) -> &str {
        let custom = match provider {
            AiProvider::Ollama => self.ollama_tutor_model.as_deref(),
            AiProvider::GoogleAiStudio => self.google_ai_tutor_model.as_deref(),
            AiProvider::OpenAiCompatible => self.openai_tutor_model.as_deref(),
        };

        custom
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| self.default_model_for(provider))
    }

    pub fn active_default_model(&self) -> &str {
        self.default_model_for(self.ai_provider)
    }

    pub fn active_tutor_model(&self) -> &str {
        self.tutor_model_for(self.ai_provider)
    }

    pub fn has_google_api_key(&self) -> bool {
        self.google_ai_api_key.is_some()
    }

    pub fn has_openai_api_key(&self) -> bool {
        self.openai_api_key.is_some()
    }

    pub fn is_active_provider_configured(&self) -> bool {
        match self.ai_provider {
            AiProvider::Ollama => true,
            AiProvider::GoogleAiStudio => self.has_google_api_key(),
            AiProvider::OpenAiCompatible => {
                !self.openai_base_url.trim().is_empty() && !self.openai_default_model.trim().is_empty()
            }
        }
    }
}

impl AiSetting {
    pub async fn current() -> laravel::Result<Option<Self>> {
        Self::first_where(Self::scope.eq(GLOBAL_AI_SETTING_SCOPE)).await
    }

    pub async fn resolved() -> laravel::Result<ResolvedAiSettings> {
        let config = laravel::config();
        let ollama_defaults = config.section::<Ollama>();
        let google_defaults = config.section::<GoogleAiStudio>();
        let openai_defaults = config.section::<OpenAiCompatible>();
        let env_api_key = google_defaults.resolved_api_key();
        let has_env_google_api_key = env_api_key.is_some();
        let env_openai_key = openai_defaults.resolved_api_key();
        let has_env_openai_api_key = env_openai_key.is_some();

        if let Some(setting) = Self::current().await? {
            let saved_key = setting
                .google_ai_api_key
                .as_ref()
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            let has_saved_google_api_key = saved_key.is_some();
            let effective_key = saved_key.or(env_api_key);
            let google_api_key_preview = effective_key.as_deref().map(mask_api_key);

            let saved_openai_key = setting
                .openai_api_key
                .as_ref()
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            let has_saved_openai_api_key = saved_openai_key.is_some();
            let effective_openai_key = saved_openai_key.or(env_openai_key);
            let openai_api_key_preview = effective_openai_key.as_deref().map(mask_api_key);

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
            let ollama_tutor_model = non_empty_trimmed(&setting.ollama_tutor_model);
            let google_ai_default_model = if setting.google_ai_default_model.trim().is_empty() {
                google_defaults.default_model.clone()
            } else {
                setting.google_ai_default_model
            };
            let google_ai_tutor_model = non_empty_trimmed(&setting.google_ai_tutor_model);

            let openai_base_url = if setting.openai_base_url.trim().is_empty() {
                openai_defaults.base_url.clone()
            } else {
                setting.openai_base_url
            };
            let openai_default_model = if setting.openai_default_model.trim().is_empty() {
                openai_defaults.default_model.clone()
            } else {
                setting.openai_default_model
            };
            let openai_tutor_model =
                non_empty_trimmed(&setting.openai_tutor_model).or_else(|| openai_defaults.resolved_tutor_model());

            return Ok(ResolvedAiSettings {
                ai_provider: setting.ai_provider,
                ollama_base_url,
                ollama_default_model,
                ollama_tutor_model,
                google_ai_default_model,
                google_ai_tutor_model,
                google_ai_api_key: effective_key,
                has_saved_google_api_key,
                has_env_google_api_key,
                google_api_key_preview,
                openai_base_url,
                openai_default_model,
                openai_tutor_model,
                openai_api_key: effective_openai_key,
                has_saved_openai_api_key,
                has_env_openai_api_key,
                openai_api_key_preview,
            });
        }

        let google_api_key_preview = env_api_key.as_deref().map(mask_api_key);
        let openai_api_key_preview = env_openai_key.as_deref().map(mask_api_key);

        Ok(ResolvedAiSettings {
            ai_provider: AiProvider::Ollama,
            ollama_base_url: ollama_defaults.base_url.clone(),
            ollama_default_model: ollama_defaults.default_model.clone(),
            ollama_tutor_model: None,
            google_ai_default_model: google_defaults.default_model.clone(),
            google_ai_tutor_model: None,
            google_ai_api_key: env_api_key,
            has_saved_google_api_key: false,
            has_env_google_api_key,
            google_api_key_preview,
            openai_base_url: openai_defaults.base_url.clone(),
            openai_default_model: openai_defaults.default_model.clone(),
            openai_tutor_model: openai_defaults.resolved_tutor_model(),
            openai_api_key: env_openai_key,
            has_saved_openai_api_key: false,
            has_env_openai_api_key,
            openai_api_key_preview,
        })
    }
}

fn non_empty_trimmed(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

pub struct AiSettingPolicy;

#[policy]
impl AiSettingPolicy {
    pub fn manage(actor: &User) -> bool {
        actor.is_admin()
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
