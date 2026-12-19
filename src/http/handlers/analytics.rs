use std::collections::{BTreeSet, HashMap};

use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan, civil};
use serde::Serialize;

use crate::models::User;

const HEATMAP_DAYS: usize = 182;
const DAILY_BAR_DAYS: usize = 30;
const QUIZ_TREND_LIMIT: usize = 30;
const LEECH_LIMIT: usize = 15;

#[derive(Serialize)]
pub struct AnalyticsSummary {
    pub current_streak: u64,
    pub longest_streak: u64,
    pub total_reviews: u64,
    pub reviews_30d: u64,
    pub reviewed_today: u64,
    pub retention_rate_all: f64,
    pub retention_rate_30d: f64,
    pub total_quizzes: u64,
    pub average_quiz_score: f64,
}

#[derive(Serialize)]
pub struct DailyActivityPoint {
    pub date: String,
    pub count: u64,
}

#[derive(Serialize)]
pub struct DailyReviewBar {
    pub date: String,
    pub total: u64,
    pub retained: u64,
    pub again: u64,
}

#[derive(Serialize)]
pub struct QuizTrendPoint {
    pub id: u64,
    pub deck_id: u64,
    pub deck_title: String,
    pub total_questions: i32,
    pub correct_count: i32,
    pub score_percent: i16,
    pub completed_at: Timestamp,
}

#[derive(Serialize)]
pub struct LeechCard {
    pub flashcard_id: u64,
    pub deck_id: u64,
    pub deck_title: String,
    pub front: String,
    pub back: String,
    pub total_reviews: u64,
    pub again_count: u64,
    pub lapse_rate: f64,
    pub last_reviewed_at: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct ReviewTotalsRow {
    total_reviews: i64,
    total_non_again: i64,
    reviews_30d: i64,
    non_again_30d: i64,
    reviewed_today: i64,
}

#[derive(db::FromRow)]
struct DailyReviewRow {
    day: String,
    review_count: i64,
    non_again_count: i64,
}

#[derive(db::FromRow)]
struct QuizTotalsRow {
    total_quizzes: i64,
    avg_score: f64,
}

#[derive(db::FromRow)]
struct QuizTrendRow {
    id: i64,
    deck_id: i64,
    deck_title: String,
    total_questions: i32,
    correct_count: i32,
    score_percent: i16,
    completed_at: Timestamp,
}

#[derive(db::FromRow)]
struct LeechRow {
    flashcard_id: i64,
    deck_id: i64,
    deck_title: String,
    front: String,
    back: String,
    total_reviews: i64,
    again_count: i64,
    last_reviewed_at: Option<Timestamp>,
}

pub fn compute_streaks(active_days: &[civil::Date], today: civil::Date) -> (u64, u64) {
    if active_days.is_empty() {
        return (0, 0);
    }

    let unique: BTreeSet<civil::Date> = active_days.iter().copied().collect();

    let mut longest = 0u64;
    let mut run = 0u64;
    let mut prev: Option<civil::Date> = None;

    for &day in &unique {
        if let Some(previous) = prev
            && previous.tomorrow().ok() == Some(day)
        {
            run += 1;
        } else {
            run = 1;
        }
        longest = longest.max(run);
        prev = Some(day);
    }

    let mut current = 0u64;
    let mut cursor = if unique.contains(&today) {
        Some(today)
    } else {
        today.yesterday().ok().filter(|yesterday| unique.contains(yesterday))
    };

    while let Some(day) = cursor {
        if !unique.contains(&day) {
            break;
        }
        current += 1;
        cursor = day.yesterday().ok();
    }

    (current, longest)
}

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let user_id = user.id;
    let now = laravel::now();
    let today = now.date();
    let start_of_today = now.start_of_day()?.timestamp();
    let thirty_days_ago = now.minus(29.days()).start_of_day()?.timestamp();
    let trend_limit = QUIZ_TREND_LIMIT as i64;
    let leech_limit = LEECH_LIMIT as i64;

