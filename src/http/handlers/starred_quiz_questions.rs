use laravel::model::create;
use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::shared_decks;
use crate::models::{Deck, DeckPolicy, QuizQuestion, StarredQuizQuestion, User};

#[derive(Serialize)]
pub struct StarredQuizQuestionResponse {
    pub quiz_question_id: u64,
    pub starred: bool,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    quiz_question: QuizQuestion,
    session: Session,
) -> laravel::Result<Json<StarredQuizQuestionResponse>> {
    let deck = Deck::find_or_fail(quiz_question.deck_id).await?;
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    StarredQuizQuestion::first_or_create(
        StarredQuizQuestion::user_id.eq(user.id) & StarredQuizQuestion::quiz_question_id.eq(quiz_question.id),
        create!(StarredQuizQuestion {
            user: &user,
            quiz_question: &quiz_question,
        }),
    )
    .await?;

    Ok(Json(StarredQuizQuestionResponse {
        quiz_question_id: quiz_question.id,
        starred: true,
    }))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    quiz_question: QuizQuestion,
    session: Session,
) -> laravel::Result<Json<StarredQuizQuestionResponse>> {
    let deck = Deck::find_or_fail(quiz_question.deck_id).await?;
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    StarredQuizQuestion::query()
        .filter(StarredQuizQuestion::user_id.eq(user.id) & StarredQuizQuestion::quiz_question_id.eq(quiz_question.id))
        .delete()
        .await?;

    Ok(Json(StarredQuizQuestionResponse {
        quiz_question_id: quiz_question.id,
        starred: false,
    }))
}
