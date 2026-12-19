use laravel::db;
use laravel::time::Timestamp;

use crate::models::{MatchingPair, QuizQuestionType};

const INSERT_BATCH_SIZE: usize = 100;

pub struct NewFlashcardItem {
    pub source_chunk_index: i32,
    pub source_citation: Option<String>,
    pub front: String,
    pub back: String,
    pub hint: Option<String>,
    pub explanation: Option<String>,
}

pub struct NewQuizQuestionItem {
    pub source_chunk_index: i32,
    pub source_citation: Option<String>,
    pub question_type: QuizQuestionType,
    pub question: String,
    pub options: Vec<String>,
    pub correct_index: i16,
    pub correct_indices: Vec<i16>,
    pub matching_pairs: Vec<MatchingPair>,
    pub accepted_answers: Vec<String>,
    pub rationale: String,
}

struct FlashcardInsertRow<'a> {
    deck_id: u64,
    source_chunk_index: i32,
    source_citation: Option<&'a str>,
    front: &'a str,
    back: &'a str,
    hint: Option<&'a str>,
    explanation: Option<&'a str>,
    ease_factor: f64,
    interval_days: i32,
    repetitions: i32,
    next_review_at: Timestamp,
    created_at: Timestamp,
    updated_at: Timestamp,
}

struct QuizQuestionInsertRow<'a> {
    deck_id: u64,
    source_chunk_index: i32,
    source_citation: Option<&'a str>,
    question_type: QuizQuestionType,
    question: &'a str,
    options: db::Json<Vec<String>>,
    correct_index: i16,
    correct_indices: db::Json<Vec<i16>>,
    matching_pairs: db::Json<Vec<MatchingPair>>,
    accepted_answers: db::Json<Vec<String>>,
    rationale: &'a str,
    created_at: Timestamp,
    updated_at: Timestamp,
}

pub async fn insert_flashcards(deck_id: u64, items: &[NewFlashcardItem], now: Timestamp) -> laravel::Result<()> {
    for chunk in items.chunks(INSERT_BATCH_SIZE) {
        let rows: Vec<FlashcardInsertRow<'_>> = chunk
            .iter()
            .map(|item| FlashcardInsertRow {
                deck_id,
                source_chunk_index: item.source_chunk_index,
                source_citation: item.source_citation.as_deref(),
                front: &item.front,
                back: &item.back,
                hint: item.hint.as_deref(),
                explanation: item.explanation.as_deref(),
                ease_factor: 2.5,
                interval_days: 0,
                repetitions: 0,
                next_review_at: now,
                created_at: now,
                updated_at: now,
            })
            .collect();

        db::query!(
            "INSERT INTO flashcards (deck_id, source_chunk_index, source_citation, front, back, hint, explanation, ease_factor, interval_days, repetitions, next_review_at, created_at, updated_at) \
             VALUES {...rows(deck_id, source_chunk_index, source_citation, front, back, hint, explanation, ease_factor, interval_days, repetitions, next_review_at, created_at, updated_at)}"
        )
        .insert()
        .await?;
    }

    Ok(())
}

pub async fn insert_quiz_questions(deck_id: u64, items: &[NewQuizQuestionItem], now: Timestamp) -> laravel::Result<()> {
    for chunk in items.chunks(INSERT_BATCH_SIZE) {
        let rows: Vec<QuizQuestionInsertRow<'_>> = chunk
            .iter()
            .map(|item| QuizQuestionInsertRow {
                deck_id,
                source_chunk_index: item.source_chunk_index,
                source_citation: item.source_citation.as_deref(),
                question_type: item.question_type,
                question: &item.question,
                options: db::Json(item.options.clone()),
                correct_index: item.correct_index,
                correct_indices: db::Json(item.correct_indices.clone()),
                matching_pairs: db::Json(item.matching_pairs.clone()),
                accepted_answers: db::Json(item.accepted_answers.clone()),
                rationale: &item.rationale,
                created_at: now,
                updated_at: now,
            })
            .collect();

        db::query!(
            "INSERT INTO quiz_questions (deck_id, source_chunk_index, source_citation, question_type, question, options, correct_index, correct_indices, matching_pairs, accepted_answers, rationale, created_at, updated_at) \
             VALUES {...rows(deck_id, source_chunk_index, source_citation, question_type, question, options, correct_index, correct_indices, matching_pairs, accepted_answers, rationale, created_at, updated_at)}"
        )
        .insert()
        .await?;
    }

    Ok(())
}