    let (review_totals_rows, daily_rows, quiz_totals_rows, mut quiz_rows, leech_rows) = tokio::try_join!(
        db::query!(
            "SELECT \
                COUNT(*) AS total_reviews, \
                COALESCE(SUM(CASE WHEN rating != 'again' THEN 1 ELSE 0 END), 0) AS total_non_again, \
                COALESCE(SUM(CASE WHEN reviewed_at >= {thirty_days_ago} THEN 1 ELSE 0 END), 0) AS reviews_30d, \
                COALESCE(SUM(CASE WHEN reviewed_at >= {thirty_days_ago} AND rating != 'again' THEN 1 ELSE 0 END), 0) AS non_again_30d, \
                COALESCE(SUM(CASE WHEN reviewed_at >= {start_of_today} THEN 1 ELSE 0 END), 0) AS reviewed_today \
             FROM review_logs \
             WHERE user_id = {user_id}"
        )
        .select_as::<ReviewTotalsRow>(),
        db::query!(
            "SELECT \
                SUBSTR(reviewed_at, 1, 10) AS day, \
                COUNT(*) AS review_count, \
                COALESCE(SUM(CASE WHEN rating != 'again' THEN 1 ELSE 0 END), 0) AS non_again_count \
             FROM review_logs \
             WHERE user_id = {user_id} \
             GROUP BY SUBSTR(reviewed_at, 1, 10) \
             ORDER BY day ASC"
        )
        .select_as::<DailyReviewRow>(),
        db::query!(
            "SELECT \
                COUNT(*) AS total_quizzes, \
                COALESCE(AVG(score_percent), 0.0) AS avg_score \
             FROM quiz_session_logs \
             WHERE user_id = {user_id}"
        )
        .select_as::<QuizTotalsRow>(),
        db::query!(
            "SELECT \
                q.id AS id, \
                q.deck_id AS deck_id, \
                d.title AS deck_title, \
                q.total_questions AS total_questions, \
                q.correct_count AS correct_count, \
                q.score_percent AS score_percent, \
                q.completed_at AS completed_at \
             FROM quiz_session_logs q \
             INNER JOIN decks d ON d.id = q.deck_id \
             WHERE q.user_id = {user_id} \
             ORDER BY q.completed_at DESC, q.id DESC \
             LIMIT {trend_limit}"
        )
        .select_as::<QuizTrendRow>(),
        db::query!(
            "SELECT \
                f.id AS flashcard_id, \
                f.deck_id AS deck_id, \
                d.title AS deck_title, \
                f.front AS front, \
                f.back AS back, \
                COUNT(*) AS total_reviews, \
                COALESCE(SUM(CASE WHEN r.rating = 'again' THEN 1 ELSE 0 END), 0) AS again_count, \
                MAX(r.reviewed_at) AS last_reviewed_at \
             FROM review_logs r \
             INNER JOIN flashcards f ON f.id = r.flashcard_id \
             INNER JOIN decks d ON d.id = f.deck_id \
             WHERE r.user_id = {user_id} AND d.archived_at IS NULL \
             GROUP BY f.id, f.deck_id, d.title, f.front, f.back \
             HAVING SUM(CASE WHEN r.rating = 'again' THEN 1 ELSE 0 END) >= 2 \
             ORDER BY again_count DESC, total_reviews DESC, f.id ASC \
             LIMIT {leech_limit}"
        )
        .select_as::<LeechRow>(),
    )?;

    let mut active_days = Vec::with_capacity(daily_rows.len());
    let mut daily_map: HashMap<String, (u64, u64)> = HashMap::with_capacity(daily_rows.len());

    for row in daily_rows {
        let total = u64::try_from(row.review_count).unwrap_or(0);
        let retained = u64::try_from(row.non_again_count).unwrap_or(0);
        if total > 0
            && let Ok(parsed_date) = row.day.parse::<civil::Date>()
        {
            active_days.push(parsed_date);
        }
        daily_map.insert(row.day, (total, retained));
    }

    let (current_streak, longest_streak) = compute_streaks(&active_days, today);

