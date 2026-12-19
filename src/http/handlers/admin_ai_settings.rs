use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::AuditEntry;
use crate::models::{
    AiProvider, AiSetting, AiSettingPolicy, AuditCategory, AuditSeverity, GLOBAL_AI_SETTING_SCOPE, User,
};
use crate::services::google_ai_studio::{GoogleAiModel, GoogleAiStudioService};
use crate::services::ollama::{OllamaModel, OllamaService};
use crate::services::openai_compatible::{OpenAiCompatibleService, OpenAiModel};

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
    pub openai_checked: bool,
    pub openai_connected: bool,
    pub openai_models: Vec<OpenAiModel>,
    pub openai_connection_error: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateAiSettingsInput {
    pub ai_provider: AiProvider,
    #[validate(required, url("http", "https"), max_length(255))]
    pub ollama_base_url: String,
    #[validate(required, max_length(120))]
    pub default_model: String,
    #[validate(max_length(120))]
    pub ollama_tutor_model: Option<String>,
    #[validate(required, max_length(120))]
    pub google_ai_default_model: String,
    #[validate(max_length(120))]
    pub google_ai_tutor_model: Option<String>,
    #[validate(max_length(512))]
    pub google_ai_api_key: Option<String>,
    pub clear_google_api_key: Option<bool>,
    #[validate(url("http", "https"), max_length(255))]
    pub openai_base_url: Option<String>,
    #[validate(max_length(120))]
    pub openai_default_model: Option<String>,
    #[validate(max_length(120))]
    pub openai_tutor_model: Option<String>,
    #[validate(max_length(512))]
    pub openai_api_key: Option<String>,
    pub clear_openai_api_key: Option<bool>,
}

pub async fn edit(
    Authenticated(user): Authenticated<User>,
    ollama: Inject<OllamaService>,
    google_ai: Inject<GoogleAiStudioService>,
    openai: Inject<OpenAiCompatibleService>,
) -> laravel::Result<Page> {
    user.authorize(AiSettingPolicy::manage, ()).await?;

    let (settings, token_cache_stats) = tokio::try_join!(AiSetting::resolved(), load_token_cache_stats())?;
    let probe_provider = settings.ai_provider;
    let probe_ollama_url = settings.ollama_base_url.clone();
    let probe_google_key = settings.google_ai_api_key.clone();
    let probe_openai_url = settings.openai_base_url.clone();
    let probe_openai_key = settings.openai_api_key.clone();
    let ollama_service = (*ollama).clone();
    let google_service = (*google_ai).clone();
    let openai_service = (*openai).clone();

    Ok(inertia::render(
        "Admin/AiSettings",
        props! {
            ai_provider => settings.ai_provider,
            ollama_base_url => settings.ollama_base_url,
            default_model => settings.ollama_default_model,
            ollama_tutor_model => settings.ollama_tutor_model.unwrap_or_default(),
            google_ai_default_model => settings.google_ai_default_model,
            google_ai_tutor_model => settings.google_ai_tutor_model.unwrap_or_default(),
            has_saved_google_api_key => settings.has_saved_google_api_key,
            has_env_google_api_key => settings.has_env_google_api_key,
            google_api_key_preview => settings.google_api_key_preview,
            openai_base_url => settings.openai_base_url,
            openai_default_model => settings.openai_default_model,
            openai_tutor_model => settings.openai_tutor_model.unwrap_or_default(),
            has_saved_openai_api_key => settings.has_saved_openai_api_key,
            has_env_openai_api_key => settings.has_env_openai_api_key,
            openai_api_key_preview => settings.openai_api_key_preview,
            token_cache_stats,
            provider_status => inertia::defer(async move || {
                probe_active_provider(
                    probe_provider,
                    &probe_ollama_url,
                    probe_google_key.as_deref(),
                    &probe_openai_url,
                    probe_openai_key.as_deref(),
                    &ollama_service,
                    &google_service,
                    &openai_service,
                )
                .await
            }),
        },
    ))
}

#[derive(db::FromRow)]
struct CacheAggregateRow {
    entries: i64,
    hits: i64,
    estimated_saved: i64,
}

