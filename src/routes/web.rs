use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::{LimitUploads, PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{
    account_deletions, account_exports, account_passwords, account_profiles, admin_ai_settings, admin_audit_logs,
    admin_password_reset_links, admin_user_sessions, admin_user_suspensions, admin_users, ai_cache, analytics,
    dashboard, deck_archives, deck_bookmarks, deck_card_exports, deck_card_imports, deck_clones, deck_generations,
    deck_imports, deck_merges, deck_prints, deck_retries, deck_share_links, deck_sources, deck_visibility, decks,
    due_study_sessions, flashcard_review_undos, flashcard_reviews, flashcard_tutor_messages, flashcards,
    google_ai_health, ollama_health, openai_health, password_resets, public_decks, quiz_answer_grades,
    quiz_explanations, quiz_questions, quiz_sessions, quiz_summaries, quiz_tutor_followups, registrations, sessions,
    settings, shared_decks, starred_flashcards, starred_quiz_questions, study_preferences, study_sessions, tags,
};

pub fn routes(route: &mut Router) {
    route.redirect("/", "/dashboard");

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
        route.get("/register", registrations::create);
        route
            .post("/register", registrations::store)
            .middleware(Throttle::per_minute(10).bucket("register"));
        route.get("/reset-password/{token}", password_resets::create);
        route
            .post("/reset-password", password_resets::store)
            .middleware(Throttle::per_minute(10).bucket("password-reset"));
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);

        route.get("/dashboard", dashboard::show);
        route.get("/analytics", analytics::show);
        route.get("/community", public_decks::index);
        route.get("/s/{token}", shared_decks::show);

        route.get("/decks/create", decks::create);
        route
            .post("/decks", decks::store)
            .middleware(LimitUploads::megabytes(50))
            .middleware(Throttle::per_minute(15).bucket("deck-generate"));
        route
            .post("/decks/import", deck_imports::store)
            .middleware(LimitUploads::megabytes(6));
        route.post("/decks/merge", deck_merges::store);
        route.get("/decks/{deck}", decks::show);
        route.put("/decks/{deck}", decks::update);
        route.patch("/decks/{deck}/visibility", deck_visibility::update);
        route.post("/decks/{deck}/archive", deck_archives::store);
        route.delete("/decks/{deck}/archive", deck_archives::destroy);
        route.post("/decks/{deck}/bookmark", deck_bookmarks::store);
        route.delete("/decks/{deck}/bookmark", deck_bookmarks::destroy);
        route.post("/decks/{deck}/share-link", deck_share_links::store);
        route.delete("/decks/{deck}/share-link", deck_share_links::destroy);
        route.post("/decks/{deck}/clones", deck_clones::store);
        route.delete("/decks/{deck}", decks::destroy);
        route
            .post("/decks/{deck}/retries", deck_retries::store)
            .middleware(Throttle::per_minute(15).bucket("deck-generate"));
        route
            .post("/decks/{deck}/sources", deck_sources::store)
            .middleware(LimitUploads::megabytes(50))
            .middleware(Throttle::per_minute(15).bucket("deck-generate"));
        route
            .post("/decks/{deck}/generations", deck_generations::store)
            .middleware(Throttle::per_minute(15).bucket("deck-generate"));
        route.get("/decks/{deck}/cards/export", deck_card_exports::show);
        route.get("/decks/{deck}/print", deck_prints::show);
        route
            .post("/decks/{deck}/cards/import", deck_card_imports::store)
            .middleware(LimitUploads::megabytes(6));

        route.post("/decks/{deck}/flashcards", flashcards::store);
        route.put("/flashcards/{flashcard}", flashcards::update);
        route.delete("/flashcards/{flashcard}", flashcards::destroy);
        route.post("/flashcards/{flashcard}/star", starred_flashcards::store);
        route.delete("/flashcards/{flashcard}/star", starred_flashcards::destroy);

        route.post("/decks/{deck}/quiz-questions", quiz_questions::store);
        route.put("/quiz-questions/{quiz_question}", quiz_questions::update);
        route.delete("/quiz-questions/{quiz_question}", quiz_questions::destroy);
        route.post("/quiz-questions/{quiz_question}/star", starred_quiz_questions::store);
        route.delete("/quiz-questions/{quiz_question}/star", starred_quiz_questions::destroy);

        route.get("/study/due", due_study_sessions::show);
        route.get("/decks/{deck}/study", study_sessions::show);
        route.post("/flashcards/{flashcard}/reviews", flashcard_reviews::store);
        route.post("/flashcards/{flashcard}/reviews/undo", flashcard_review_undos::store);
        route
            .post("/flashcards/{flashcard}/tutor", flashcard_tutor_messages::store)
            .middleware(Throttle::per_minute(30).bucket("ai-tutor"));

        route.get("/decks/{deck}/quiz", quiz_sessions::show);
        route.post("/decks/{deck}/quiz", quiz_sessions::store);
        route
            .post("/decks/{deck}/quiz/summaries", quiz_summaries::store)
            .middleware(Throttle::per_minute(15).bucket("ai-tutor"));
        route
            .post("/quiz-questions/{quiz_question}/explanations", quiz_explanations::store)
            .middleware(Throttle::per_minute(30).bucket("ai-tutor"));
        route
            .post(
                "/quiz-questions/{quiz_question}/tutor-followups",
                quiz_tutor_followups::store,
            )
            .middleware(Throttle::per_minute(30).bucket("ai-tutor"));
        route
            .post("/quiz-questions/{quiz_question}/grades", quiz_answer_grades::store)
            .middleware(Throttle::per_minute(30).bucket("ai-tutor"));

        route.post("/tags", tags::store);
        route.put("/tags/{tag}", tags::update);
        route.delete("/tags/{tag}", tags::destroy);

        route.get("/settings", settings::edit);
        route
            .get("/settings/export", account_exports::show)
            .middleware(Throttle::per_minute(5).bucket("account-export"));
        route.delete("/settings/account", account_deletions::destroy);
        route.put("/settings/profile", account_profiles::update);
        route.put("/settings/password", account_passwords::update);
        route.put("/settings/study-preferences", study_preferences::update);

        route.get("/admin/users", admin_users::index);
        route.post("/admin/users", admin_users::store);
        route.get("/admin/users/{user}", admin_users::show);
        route.patch("/admin/users/{user}/role", admin_users::update);
        route.post("/admin/users/{user}/suspension", admin_user_suspensions::store);
        route.delete("/admin/users/{user}/suspension", admin_user_suspensions::destroy);
        route.post(
            "/admin/users/{user}/password-reset-link",
            admin_password_reset_links::store,
        );
        route.delete("/admin/users/{user}/sessions", admin_user_sessions::destroy);
        route.get("/admin/audit-logs", admin_audit_logs::index);
        route.get("/admin/ai-settings", admin_ai_settings::edit);
        route.put("/admin/ai-settings", admin_ai_settings::update);
        route.delete("/admin/ai-settings/cache", ai_cache::destroy);
        route.get("/admin/ai-settings/ollama-models", ollama_health::index);
        route.post("/admin/ai-settings/google-ai-models", google_ai_health::store);
        route.post("/admin/ai-settings/openai-models", openai_health::store);
    });

    route
        .fallback(async || laravel::abort(404))
        .without_middleware::<PreventRequestForgery>();
}
