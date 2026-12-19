use std::collections::HashSet;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::ZonedDateTime;

use crate::http::handlers::shared_decks;
use crate::models::{DailyLimitStatus, Deck, DeckPolicy, Flashcard, FlashcardProgress, StarredFlashcard, User};

#[laravel::query]
pub struct StudyQuery {
    #[default = false]
    pub all: bool,
    pub mode: Option<String>,
}

pub fn is_hard_or_lapsed(card: &Flashcard) -> bool {
    card.ease_factor < 2.2 || card.repetitions == 0 || card.interval_days <= 1
}

pub fn is_new_card(card: &Flashcard) -> bool {
    card.last_reviewed_at.is_none() && card.repetitions == 0
}

pub async fn apply_daily_limits_to_due_cards(
    user: &User,
    due_cards: Vec<Flashcard>,
    now: ZonedDateTime,
) -> laravel::Result<(Vec<Flashcard>, DailyLimitStatus)> {
    let has_limits = user.daily_new_limit.is_some() || user.daily_review_limit.is_some();
    if !has_limits {
        return Ok((
            due_cards,
            DailyLimitStatus {
                new_limit: None,
                review_limit: None,
                new_studied_today: 0,
                reviews_studied_today: 0,
                hidden_by_limit: 0,
            },
        ));
    }

    let start_of_today = now.start_of_day()?.timestamp();
    let (new_studied_today, reviews_studied_today) =
        FlashcardProgress::daily_usage_for_user(user.id, start_of_today).await?;

    let mut review_cards = Vec::new();
    let mut new_cards = Vec::new();
    for card in due_cards {
        if is_new_card(&card) {
            new_cards.push(card);
        } else {
            review_cards.push(card);
        }
    }

    review_cards.sort_by(|a, b| a.next_review_at.cmp(&b.next_review_at).then_with(|| a.id.cmp(&b.id)));
    new_cards.sort_by(|a, b| a.next_review_at.cmp(&b.next_review_at).then_with(|| a.id.cmp(&b.id)));

    let total_due_before_limit = review_cards.len() + new_cards.len();

    if let Some(limit) = user.daily_review_limit {
        let remaining_reviews = (limit.max(0) as u64).saturating_sub(reviews_studied_today) as usize;
        review_cards.truncate(remaining_reviews);
    }

    if let Some(limit) = user.daily_new_limit {
        let remaining_new = (limit.max(0) as u64).saturating_sub(new_studied_today) as usize;
        new_cards.truncate(remaining_new);
    }

    let mut combined = Vec::with_capacity(review_cards.len() + new_cards.len());
    combined.extend(review_cards);
    combined.extend(new_cards);

    let hidden_by_limit = total_due_before_limit.saturating_sub(combined.len()) as u64;

    Ok((
        combined,
        DailyLimitStatus {
            new_limit: user.daily_new_limit,
            review_limit: user.daily_review_limit,
            new_studied_today,
            reviews_studied_today,
            hidden_by_limit,
        },
    ))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
    Query(query): Query<StudyQuery>,
    session: Session,
) -> laravel::Result<Page> {
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    let now_dt = laravel::now();
    let now = now_dt.timestamp();
    let (all_cards, starred_flashcard_ids) = tokio::try_join!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(deck.id))
            .order_by(Flashcard::id.asc())
            .get(),
        StarredFlashcard::ids_for_user_in_deck(user.id, deck.id),
    )?;

    let total_cards = all_cards.len() as u64;
    let mut resolved_cards = FlashcardProgress::apply_for_user(user.id, &deck, all_cards, now).await?;
    let starred_set: HashSet<u64> = starred_flashcard_ids.iter().copied().collect();

    let (study_mode, daily_limits) = if query.mode.as_deref() == Some("hard") {
        resolved_cards.retain(is_hard_or_lapsed);
        resolved_cards.sort_by(|a, b| a.next_review_at.cmp(&b.next_review_at).then_with(|| a.id.cmp(&b.id)));
        ("hard", None)
    } else if query.mode.as_deref() == Some("starred") {
        resolved_cards.retain(|card| starred_set.contains(&card.id));
        resolved_cards.sort_by(|a, b| a.next_review_at.cmp(&b.next_review_at).then_with(|| a.id.cmp(&b.id)));
        ("starred", None)
    } else if query.all {
        resolved_cards.sort_by(|a, b| a.next_review_at.cmp(&b.next_review_at).then_with(|| a.id.cmp(&b.id)));
        ("all", None)
    } else {
        resolved_cards.retain(|card| card.next_review_at <= now);
        let (limited_cards, status) = apply_daily_limits_to_due_cards(&user, resolved_cards, now_dt).await?;
        resolved_cards = limited_cards;
        ("due", Some(status))
    };

    let session_title = deck.title.clone();

    Ok(inertia::render(
        "Study/Show",
        props! {
            deck => Some(deck),
            session_title,
            study_mode,
            scheduler => user.scheduler,
            daily_limits,
            cards => resolved_cards,
            starred_flashcard_ids,
            total_cards,
            practice_all => query.all,
        },
    ))
}
