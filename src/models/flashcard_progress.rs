use std::collections::HashMap;

use laravel::db;
use laravel::model::{BelongsTo, model};
use laravel::time::{Timestamp, ZonedDateTime};
use serde::Serialize;

use crate::models::{Deck, Flashcard, User};
use crate::services::spaced_repetition::DEFAULT_EASE_FACTOR;

#[model(table = "flashcard_progress")]
pub struct FlashcardProgress {
    pub id: u64,
    pub user_id: u64,
    pub deck_id: u64,
    pub flashcard_id: u64,
    #[default]
    pub ease_factor: f64,
    #[default]
    pub interval_days: i32,
    #[default]
    pub repetitions: i32,
    #[default]
    pub fsrs_stability: f64,
    #[default]
    pub fsrs_difficulty: f64,
    #[default]
    pub fsrs_lapses: i32,
    pub next_review_at: Timestamp,
    pub last_reviewed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub deck: BelongsTo<Deck>,
    #[belongs_to]
    pub flashcard: BelongsTo<Flashcard>,
}

#[derive(Clone, Debug, Serialize)]
pub struct DailyLimitStatus {
    pub new_limit: Option<i32>,
    pub review_limit: Option<i32>,
    pub new_studied_today: u64,
    pub reviews_studied_today: u64,
    pub hidden_by_limit: u64,
}

#[derive(db::FromRow)]
struct DeckDueCount {
    deck_id: i64,
    due_count: i64,
}

#[derive(db::FromRow)]
struct DeckNewReviewDueCount {
    deck_id: i64,
    new_due: i64,
    review_due: i64,
}

#[derive(db::FromRow)]
struct DailyUsageRow {
    new_studied_today: i64,
    reviews_studied_today: i64,
}

impl FlashcardProgress {
    pub async fn apply_for_user(
        user_id: u64,
        deck: &Deck,
        flashcards: Vec<Flashcard>,
        now_ts: Timestamp,
    ) -> laravel::Result<Vec<Flashcard>> {
        if flashcards.is_empty() {
            return Ok(flashcards);
        }

        let progress_rows = Self::query()
            .filter(Self::user_id.eq(user_id) & Self::deck_id.eq(deck.id))
            .get()
            .await?;

        let by_card: HashMap<u64, FlashcardProgress> =
            progress_rows.into_iter().map(|row| (row.flashcard_id, row)).collect();

        let is_owner = deck.user_id == user_id;

        let resolved = flashcards
            .into_iter()
            .map(|mut card| {
                if let Some(progress) = by_card.get(&card.id) {
                    card.ease_factor = progress.ease_factor;
                    card.interval_days = progress.interval_days;
                    card.repetitions = progress.repetitions;
                    card.fsrs_stability = progress.fsrs_stability;
                    card.fsrs_difficulty = progress.fsrs_difficulty;
                    card.fsrs_lapses = progress.fsrs_lapses;
                    card.next_review_at = progress.next_review_at;
                    card.last_reviewed_at = progress.last_reviewed_at;
                } else if !is_owner {
                    card.ease_factor = DEFAULT_EASE_FACTOR;
                    card.interval_days = 0;
                    card.repetitions = 0;
                    card.fsrs_stability = 0.0;
                    card.fsrs_difficulty = 0.0;
                    card.fsrs_lapses = 0;
                    card.next_review_at = now_ts;
                    card.last_reviewed_at = None;
                }
                card
            })
            .collect();

        Ok(resolved)
    }

    pub async fn apply_for_user_decks(
        user_id: u64,
        decks: &[Deck],
        flashcards: Vec<Flashcard>,
        now_ts: Timestamp,
    ) -> laravel::Result<Vec<Flashcard>> {
        if flashcards.is_empty() || decks.is_empty() {
            return Ok(flashcards);
        }

        let deck_ids: Vec<u64> = decks.iter().map(|d| d.id).collect();
        let owner_by_deck: HashMap<u64, bool> = decks.iter().map(|d| (d.id, d.user_id == user_id)).collect();

        let progress_rows = Self::query()
            .filter(Self::user_id.eq(user_id) & Self::deck_id.is_in(deck_ids))
            .get()
            .await?;

        let by_card: HashMap<u64, FlashcardProgress> =
            progress_rows.into_iter().map(|row| (row.flashcard_id, row)).collect();

        let resolved = flashcards
            .into_iter()
            .map(|mut card| {
                if let Some(progress) = by_card.get(&card.id) {
                    card.ease_factor = progress.ease_factor;
                    card.interval_days = progress.interval_days;
                    card.repetitions = progress.repetitions;
                    card.fsrs_stability = progress.fsrs_stability;
                    card.fsrs_difficulty = progress.fsrs_difficulty;
                    card.fsrs_lapses = progress.fsrs_lapses;
                    card.next_review_at = progress.next_review_at;
                    card.last_reviewed_at = progress.last_reviewed_at;
                } else if !owner_by_deck.get(&card.deck_id).copied().unwrap_or(false) {
                    card.ease_factor = DEFAULT_EASE_FACTOR;
                    card.interval_days = 0;
                    card.repetitions = 0;
                    card.fsrs_stability = 0.0;
                    card.fsrs_difficulty = 0.0;
                    card.fsrs_lapses = 0;
                    card.next_review_at = now_ts;
                    card.last_reviewed_at = None;
                }
                card
            })
            .collect();

        Ok(resolved)
    }

