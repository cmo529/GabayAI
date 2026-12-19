use std::collections::HashSet;

use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str as laravel_str;
use laravel::validation::invalid;

use crate::http::handlers::shared_decks;
use crate::models::{Deck, DeckPolicy, QuizQuestion, QuizSessionLog, StarredQuizQuestion, User};

const RECENT_SESSION_LIMIT: u64 = 20;

#[laravel::query]
pub struct QuizQuery {
    pub mode: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreQuizSessionInput {
    #[validate(min_value(1))]
    pub total_questions: i32,
    #[validate(min_value(0))]
    pub correct_count: i32,
    #[validate(min_value(0))]
    pub wrong_count: i32,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
    Query(query): Query<QuizQuery>,
    session: Session,
) -> laravel::Result<Page> {
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    let (mut questions, session_logs, starred_quiz_question_ids) = tokio::try_join!(
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(deck.id))
            .order_by(QuizQuestion::source_chunk_index.asc())
            .order_by(QuizQuestion::id.asc())
            .get(),
        QuizSessionLog::query()
            .filter(QuizSessionLog::user_id.eq(user.id) & QuizSessionLog::deck_id.eq(deck.id))
            .order_by(QuizSessionLog::completed_at.desc())
            .order_by(QuizSessionLog::id.desc())
            .limit(RECENT_SESSION_LIMIT)
            .get(),
        StarredQuizQuestion::ids_for_user_in_deck(user.id, deck.id),
    )?;

    let starred_set: HashSet<u64> = starred_quiz_question_ids.iter().copied().collect();
    let quiz_mode = if query.mode.as_deref() == Some("starred") {
        questions.retain(|q| starred_set.contains(&q.id));
        "starred"
    } else {
        "all"
    };

    shuffle_slice(&mut questions);

    Ok(inertia::render(
        "Quiz/Show",
        props! {
            deck,
            questions,
            session_logs,
            quiz_mode,
            starred_quiz_question_ids,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
    session: Session,
    Valid(input): Valid<StoreQuizSessionInput>,
) -> laravel::Result<Created<QuizSessionLog>> {
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    if input.correct_count.saturating_add(input.wrong_count) != input.total_questions {
        invalid!(correct_count => "Correct and wrong counts must add up to total questions.");
    }

    let score_percent = ((f64::from(input.correct_count) / f64::from(input.total_questions)) * 100.0).round() as i16;

    let log = create!(QuizSessionLog {
        user: &user,
        deck: &deck,
        total_questions: input.total_questions,
        correct_count: input.correct_count,
        wrong_count: input.wrong_count,
        score_percent,
        completed_at: laravel::now().timestamp(),
    })
    .await?;

    Ok(Created(log))
}

fn shuffle_slice<T>(items: &mut [T]) {
    if items.len() < 2 {
        return;
    }

    let mut state = seed_from_os();

    for i in (1..items.len()).rev() {
        let j = (next_u64(&mut state) as usize) % (i + 1);
        items.swap(i, j);
    }
}

fn seed_from_os() -> u64 {
    let entropy = laravel_str::random(32);
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;

    for byte in entropy.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }

    hash
}

fn next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
