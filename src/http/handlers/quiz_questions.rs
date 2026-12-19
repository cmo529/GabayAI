use std::collections::HashSet;

use laravel::db;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Deck, DeckPolicy, MatchingPair, QuizExplanationCache, QuizQuestion, QuizQuestionType, User};

const MIN_QUIZ_OPTIONS: usize = 2;
const MAX_QUIZ_OPTIONS: usize = 6;
const MIN_MULTIPLE_SELECT_OPTIONS: usize = 3;
const MIN_MATCHING_PAIRS: usize = 2;
const MAX_MATCHING_PAIRS: usize = 8;
const MIN_ACCEPTED_ANSWERS: usize = 1;
const MAX_ACCEPTED_ANSWERS: usize = 10;
const MAX_ACCEPTED_ANSWER_CHARS: usize = 200;
const MAX_OPTION_CHARS: usize = 1_000;

#[laravel::input]
pub struct MatchingPairInput {
    pub left: String,
    pub right: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct QuizQuestionInput {
    pub question_type: QuizQuestionType,
    #[validate(required, max_length(2000))]
    pub question: String,
    #[serde(default)]
    pub options: Vec<String>,
    pub correct_index: Option<i16>,
    #[serde(default)]
    pub correct_indices: Vec<i16>,
    #[serde(default)]
    pub matching_pairs: Vec<MatchingPairInput>,
    #[serde(default)]
    pub accepted_answers: Vec<String>,
    #[validate(required, max_length(5000))]
    pub rationale: String,
}

struct NormalizedQuizQuestion {
    question_type: QuizQuestionType,
    question: String,
    options: Vec<String>,
    correct_index: i16,
    correct_indices: Vec<i16>,
    matching_pairs: Vec<MatchingPair>,
    accepted_answers: Vec<String>,
    rationale: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    deck: Deck,
    Valid(input): Valid<QuizQuestionInput>,
) -> laravel::Result<Redirect> {
    user.authorize(DeckPolicy::update, &deck).await?;

    let normalized = normalize_quiz_question(input)?;

    create!(QuizQuestion {
        deck: &deck,
        source_chunk_index: 0,
        question_type: normalized.question_type,
        question: normalized.question,
        options: db::Json(normalized.options),
        correct_index: normalized.correct_index,
        correct_indices: db::Json(normalized.correct_indices),
        matching_pairs: db::Json(normalized.matching_pairs),
        accepted_answers: db::Json(normalized.accepted_answers),
        rationale: normalized.rationale,
    })
    .await?;

    inertia::flash("toast", "Quiz question added.")?;

    Ok(Redirect::back())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut quiz_question: QuizQuestion,
    Valid(input): Valid<QuizQuestionInput>,
) -> laravel::Result<Redirect> {
    let deck = Deck::find_or_fail(quiz_question.deck_id).await?;
    user.authorize(DeckPolicy::update, &deck).await?;

    let normalized = normalize_quiz_question(input)?;
    let question_id = quiz_question.id;

    db::transaction(async |_| {
        update!(quiz_question {
            question_type: normalized.question_type,
            question: normalized.question.clone(),
            options: db::Json(normalized.options.clone()),
            correct_index: normalized.correct_index,
            correct_indices: db::Json(normalized.correct_indices.clone()),
            matching_pairs: db::Json(normalized.matching_pairs.clone()),
            accepted_answers: db::Json(normalized.accepted_answers.clone()),
            rationale: normalized.rationale.clone(),
        })
        .await?;

        QuizExplanationCache::query()
            .filter(QuizExplanationCache::quiz_question_id.eq(question_id))
            .delete()
            .await?;

        Ok::<(), laravel::Error>(())
    })
    .await?;

    inertia::flash("toast", "Quiz question updated.")?;

    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    quiz_question: QuizQuestion,
) -> laravel::Result<Redirect> {
    let deck = Deck::find_or_fail(quiz_question.deck_id).await?;
    user.authorize(DeckPolicy::update, &deck).await?;

    quiz_question.delete().await?;

    inertia::flash("toast", "Quiz question deleted.")?;

    Ok(Redirect::back())
}

fn normalize_quiz_question(input: QuizQuestionInput) -> laravel::Result<NormalizedQuizQuestion> {
    let question = input.question.trim().to_owned();
    if question.is_empty() {
        invalid!(question => "Question prompt cannot be empty.");
    }

    let rationale = input.rationale.trim().to_owned();
    if rationale.is_empty() {
        invalid!(rationale => "Rationale cannot be empty.");
    }

    match input.question_type {
        QuizQuestionType::SingleChoice => {
            let options = normalize_options(input.options, MIN_QUIZ_OPTIONS, MAX_QUIZ_OPTIONS)?;
            let idx = resolve_single_index(input.correct_index, &input.correct_indices, options.len())?;

            Ok(NormalizedQuizQuestion {
                question_type: QuizQuestionType::SingleChoice,
                question,
                options,
                correct_index: idx,
                correct_indices: vec![idx],
                matching_pairs: Vec::new(),
                accepted_answers: Vec::new(),
                rationale,
            })
        }
        QuizQuestionType::MultipleSelect => {
            let options = normalize_options(input.options, MIN_MULTIPLE_SELECT_OPTIONS, MAX_QUIZ_OPTIONS)?;
            let indices = normalize_multiple_indices(&input.correct_indices, options.len())?;
            let first = indices[0];

            Ok(NormalizedQuizQuestion {
                question_type: QuizQuestionType::MultipleSelect,
                question,
                options,
                correct_index: first,
                correct_indices: indices,
                matching_pairs: Vec::new(),
                accepted_answers: Vec::new(),
                rationale,
            })
        }
        QuizQuestionType::TrueFalse => {
            let idx = resolve_single_index(input.correct_index, &input.correct_indices, 2)?;

            Ok(NormalizedQuizQuestion {
                question_type: QuizQuestionType::TrueFalse,
                question,
                options: vec!["True".to_owned(), "False".to_owned()],
                correct_index: idx,
                correct_indices: vec![idx],
                matching_pairs: Vec::new(),
                accepted_answers: Vec::new(),
                rationale,
            })
        }
        QuizQuestionType::Matching => {
            let matching_pairs = normalize_matching_pairs(input.matching_pairs)?;

            Ok(NormalizedQuizQuestion {
                question_type: QuizQuestionType::Matching,
                question,
                options: Vec::new(),
                correct_index: 0,
                correct_indices: Vec::new(),
                matching_pairs,
                accepted_answers: Vec::new(),
                rationale,
            })
        }
        QuizQuestionType::ShortAnswer => {
            let accepted_answers = normalize_accepted_answers(input.accepted_answers)?;

            Ok(NormalizedQuizQuestion {
                question_type: QuizQuestionType::ShortAnswer,
                question,
                options: Vec::new(),
                correct_index: 0,
                correct_indices: Vec::new(),
                matching_pairs: Vec::new(),
                accepted_answers,
                rationale,
            })
        }
    }
}

fn normalize_options(raw_options: Vec<String>, min_len: usize, max_len: usize) -> laravel::Result<Vec<String>> {
    if raw_options.len() < min_len || raw_options.len() > max_len {
        invalid!(options => format!("Provide between {min_len} and {max_len} options."));
    }

    let mut options = Vec::with_capacity(raw_options.len());
    for (idx, opt) in raw_options.into_iter().enumerate() {
        let trimmed = opt.trim();
        if trimmed.is_empty() {
            invalid!(options => format!("Option #{} cannot be empty.", idx + 1));
        }
        if trimmed.chars().count() > MAX_OPTION_CHARS {
            invalid!(options => format!("Option #{} exceeds the {MAX_OPTION_CHARS}-character limit.", idx + 1));
        }
        options.push(trimmed.to_owned());
    }

    Ok(options)
}

fn resolve_single_index(
    correct_index: Option<i16>,
    correct_indices: &[i16],
    option_len: usize,
) -> laravel::Result<i16> {
    let idx = match correct_index {
        Some(value) => value,
        None if correct_indices.len() == 1 => correct_indices[0],
        None => invalid!(correct_index => "Select the correct answer option."),
    };

    if idx < 0 || (idx as usize) >= option_len {
        invalid!(correct_index => format!("Correct answer must be between 0 and {}.", option_len - 1));
    }

    Ok(idx)
}

fn normalize_multiple_indices(raw_indices: &[i16], option_len: usize) -> laravel::Result<Vec<i16>> {
    let mut seen = HashSet::new();
    let mut indices = Vec::with_capacity(raw_indices.len());

    for &idx in raw_indices {
        if idx < 0 || (idx as usize) >= option_len {
            invalid!(correct_indices => format!("Selected answers must be between 0 and {}.", option_len - 1));
        }
        if seen.insert(idx) {
            indices.push(idx);
        }
    }

    if indices.len() < 2 {
        invalid!(correct_indices => "Select at least 2 correct answers for multiple-select questions.");
    }

    indices.sort_unstable();
    Ok(indices)
}

fn normalize_matching_pairs(raw_pairs: Vec<MatchingPairInput>) -> laravel::Result<Vec<MatchingPair>> {
    if raw_pairs.len() < MIN_MATCHING_PAIRS || raw_pairs.len() > MAX_MATCHING_PAIRS {
        invalid!(matching_pairs => format!("Provide between {MIN_MATCHING_PAIRS} and {MAX_MATCHING_PAIRS} matching pairs."));
    }

    let mut seen_left = HashSet::new();
    let mut seen_right = HashSet::new();
    let mut pairs = Vec::with_capacity(raw_pairs.len());

    for (idx, pair) in raw_pairs.into_iter().enumerate() {
        let num = idx + 1;
        let left = pair.left.trim().to_owned();
        if left.is_empty() {
            invalid!(matching_pairs => format!("Pair #{num} prompt cannot be empty."));
        }
        if left.chars().count() > MAX_OPTION_CHARS {
            invalid!(matching_pairs => format!("Pair #{num} prompt exceeds the {MAX_OPTION_CHARS}-character limit."));
        }

        let right = pair.right.trim().to_owned();
        if right.is_empty() {
            invalid!(matching_pairs => format!("Pair #{num} match cannot be empty."));
        }
        if right.chars().count() > MAX_OPTION_CHARS {
            invalid!(matching_pairs => format!("Pair #{num} match exceeds the {MAX_OPTION_CHARS}-character limit."));
        }

        if !seen_left.insert(left.to_ascii_lowercase()) {
            invalid!(matching_pairs => format!("Pair #{num} has a duplicate prompt."));
        }
        if !seen_right.insert(right.to_ascii_lowercase()) {
            invalid!(matching_pairs => format!("Pair #{num} has a duplicate match."));
        }

        pairs.push(MatchingPair { left, right });
    }

    Ok(pairs)
}

fn normalize_accepted_answers(raw_answers: Vec<String>) -> laravel::Result<Vec<String>> {
    let mut seen = HashSet::new();
    let mut answers = Vec::with_capacity(raw_answers.len());

    for (idx, raw) in raw_answers.into_iter().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().count() > MAX_ACCEPTED_ANSWER_CHARS {
            invalid!(accepted_answers => format!("Accepted answer #{} exceeds the {MAX_ACCEPTED_ANSWER_CHARS}-character limit.", idx + 1));
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            answers.push(trimmed.to_owned());
        }
    }

    if answers.len() < MIN_ACCEPTED_ANSWERS || answers.len() > MAX_ACCEPTED_ANSWERS {
        invalid!(accepted_answers => format!("Provide between {MIN_ACCEPTED_ANSWERS} and {MAX_ACCEPTED_ANSWERS} accepted answers."));
    }

    Ok(answers)
}