    pub async fn daily_usage_for_user(user_id: u64, start_of_today: Timestamp) -> laravel::Result<(u64, u64)> {
        let rows: Vec<DailyUsageRow> = db::query!(
            "SELECT \
                COUNT(DISTINCT CASE WHEN first_rev >= {start_of_today} THEN flashcard_id END) AS new_studied_today, \
                COUNT(DISTINCT CASE WHEN first_rev < {start_of_today} THEN flashcard_id END) AS reviews_studied_today \
             FROM ( \
                SELECT flashcard_id, MIN(reviewed_at) AS first_rev, MAX(reviewed_at) AS last_rev \
                FROM review_logs \
                WHERE user_id = {user_id} \
                GROUP BY flashcard_id \
                HAVING last_rev >= {start_of_today} \
             )"
        )
        .select_as()
        .await?;

        Ok(rows
            .into_iter()
            .next()
            .map(|row| {
                (
                    u64::try_from(row.new_studied_today).unwrap_or(0),
                    u64::try_from(row.reviews_studied_today).unwrap_or(0),
                )
            })
            .unwrap_or((0, 0)))
    }

    async fn split_due_counts_for_user(
        user_id: u64,
        decks: &[Deck],
        now_ts: Timestamp,
    ) -> laravel::Result<HashMap<u64, (u64, u64)>> {
        let mut owned_ids = Vec::new();
        let mut public_ids = Vec::new();

        for deck in decks {
            if deck.user_id == user_id {
                owned_ids.push(deck.id);
            } else {
                public_ids.push(deck.id);
            }
        }

        let mut split_by_deck = HashMap::with_capacity(decks.len());

        if !owned_ids.is_empty() {
            let rows: Vec<DeckNewReviewDueCount> = db::query!(
                "SELECT f.deck_id AS deck_id, \
                    SUM(CASE WHEN fp.id IS NULL AND f.last_reviewed_at IS NULL AND f.repetitions = 0 THEN 1 ELSE 0 END) AS new_due, \
                    SUM(CASE WHEN fp.id IS NOT NULL OR f.last_reviewed_at IS NOT NULL OR f.repetitions > 0 THEN 1 ELSE 0 END) AS review_due \
                 FROM flashcards f \
                 LEFT JOIN flashcard_progress fp ON fp.flashcard_id = f.id AND fp.user_id = {user_id} \
                 WHERE f.deck_id IN ({...owned_ids}) \
                   AND COALESCE(fp.next_review_at, f.next_review_at) <= {now_ts} \
                 GROUP BY f.deck_id"
            )
            .select_as()
            .await?;

            for row in rows {
                if let Ok(deck_id) = u64::try_from(row.deck_id) {
                    let new_due = u64::try_from(row.new_due).unwrap_or(0);
                    let review_due = u64::try_from(row.review_due).unwrap_or(0);
                    split_by_deck.insert(deck_id, (new_due, review_due));
                }
            }
        }

        if !public_ids.is_empty() {
            let rows: Vec<DeckNewReviewDueCount> = db::query!(
                "SELECT f.deck_id AS deck_id, \
                    SUM(CASE WHEN fp.id IS NULL THEN 1 ELSE 0 END) AS new_due, \
                    SUM(CASE WHEN fp.id IS NOT NULL THEN 1 ELSE 0 END) AS review_due \
                 FROM flashcards f \
                 LEFT JOIN flashcard_progress fp ON fp.flashcard_id = f.id AND fp.user_id = {user_id} \
                 WHERE f.deck_id IN ({...public_ids}) \
                   AND (fp.id IS NULL OR fp.next_review_at <= {now_ts}) \
                 GROUP BY f.deck_id"
            )
            .select_as()
            .await?;

            for row in rows {
                if let Ok(deck_id) = u64::try_from(row.deck_id) {
                    let new_due = u64::try_from(row.new_due).unwrap_or(0);
                    let review_due = u64::try_from(row.review_due).unwrap_or(0);
                    split_by_deck.insert(deck_id, (new_due, review_due));
                }
            }
        }

        Ok(split_by_deck)
    }

