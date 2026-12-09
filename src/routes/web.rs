use laravel::auth::Authenticate;
use laravel::http::middleware::{LimitUploads, PreventRequestForgery};
use laravel::prelude::*;

use crate::http::handlers::{
    ai_cache, dashboard, deck_card_exports, deck_card_imports, deck_imports, deck_retries, decks, flashcard_reviews,
    google_ai_health, ollama_health, quiz_explanations, quiz_sessions, quiz_summaries, settings, study_sessions, tags,
};

pub fn routes(route: &mut Router) {
    route.redirect("/", "/dashboard");

    route.middleware(Authenticate).group(|route| {
        route.get("/dashboard", dashboard::show);

        route.get("/decks/create", decks::create);
        route
            .post("/decks", decks::store)
            .middleware(LimitUploads::megabytes(50));
        route
            .post("/decks/import", deck_imports::store)
            .middleware(LimitUploads::megabytes(6));
        route.get("/decks/{deck}", decks::show);
        route.put("/decks/{deck}", decks::update);
        route.delete("/decks/{deck}", decks::destroy);
        route.post("/decks/{deck}/retries", deck_retries::store);
        route.get("/decks/{deck}/cards/export", deck_card_exports::show);
        route
            .post("/decks/{deck}/cards/import", deck_card_imports::store)
            .middleware(LimitUploads::megabytes(6));

        route.get("/decks/{deck}/study", study_sessions::show);
        route.post("/flashcards/{flashcard}/reviews", flashcard_reviews::store);

        route.get("/decks/{deck}/quiz", quiz_sessions::show);
        route.post("/decks/{deck}/quiz", quiz_sessions::store);
        route.post("/decks/{deck}/quiz/summaries", quiz_summaries::store);
        route.post("/quiz-questions/{quiz_question}/explanations", quiz_explanations::store);

        route.post("/tags", tags::store);
        route.put("/tags/{tag}", tags::update);
        route.delete("/tags/{tag}", tags::destroy);

        route.get("/settings", settings::edit);
        route.put("/settings", settings::update);
        route.delete("/settings/ai-cache", ai_cache::destroy);
        route.get("/settings/ollama-models", ollama_health::index);
        route.post("/settings/google-ai-models", google_ai_health::store);
    });

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
