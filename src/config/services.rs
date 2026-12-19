use laravel::config::Section;
use laravel::time::ExactDuration;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct Ollama {
    #[env("OLLAMA_BASE_URL", default = "http://localhost:11434")]
    pub base_url: String,

    #[env("OLLAMA_DEFAULT_MODEL", default = "llama3.2")]
    pub default_model: String,

    #[env("OLLAMA_TIMEOUT", seconds, default = 180)]
    pub timeout: ExactDuration,
}

#[derive(Debug, Clone, Section)]
pub struct GoogleAiStudio {
    #[env("GOOGLE_AI_STUDIO_BASE_URL", default = "https://generativelanguage.googleapis.com")]
    pub base_url: String,

    #[env("GOOGLE_AI_STUDIO_API_KEY")]
    pub api_key: Option<String>,

    #[env("GEMINI_API_KEY")]
    pub gemini_api_key: Option<String>,

    #[env("GOOGLE_AI_STUDIO_DEFAULT_MODEL", default = "gemini-2.5-flash")]
    pub default_model: String,

    #[env("GOOGLE_AI_STUDIO_TIMEOUT", seconds, default = 120)]
    pub timeout: ExactDuration,
}

impl GoogleAiStudio {
    pub fn resolved_api_key(&self) -> Option<String> {
        self.api_key
            .as_deref()
            .or(self.gemini_api_key.as_deref())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    }
}

#[derive(Debug, Clone, Section)]
pub struct OpenAiCompatible {
    #[env("OPENAI_COMPATIBLE_BASE_URL", default = "https://api.openai.com/v1")]
    pub base_url: String,

    #[env("OPENAI_COMPATIBLE_API_KEY")]
    pub api_key: Option<String>,

    #[env("OPENAI_COMPATIBLE_DEFAULT_MODEL", default = "gpt-4o-mini")]
    pub default_model: String,

    #[env("OPENAI_COMPATIBLE_TUTOR_MODEL")]
    pub tutor_model: Option<String>,

    #[env("OPENAI_COMPATIBLE_TIMEOUT", seconds, default = 120)]
    pub timeout: ExactDuration,
}

impl OpenAiCompatible {
    pub fn resolved_api_key(&self) -> Option<String> {
        self.api_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    }

    pub fn resolved_tutor_model(&self) -> Option<String> {
        self.tutor_model
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    }
}