    pub async fn due_counts_for_user_with_limits(
        user: &User,
        decks: &[Deck],
        now: ZonedDateTime,
    ) -> laravel::Result<HashMap<u64, u64>> {
        let now_ts = now.timestamp();
        if user.daily_new_limit.is_none() && user.daily_review_limit.is_none() {
            return Self::due_counts_for_user(user.id, decks, now_ts).await;
        }

        let start_of_today = now.start_of_day()?.timestamp();
        let ((new_used, review_used), split) = tokio::try_join!(
            Self::daily_usage_for_user(user.id, start_of_today),
            Self::split_due_counts_for_user(user.id, decks, now_ts),
        )?;

        let remaining_new = user
            .daily_new_limit
            .map(|limit| (limit.max(0) as u64).saturating_sub(new_used));
        let remaining_review = user
            .daily_review_limit
            .map(|limit| (limit.max(0) as u64).saturating_sub(review_used));

        Ok(split
            .into_iter()
            .map(|(deck_id, (new_due, review_due))| {
                let allowed_new = remaining_new.map_or(new_due, |rem| new_due.min(rem));
                let allowed_review = remaining_review.map_or(review_due, |rem| review_due.min(rem));
                (deck_id, allowed_new.saturating_add(allowed_review))
            })
            .collect())
    }

    pub async fn total_due_for_user_with_limits(
        user: &User,
        decks: &[Deck],
        now: ZonedDateTime,
    ) -> laravel::Result<u64> {
        let now_ts = now.timestamp();
        if user.daily_new_limit.is_none() && user.daily_review_limit.is_none() {
            let counts = Self::due_counts_for_user(user.id, decks, now_ts).await?;
            return Ok(counts.values().sum());
        }

        let start_of_today = now.start_of_day()?.timestamp();
        let ((new_used, review_used), split) = tokio::try_join!(
            Self::daily_usage_for_user(user.id, start_of_today),
            Self::split_due_counts_for_user(user.id, decks, now_ts),
        )?;

        let total_new_due: u64 = split.values().map(|(n, _)| *n).sum();
        let total_review_due: u64 = split.values().map(|(_, r)| *r).sum();

        let remaining_new = user
            .daily_new_limit
            .map(|limit| (limit.max(0) as u64).saturating_sub(new_used));
        let remaining_review = user
            .daily_review_limit
            .map(|limit| (limit.max(0) as u64).saturating_sub(review_used));

        let allowed_new = remaining_new.map_or(total_new_due, |rem| total_new_due.min(rem));
        let allowed_review = remaining_review.map_or(total_review_due, |rem| total_review_due.min(rem));

        Ok(allowed_new.saturating_add(allowed_review))
    }

    pub async fn due_count_for_deck_with_limits(user: &User, deck: &Deck, now: ZonedDateTime) -> laravel::Result<u64> {
        let counts = Self::due_counts_for_user_with_limits(user, std::slice::from_ref(deck), now).await?;
        Ok(counts.get(&deck.id).copied().unwrap_or(0))
    }

    pub async fn due_counts_for_user(
        user_id: u64,
        decks: &[Deck],
        now_ts: Timestamp,
    ) -> laravel::Result<HashMap<u64, u64>> {
        let mut owned_ids = Vec::new();
        let mut public_ids = Vec::new();

        for deck in decks {
            if deck.user_id == user_id {
                owned_ids.push(deck.id);
            } else {
                public_ids.push(deck.id);
            }
        }

        let mut due_by_deck = HashMap::with_capacity(decks.len());

        if !owned_ids.is_empty() {
            let rows: Vec<DeckDueCount> = db::query!(
                "SELECT f.deck_id AS deck_id, COUNT(*) AS due_count \
                 FROM flashcards f \
                 LEFT JOIN flashcard_progress fp ON fp.flashcard_id = f.id AND fp.user_id = {user_id} \
                 WHERE f.deck_id IN ({...owned_ids}) \
                   AND COALESCE(fp.next_review_at, f.next_review_at) <= {now_ts} \
                 GROUP BY f.deck_id"
            )
            .select_as()
            .await?;

            for row in rows {
                if let (Ok(deck_id), Ok(due_count)) = (u64::try_from(row.deck_id), u64::try_from(row.due_count)) {
                    due_by_deck.insert(deck_id, due_count);
                }
            }
        }

        if !public_ids.is_empty() {
            let rows: Vec<DeckDueCount> = db::query!(
                "SELECT f.deck_id AS deck_id, COUNT(*) AS due_count \
                 FROM flashcards f \
                 LEFT JOIN flashcard_progress fp ON fp.flashcard_id = f.id AND fp.user_id = {user_id} \
                 WHERE f.deck_id IN ({...public_ids}) \
                   AND (fp.id IS NULL OR fp.next_review_at <= {now_ts}) \
                 GROUP BY f.deck_id"
            )
            .select_as()
            .await?;

            for row in rows {
                if let (Ok(deck_id), Ok(due_count)) = (u64::try_from(row.deck_id), u64::try_from(row.due_count)) {
                    due_by_deck.insert(deck_id, due_count);
                }
            }
        }

        Ok(due_by_deck)
    }

    pub async fn due_count_for_deck(user_id: u64, deck: &Deck, now_ts: Timestamp) -> laravel::Result<u64> {
        let counts = Self::due_counts_for_user(user_id, std::slice::from_ref(deck), now_ts).await?;
        Ok(counts.get(&deck.id).copied().unwrap_or(0))
    }
}
