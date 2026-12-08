use std::collections::HashMap;

use laravel::broadcast::Channel;
use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::events::DeckGenerationProgressed;
use crate::models::{AiProvider, Deck, DeckStatus, Flashcard, ReviewLog, Tag, User};

#[derive(Serialize)]
pub struct DeckSummary {
    pub id: u64,
    pub tag_id: Option<u64>,
    pub tag_name: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub ai_provider: AiProvider,
    pub model_name: String,
    pub status: DeckStatus,
    pub total_chunks: i32,
    pub completed_chunks: i32,
    pub error_message: Option<String>,
    pub total_cards: u64,
    pub due_cards: u64,
    pub quiz_count: u64,
    pub updated_at: laravel::time::Timestamp,
}

#[derive(Serialize)]
pub struct DashboardStats {
    pub total_decks: u64,
    pub total_due_cards: u64,
    pub reviewed_today: u64,
}

#[laravel::auth::page(home)]
pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let user_id = user.id;
    let user_channel = Channel::private(format!("users.{user_id}.decks"))?;

    Ok(inertia::render(
        "Dashboard",
        props! {
            decks => inertia::lazy(async move || load_deck_summaries(user_id).await)
                .live(inertia::on_channel::<DeckGenerationProgressed>(user_channel.clone()))
                .throttle(500.milliseconds()),
            tags => inertia::lazy(async move || Tag::list_for_user(user_id).await),
            stats => inertia::defer(async move || load_stats(user_id).await)
                .live(inertia::on_channel::<DeckGenerationProgressed>(user_channel)),
        },
    ))
}

#[derive(db::FromRow)]
struct DeckDueCount {
    deck_id: i64,
    due_count: i64,
}

async fn load_deck_summaries(user_id: u64) -> laravel::Result<Vec<DeckSummary>> {
    let now = laravel::now().timestamp();

    let decks = Deck::query()
        .filter(Deck::user_id.eq(user_id))
        .with(Deck::tag)
        .with_count((Deck::flashcards, Deck::quiz_questions))
        .order_by(Deck::created_at.desc())
        .order_by(Deck::id.desc())
        .get()
        .await?;

    let deck_ids: Vec<u64> = decks.iter().map(|deck| deck.id).collect();
    let mut due_by_deck: HashMap<u64, u64> = HashMap::with_capacity(deck_ids.len());

    if !deck_ids.is_empty() {
        let rows: Vec<DeckDueCount> = db::query!(
            "SELECT deck_id, COUNT(*) AS due_count \
             FROM flashcards \
             WHERE deck_id IN ({...deck_ids}) AND next_review_at <= {now} \
             GROUP BY deck_id"
        )
        .select_as()
        .await?;

        for row in rows {
            if let (Ok(deck_id), Ok(due_count)) = (u64::try_from(row.deck_id), u64::try_from(row.due_count)) {
                due_by_deck.insert(deck_id, due_count);
            }
        }
    }

    let summaries = decks
        .into_iter()
        .map(|deck| {
            let due_cards = due_by_deck.get(&deck.id).copied().unwrap_or(0);
            let tag_name = deck.tag.as_ref().map(|tag| tag.name.clone());
            DeckSummary {
                id: deck.id,
                tag_id: deck.tag_id,
                tag_name,
                title: deck.title,
                description: deck.description,
                ai_provider: deck.ai_provider,
                model_name: deck.model_name,
                status: deck.status,
                total_chunks: deck.total_chunks,
                completed_chunks: deck.completed_chunks,
                error_message: deck.error_message,
                total_cards: deck.flashcards.count(),
                due_cards,
                quiz_count: deck.quiz_questions.count(),
                updated_at: deck.updated_at,
            }
        })
        .collect();

    Ok(summaries)
}

async fn load_stats(user_id: u64) -> laravel::Result<DashboardStats> {
    let now = laravel::now();
    let now_ts = now.timestamp();
    let start_of_today = now.start_of_day()?.timestamp();

    let (deck_ids, reviewed_today) = tokio::try_join!(
        Deck::query().filter(Deck::user_id.eq(user_id)).pluck(Deck::id),
        ReviewLog::query()
            .filter(ReviewLog::user_id.eq(user_id) & ReviewLog::reviewed_at.ge(start_of_today))
            .count(),
    )?;

    let total_decks = deck_ids.len() as u64;

    let total_due_cards = if deck_ids.is_empty() {
        0
    } else {
        Flashcard::query()
            .filter(Flashcard::deck_id.is_in(&deck_ids) & Flashcard::next_review_at.le(now_ts))
            .count()
            .await?
    };

    Ok(DashboardStats {
        total_decks,
        total_due_cards,
        reviewed_today,
    })
}
