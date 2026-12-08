use laravel::inertia;
use laravel::prelude::*;

use crate::http::handlers::settings;
use crate::models::{AiChunkCache, QuizExplanationCache, User};

pub async fn destroy(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    QuizExplanationCache::query()
        .filter(QuizExplanationCache::user_id.eq(user.id))
        .delete()
        .await?;

    AiChunkCache::query()
        .filter(AiChunkCache::user_id.eq(user.id))
        .delete()
        .await?;

    inertia::flash("toast", "AI response cache cleared.")?;

    Ok(redirect!(settings::edit))
}