async fn load_token_cache_stats() -> laravel::Result<TokenCacheStats> {
    let (explanation_stats, chunk_stats) = tokio::try_join!(
        db::query!(
            "SELECT \
                COUNT(*) AS entries, \
                COALESCE(SUM(CASE WHEN hit_count > 0 THEN hit_count ELSE 0 END), 0) AS hits, \
                COALESCE(SUM( \
                    CASE WHEN hit_count > 0 THEN \
                        (CASE \
                            WHEN MAX(prompt_tokens, 0) + MAX(output_tokens, 0) > 0 \
                                THEN MAX(prompt_tokens, 0) + MAX(output_tokens, 0) \
                            ELSE MAX(LENGTH(explanation) / 4, 40) + 120 \
                        END) * hit_count \
                    ELSE 0 END \
                ), 0) AS estimated_saved \
             FROM quiz_explanation_caches"
        )
        .select_as::<CacheAggregateRow>(),
        db::query!(
            "SELECT \
                COUNT(*) AS entries, \
                COALESCE(SUM(CASE WHEN hit_count > 0 THEN hit_count ELSE 0 END), 0) AS hits, \
                COALESCE(SUM( \
                    CASE WHEN hit_count > 0 THEN \
                        (CASE \
                            WHEN MAX(prompt_tokens, 0) + MAX(output_tokens, 0) > 0 \
                                THEN MAX(prompt_tokens, 0) + MAX(output_tokens, 0) \
                            ELSE 600 \
                        END) * hit_count \
                    ELSE 0 END \
                ), 0) AS estimated_saved \
             FROM ai_chunk_caches"
        )
        .select_as::<CacheAggregateRow>(),
    )?;

    let explanation = explanation_stats.into_iter().next().unwrap_or(CacheAggregateRow {
        entries: 0,
        hits: 0,
        estimated_saved: 0,
    });
    let chunk = chunk_stats.into_iter().next().unwrap_or(CacheAggregateRow {
        entries: 0,
        hits: 0,
        estimated_saved: 0,
    });

    Ok(TokenCacheStats {
        explanation_entries: u64::try_from(explanation.entries).unwrap_or(0),
        explanation_hits: explanation.hits,
        chunk_entries: u64::try_from(chunk.entries).unwrap_or(0),
        chunk_hits: chunk.hits,
        estimated_tokens_saved: explanation.estimated_saved.saturating_add(chunk.estimated_saved),
    })
}

