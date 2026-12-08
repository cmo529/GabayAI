use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::Serialize;

use crate::models::{AiChunkCache, AiProvider, QuizExplanationCache, User, UserSetting};
use crate::services::google_ai_studio::{GoogleAiModel, GoogleAiStudioService};
use crate::services::ollama::{OllamaModel, OllamaService};

#[derive(Serialize)]
pub struct TokenCacheStats {
    pub explanation_entries: u64,
    pub explanation_hits: i64,
    pub chunk_entries: u64,
    pub chunk_hits: i64,
    pub estimated_tokens_saved: i64,
}

#[derive(Serialize)]
pub struct ProviderProbeStatus {
    pub ollama_checked: bool,
    pub connected: bool,
    pub models: Vec<OllamaModel>,
    pub connection_error: Option<String>,
    pub google_checked: bool,
    pub google_connected: bool,
    pub google_models: Vec<GoogleAiModel>,
    pub google_connection_error: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSettingsInput {
    pub ai_provider: AiProvider,
    #[validate(required, url("http", "https"), max_length(255))]
    pub ollama_base_url: String,
    #[validate(required, max_length(120))]
    pub default_model: String,
    #[validate(required, max_length(120))]
    pub google_ai_default_model: String,
    #[validate(max_length(512))]
    pub google_ai_api_key: Option<String>,
    pub clear_google_api_key: Option<bool>,
}

pub async fn edit(
    Authenticated(user): Authenticated<User>,
    ollama: Inject<OllamaService>,
    google_ai: Inject<GoogleAiStudioService>,
) -> laravel::Result<Page> {
    let (settings, token_cache_stats) =
        tokio::try_join!(UserSetting::resolved_for_user(user.id), load_token_cache_stats(user.id),)?;
    let probe_provider = settings.ai_provider;
    let probe_ollama_url = settings.ollama_base_url.clone();
    let probe_google_key = settings.google_ai_api_key.clone();
    let ollama_service = (*ollama).clone();
    let google_service = (*google_ai).clone();

    Ok(inertia::render(
        "Settings/Edit",
        props! {
            ai_provider => settings.ai_provider,
            ollama_base_url => settings.ollama_base_url,
            default_model => settings.ollama_default_model,
            google_ai_default_model => settings.google_ai_default_model,
            has_saved_google_api_key => settings.has_saved_google_api_key,
            has_env_google_api_key => settings.has_env_google_api_key,
            google_api_key_preview => settings.google_api_key_preview,
            token_cache_stats,
            provider_status => inertia::defer(async move || {
                probe_active_provider(
                    probe_provider,
                    &probe_ollama_url,
                    probe_google_key.as_deref(),
                    &ollama_service,
                    &google_service,
                )
                .await
            }),
        },
    ))
}

async fn load_token_cache_stats(user_id: u64) -> laravel::Result<TokenCacheStats> {
    let (explanation_rows, chunk_rows) = tokio::try_join!(
        QuizExplanationCache::query()
            .filter(QuizExplanationCache::user_id.eq(user_id))
            .get(),
        AiChunkCache::query().filter(AiChunkCache::user_id.eq(user_id)).get(),
    )?;

    let explanation_entries = explanation_rows.len() as u64;
    let chunk_entries = chunk_rows.len() as u64;
    let mut explanation_hits: i64 = 0;
    let mut chunk_hits: i64 = 0;
    let mut estimated_tokens_saved: i64 = 0;

    for row in explanation_rows {
        let hits = i64::from(row.hit_count.max(0));
        explanation_hits = explanation_hits.saturating_add(hits);
        if hits > 0 {
            let recorded = i64::from(row.prompt_tokens.max(0)).saturating_add(i64::from(row.output_tokens.max(0)));
            let per_hit = if recorded > 0 {
                recorded
            } else {
                (row.explanation.chars().count() as i64 / 4).max(40) + 120
            };
            estimated_tokens_saved = estimated_tokens_saved.saturating_add(per_hit.saturating_mul(hits));
        }
    }

    for row in chunk_rows {
        let hits = i64::from(row.hit_count.max(0));
        chunk_hits = chunk_hits.saturating_add(hits);
        if hits > 0 {
            let recorded = i64::from(row.prompt_tokens.max(0)).saturating_add(i64::from(row.output_tokens.max(0)));
            let per_hit = if recorded > 0 { recorded } else { 600 };
            estimated_tokens_saved = estimated_tokens_saved.saturating_add(per_hit.saturating_mul(hits));
        }
    }

    Ok(TokenCacheStats {
        explanation_entries,
        explanation_hits,
        chunk_entries,
        chunk_hits,
        estimated_tokens_saved,
    })
}

async fn probe_active_provider(
    provider: AiProvider,
    ollama_base_url: &str,
    google_api_key: Option<&str>,
    ollama: &OllamaService,
    google_ai: &GoogleAiStudioService,
) -> laravel::Result<ProviderProbeStatus> {
    let (ollama_checked, connected, models, connection_error) = if provider == AiProvider::Ollama {
        match ollama.list_models(ollama_base_url).await {
            Ok(models) => (true, true, models, None),
            Err(err) => (true, false, Vec::new(), Some(err.to_string())),
        }
    } else {
        (false, false, Vec::new(), None)
    };

    let (google_checked, google_connected, google_models, google_connection_error) =
        if provider == AiProvider::GoogleAiStudio {
            if let Some(api_key) = google_api_key {
                match google_ai.list_models(api_key).await {
                    Ok(models) => (true, true, models, None),
                    Err(err) => (true, false, Vec::new(), Some(err.to_string())),
                }
            } else {
                (
                    true,
                    false,
                    Vec::new(),
                    Some("Add a Google AI Studio API key below or set GOOGLE_AI_STUDIO_API_KEY in .env.".to_owned()),
                )
            }
        } else {
            (false, false, Vec::new(), None)
        };

    Ok(ProviderProbeStatus {
        ollama_checked,
        connected,
        models,
        connection_error,
        google_checked,
        google_connected,
        google_models,
        google_connection_error,
    })
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<UpdateSettingsInput>,
) -> laravel::Result<Redirect> {
    let normalized_url = input.ollama_base_url.trim().trim_end_matches('/').to_owned();
    let default_model = input.default_model.trim().to_owned();
    let google_ai_default_model = input.google_ai_default_model.trim().to_owned();
    let clear_key = input.clear_google_api_key.unwrap_or(false);
    let submitted_key = input
        .google_ai_api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);

    if let Some(mut existing) = UserSetting::first_where(UserSetting::user_id.eq(user.id)).await? {
        if clear_key {
            update!(existing {
                ai_provider: input.ai_provider,
                ollama_base_url: normalized_url,
                default_model,
                google_ai_default_model,
                google_ai_api_key: None::<String>,
            })
            .await?;
        } else if let Some(new_key) = submitted_key {
            update!(existing {
                ai_provider: input.ai_provider,
                ollama_base_url: normalized_url,
                default_model,
                google_ai_default_model,
                google_ai_api_key: Some(new_key),
            })
            .await?;
        } else {
            update!(existing {
                ai_provider: input.ai_provider,
                ollama_base_url: normalized_url,
                default_model,
                google_ai_default_model,
            })
            .await?;
        }
    } else {
        let initial_key = if clear_key { None } else { submitted_key };

        create!(UserSetting {
            user: &user,
            ai_provider: input.ai_provider,
            ollama_base_url: normalized_url,
            default_model,
            google_ai_default_model,
            google_ai_api_key: initial_key,
        })
        .await?;
    }

    inertia::flash("toast", "AI provider settings saved.")?;

    Ok(redirect!(edit))
}
