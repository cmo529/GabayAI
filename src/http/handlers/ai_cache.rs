use laravel::inertia;
use laravel::prelude::*;
use serde_json::json;

use crate::actions::audit::AuditEntry;
use crate::http::handlers::admin_ai_settings;
use crate::models::{AiChunkCache, AiSettingPolicy, AuditCategory, AuditSeverity, QuizExplanationCache, User};

pub async fn destroy(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    user.authorize(AiSettingPolicy::manage, ()).await?;

    let explanation_cleared = QuizExplanationCache::query().delete().await?;
    let chunk_cleared = AiChunkCache::query().delete().await?;

    AuditEntry::new(
        "admin.ai_cache_cleared",
        AuditCategory::Admin,
        format!(
            "{} cleared global AI response cache ({} explanation, {} chunk entries)",
            user.email, explanation_cleared, chunk_cleared
        ),
    )
    .severity(AuditSeverity::Warning)
    .actor(&user)
    .target("ai_cache", "global", "Global AI Response Cache")
    .request(&request)
    .metadata(json!({
        "explanation_entries_cleared": explanation_cleared,
        "chunk_entries_cleared": chunk_cleared,
    }))
    .record()
    .await?;

    inertia::flash("toast", "Global AI response cache cleared.")?;

    Ok(redirect!(admin_ai_settings::edit))
}