#[allow(clippy::too_many_arguments)]
async fn probe_active_provider(
    provider: AiProvider,
    ollama_base_url: &str,
    google_api_key: Option<&str>,
    openai_base_url: &str,
    openai_api_key: Option<&str>,
    ollama: &OllamaService,
    google_ai: &GoogleAiStudioService,
    openai: &OpenAiCompatibleService,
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

    let (openai_checked, openai_connected, openai_models, openai_connection_error) =
        if provider == AiProvider::OpenAiCompatible {
            match openai.list_models(openai_base_url, openai_api_key).await {
                Ok(models) => (true, true, models, None),
                Err(err) => (true, false, Vec::new(), Some(err.to_string())),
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
        openai_checked,
        openai_connected,
        openai_models,
        openai_connection_error,
    })
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<UpdateAiSettingsInput>,
) -> laravel::Result<Redirect> {
    user.authorize(AiSettingPolicy::manage, ()).await?;

    let defaults = AiSetting::resolved().await?;
    let normalized_url = input.ollama_base_url.trim().trim_end_matches('/').to_owned();
    let default_model = input.default_model.trim().to_owned();
    let ollama_tutor_model = input
        .ollama_tutor_model
        .as_deref()
        .map(str::trim)
        .map(str::to_owned)
        .unwrap_or_else(|| defaults.ollama_tutor_model.unwrap_or_default());
    let google_ai_default_model = input.google_ai_default_model.trim().to_owned();
    let google_ai_tutor_model = input
        .google_ai_tutor_model
        .as_deref()
        .map(str::trim)
        .map(str::to_owned)
        .unwrap_or_else(|| defaults.google_ai_tutor_model.unwrap_or_default());
    let clear_key = input.clear_google_api_key.unwrap_or(false);
    let submitted_key = input
        .google_ai_api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let key_updated = submitted_key.is_some();

    let openai_base_url = input
        .openai_base_url
        .as_deref()
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or(defaults.openai_base_url);
    let openai_default_model = input
        .openai_default_model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or(defaults.openai_default_model);
    let openai_tutor_model = input
        .openai_tutor_model
        .as_deref()
        .map(str::trim)
        .map(str::to_owned)
        .unwrap_or_else(|| defaults.openai_tutor_model.unwrap_or_default());
    let clear_openai_key = input.clear_openai_api_key.unwrap_or(false);
    let submitted_openai_key = input
        .openai_api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let openai_key_updated = submitted_openai_key.is_some();

    let mut previous_provider: Option<AiProvider> = None;

    if let Some(mut existing) = AiSetting::current().await? {
        previous_provider = Some(existing.ai_provider);
        let next_google_key = if clear_key {
            None
        } else if let Some(new_key) = submitted_key {
            Some(new_key)
        } else {
            existing.google_ai_api_key.as_ref().map(|k| k.as_str().to_owned())
        };
        let next_openai_key = if clear_openai_key {
            None
        } else if let Some(new_key) = submitted_openai_key {
            Some(new_key)
        } else {
            existing.openai_api_key.as_ref().map(|k| k.as_str().to_owned())
        };

        update!(existing {
            ai_provider: input.ai_provider,
            ollama_base_url: normalized_url.clone(),
            default_model: default_model.clone(),
            ollama_tutor_model: ollama_tutor_model.clone(),
            google_ai_default_model: google_ai_default_model.clone(),
            google_ai_tutor_model: google_ai_tutor_model.clone(),
            google_ai_api_key: next_google_key,
            openai_base_url: openai_base_url.clone(),
            openai_default_model: openai_default_model.clone(),
            openai_tutor_model: openai_tutor_model.clone(),
            openai_api_key: next_openai_key,
        })
        .await?;
    } else {
        let initial_key = if clear_key { None } else { submitted_key };
        let initial_openai_key = if clear_openai_key { None } else { submitted_openai_key };

        create!(AiSetting {
            scope: GLOBAL_AI_SETTING_SCOPE,
            ai_provider: input.ai_provider,
            ollama_base_url: normalized_url.clone(),
            default_model: default_model.clone(),
            ollama_tutor_model: ollama_tutor_model.clone(),
            google_ai_default_model: google_ai_default_model.clone(),
            google_ai_tutor_model: google_ai_tutor_model.clone(),
            google_ai_api_key: initial_key,
            openai_base_url: openai_base_url.clone(),
            openai_default_model: openai_default_model.clone(),
            openai_tutor_model: openai_tutor_model.clone(),
            openai_api_key: initial_openai_key,
        })
        .await?;
    }

    AuditEntry::new(
        "admin.ai_settings_updated",
        AuditCategory::Admin,
        format!(
            "{} updated global AI settings (provider: {})",
            user.email,
            input.ai_provider.label()
        ),
    )
    .severity(AuditSeverity::Warning)
    .actor(&user)
    .target("ai_setting", GLOBAL_AI_SETTING_SCOPE, "Global AI Settings")
    .request(input.request())
    .metadata(json!({
        "ai_provider": input.ai_provider,
        "previous_provider": previous_provider,
        "ollama_base_url": normalized_url,
        "default_model": default_model,
        "ollama_tutor_model": ollama_tutor_model,
        "google_ai_default_model": google_ai_default_model,
        "google_ai_tutor_model": google_ai_tutor_model,
        "google_api_key_updated": key_updated,
        "google_api_key_cleared": clear_key,
        "openai_base_url": openai_base_url,
        "openai_default_model": openai_default_model,
        "openai_tutor_model": openai_tutor_model,
        "openai_api_key_updated": openai_key_updated,
        "openai_api_key_cleared": clear_openai_key,
    }))
    .record()
    .await?;

    inertia::flash("toast", "Global AI settings saved.")?;

    Ok(redirect!(edit))
}