    let review_totals = review_totals_rows.into_iter().next().unwrap_or(ReviewTotalsRow {
        total_reviews: 0,
        total_non_again: 0,
        reviews_30d: 0,
        non_again_30d: 0,
        reviewed_today: 0,
    });
    let total_reviews = u64::try_from(review_totals.total_reviews).unwrap_or(0);
    let total_non_again = u64::try_from(review_totals.total_non_again).unwrap_or(0);
    let reviews_30d = u64::try_from(review_totals.reviews_30d).unwrap_or(0);
    let non_again_30d = u64::try_from(review_totals.non_again_30d).unwrap_or(0);
    let reviewed_today = u64::try_from(review_totals.reviewed_today).unwrap_or(0);

    let quiz_totals = quiz_totals_rows.into_iter().next().unwrap_or(QuizTotalsRow {
        total_quizzes: 0,
        avg_score: 0.0,
    });
    let total_quizzes = u64::try_from(quiz_totals.total_quizzes).unwrap_or(0);

    let summary = AnalyticsSummary {
        current_streak,
        longest_streak,
        total_reviews,
        reviews_30d,
        reviewed_today,
        retention_rate_all: ratio_percent(total_non_again, total_reviews),
        retention_rate_30d: ratio_percent(non_again_30d, reviews_30d),
        total_quizzes,
        average_quiz_score: if total_quizzes > 0 {
            (quiz_totals.avg_score * 10.0).round() / 10.0
        } else {
            0.0
        },
    };

    let mut heatmap = Vec::with_capacity(HEATMAP_DAYS);
    for offset in (0..HEATMAP_DAYS).rev() {
        let day = today.minus((offset as i64).days());
        let key = day.format("%Y-%m-%d");
        let count = daily_map.get(&key).map(|entry| entry.0).unwrap_or(0);
        heatmap.push(DailyActivityPoint { date: key, count });
    }

    let mut daily_reviews = Vec::with_capacity(DAILY_BAR_DAYS);
    for offset in (0..DAILY_BAR_DAYS).rev() {
        let day = today.minus((offset as i64).days());
        let key = day.format("%Y-%m-%d");
        let (total, retained) = daily_map.get(&key).copied().unwrap_or((0, 0));
        daily_reviews.push(DailyReviewBar {
            date: key,
            total,
            retained,
            again: total.saturating_sub(retained),
        });
    }

    quiz_rows.reverse();
    let quiz_trend: Vec<QuizTrendPoint> = quiz_rows
        .into_iter()
        .filter_map(|row| {
            Some(QuizTrendPoint {
                id: u64::try_from(row.id).ok()?,
                deck_id: u64::try_from(row.deck_id).ok()?,
                deck_title: row.deck_title,
                total_questions: row.total_questions,
                correct_count: row.correct_count,
                score_percent: row.score_percent,
                completed_at: row.completed_at,
            })
        })
        .collect();

    let leeches: Vec<LeechCard> = leech_rows
        .into_iter()
        .filter_map(|row| {
            let total = u64::try_from(row.total_reviews).unwrap_or(0);
            let again = u64::try_from(row.again_count).unwrap_or(0);
            Some(LeechCard {
                flashcard_id: u64::try_from(row.flashcard_id).ok()?,
                deck_id: u64::try_from(row.deck_id).ok()?,
                deck_title: row.deck_title,
                front: row.front,
                back: row.back,
                total_reviews: total,
                again_count: again,
                lapse_rate: ratio_percent(again, total),
                last_reviewed_at: row.last_reviewed_at,
            })
        })
        .collect();

    Ok(inertia::render(
        "Analytics/Show",
        props! {
            summary,
            heatmap,
            daily_reviews,
            quiz_trend,
            leeches,
        },
    ))
}

fn ratio_percent(numerator: u64, denominator: u64) -> f64 {
    if denominator == 0 {
        return 0.0;
    }
    ((numerator as f64 / denominator as f64) * 1000.0).round() / 10.0
}
