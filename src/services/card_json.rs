use std::collections::HashSet;

use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::InvalidInput;
use serde::{Deserialize, Serialize};

use crate::models::{Deck, Flashcard, MatchingPair, QuizQuestion, QuizQuestionType};

pub const EXPORT_VERSION: u32 = 1;
pub const MAX_IMPORT_CARDS: usize = 2_000;
pub const MAX_IMPORT_QUIZ_QUESTIONS: usize = 2_000;

const MAX_FRONT_CHARS: usize = 2_000;
const MAX_BACK_CHARS: usize = 5_000;
const MAX_HINT_CHARS: usize = 1_000;
const MAX_EXPLANATION_CHARS: usize = 5_000;

const MIN_QUIZ_OPTIONS: usize = 2;
const MAX_QUIZ_OPTIONS: usize = 6;
const MIN_MULTIPLE_SELECT_OPTIONS: usize = 3;
const MIN_MATCHING_PAIRS: usize = 2;
const MAX_MATCHING_PAIRS: usize = 8;
const MIN_ACCEPTED_ANSWERS: usize = 1;
const MAX_ACCEPTED_ANSWERS: usize = 10;
const MAX_ACCEPTED_ANSWER_CHARS: usize = 200;
const MAX_QUESTION_CHARS: usize = 2_000;
const MAX_OPTION_CHARS: usize = 1_000;
const MAX_RATIONALE_CHARS: usize = 5_000;
const MAX_SOURCE_CITATION_CHARS: usize = 120;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CardExportPayload {
    pub version: u32,
    pub exported_at: Timestamp,
    pub deck: ExportedDeckMeta,
    pub cards: Vec<TransferCard>,
    pub quiz_questions: Vec<TransferQuizQuestion>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExportedDeckMeta {
    pub title: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransferCard {
    pub front: String,
    pub back: String,
    #[serde(default)]
    pub hint: Option<String>,
    #[serde(default)]
    pub explanation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_citation: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TransferQuizQuestion {
    #[serde(default)]
    pub question_type: QuizQuestionType,
    pub question: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correct_index: Option<i16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub correct_indices: Vec<i16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub matching_pairs: Vec<MatchingPair>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepted_answers: Vec<String>,
    #[serde(default)]
    pub rationale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_citation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedCardImport {
    pub deck_title: Option<String>,
    pub deck_description: Option<String>,
    pub cards: Vec<TransferCard>,
    pub quiz_questions: Vec<TransferQuizQuestion>,
}

#[derive(Deserialize)]
struct RawCardEnvelope {
    version: Option<u32>,
    deck: Option<RawDeckMeta>,
    title: Option<String>,
    description: Option<String>,
    #[serde(alias = "flashcards")]
    cards: Option<Vec<RawTransferCard>>,
    #[serde(alias = "questions")]
    quiz_questions: Option<Vec<RawTransferQuizQuestion>>,
}

#[derive(Deserialize)]
struct RawDeckMeta {
    title: Option<String>,
    description: Option<String>,
}

#[derive(Deserialize)]
struct RawTransferCard {
    #[serde(default)]
    front: Option<String>,
    #[serde(default)]
    back: Option<String>,
    #[serde(default)]
    hint: Option<String>,
    #[serde(default)]
    explanation: Option<String>,
    #[serde(default)]
    source_citation: Option<String>,
}

#[derive(Deserialize)]
struct RawTransferQuizQuestion {
    #[serde(default, alias = "type")]
    question_type: Option<QuizQuestionType>,
    #[serde(default)]
    question: Option<String>,
    #[serde(default)]
    options: Option<Vec<String>>,
    #[serde(default)]
    correct_index: Option<i64>,
    #[serde(default)]
    correct_indices: Option<Vec<i64>>,
    #[serde(default, alias = "pairs")]
    matching_pairs: Option<Vec<RawMatchingPair>>,
    #[serde(default, alias = "answers")]
    accepted_answers: Option<Vec<String>>,
    #[serde(default)]
    rationale: Option<String>,
    #[serde(default)]
    source_citation: Option<String>,
}

#[derive(Deserialize)]
struct RawMatchingPair {
    #[serde(default, alias = "prompt", alias = "term")]
    left: Option<String>,
    #[serde(default, alias = "answer", alias = "definition", alias = "match")]
    right: Option<String>,
}

pub fn export_filename(deck_title: &str) -> String {
    let slug = deck_title.ascii().slug();

    if slug.is_empty() {
        "deck-cards.json".to_owned()
    } else {
        format!("{slug}-cards.json")
    }
}

pub fn serialize_deck_cards(
    deck: &Deck,
    flashcards: &[Flashcard],
    quiz_questions: &[QuizQuestion],
    exported_at: Timestamp,
) -> serde_json::Result<String> {
    let payload = CardExportPayload {
        version: EXPORT_VERSION,
        exported_at,
        deck: ExportedDeckMeta {
            title: deck.title.clone(),
            description: deck.description.clone(),
        },
        cards: flashcards
            .iter()
            .map(|card| TransferCard {
                front: card.front.clone(),
                back: card.back.clone(),
                hint: card.hint.clone(),
                explanation: card.explanation.clone(),
                source_citation: card.source_citation.clone(),
            })
            .collect(),
        quiz_questions: quiz_questions
            .iter()
            .map(|question| match question.question_type {
                QuizQuestionType::Matching => TransferQuizQuestion {
                    question_type: QuizQuestionType::Matching,
                    question: question.question.clone(),
                    options: Vec::new(),
                    correct_index: None,
                    correct_indices: Vec::new(),
                    matching_pairs: question.matching_pairs.0.clone(),
                    accepted_answers: Vec::new(),
                    rationale: question.rationale.clone(),
                    source_citation: question.source_citation.clone(),
                },
                QuizQuestionType::ShortAnswer => TransferQuizQuestion {
                    question_type: QuizQuestionType::ShortAnswer,
                    question: question.question.clone(),
                    options: Vec::new(),
                    correct_index: None,
                    correct_indices: Vec::new(),
                    matching_pairs: Vec::new(),
                    accepted_answers: question.accepted_answers.0.clone(),
                    rationale: question.rationale.clone(),
                    source_citation: question.source_citation.clone(),
                },
                QuizQuestionType::MultipleSelect => {
                    let indices: Vec<i16> = question
                        .resolved_correct_indices()
                        .into_iter()
                        .filter_map(|idx| i16::try_from(idx).ok())
                        .collect();
                    TransferQuizQuestion {
                        question_type: QuizQuestionType::MultipleSelect,
                        question: question.question.clone(),
                        options: question.options.0.clone(),
                        correct_index: None,
                        correct_indices: indices,
                        matching_pairs: Vec::new(),
                        accepted_answers: Vec::new(),
                        rationale: question.rationale.clone(),
                        source_citation: question.source_citation.clone(),
                    }
                }
                QuizQuestionType::SingleChoice | QuizQuestionType::TrueFalse => {
                    let indices: Vec<i16> = question
                        .resolved_correct_indices()
                        .into_iter()
                        .filter_map(|idx| i16::try_from(idx).ok())
                        .collect();
                    let first = indices.first().copied().unwrap_or(question.correct_index);
                    TransferQuizQuestion {
                        question_type: question.question_type,
                        question: question.question.clone(),
                        options: question.options.0.clone(),
                        correct_index: Some(first),
                        correct_indices: indices,
                        matching_pairs: Vec::new(),
                        accepted_answers: Vec::new(),
                        rationale: question.rationale.clone(),
                        source_citation: question.source_citation.clone(),
                    }
                }
            })
            .collect(),
    };

    serde_json::to_string_pretty(&payload)
}

pub async fn parse_uploaded_or_pasted(
    cards_file: Option<UploadedFile>,
    cards_json: Option<String>,
) -> laravel::Result<(ParsedCardImport, Option<String>)> {
    if let Some(file) = cards_file {
        let filename = file.client_name().to_owned();
        let bytes = file.bytes().await?;
        let raw = std::str::from_utf8(&bytes)
            .map_err(|_| field_error("cards_file", "The uploaded JSON file must be valid UTF-8 text."))?;
        let parsed = parse_cards_json(raw).map_err(|message| field_error("cards_file", message))?;

        return Ok((parsed, Some(filename)));
    }

    let raw = cards_json
        .ok_or_else(|| field_error("cards_json", "Please upload a JSON file or paste JSON study material."))?;
    let parsed = parse_cards_json(&raw).map_err(|message| field_error("cards_json", message))?;

    Ok((parsed, None))
}

pub async fn parse_uploaded_or_pasted_any(
    cards_file: Option<UploadedFile>,
    cards_json: Option<String>,
    cards_text: Option<String>,
    format: Option<&str>,
) -> laravel::Result<(ParsedCardImport, Option<String>, &'static str)> {
    let explicit_format = match format.map(str::trim).filter(|f| !f.is_empty()) {
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "json" => Some(ImportPayloadKind::Json),
            "csv" => Some(ImportPayloadKind::Tabular(
                crate::services::card_tabular::TabularFormat::Csv,
            )),
            "tsv" => Some(ImportPayloadKind::Tabular(
                crate::services::card_tabular::TabularFormat::Tsv,
            )),
            "anki" => Some(ImportPayloadKind::Tabular(
                crate::services::card_tabular::TabularFormat::AnkiTsv,
            )),
            _ => {
                return Err(field_error(
                    "format",
                    "Unsupported import format. Use json, csv, tsv, or anki.",
                ));
            }
        },
        None => None,
    };

    if let Some(file) = cards_file {
        let filename = file.client_name().to_owned();
        let ext = file.client_extension().map(str::to_ascii_lowercase).unwrap_or_default();
        let bytes = file.bytes().await?;
        let raw = std::str::from_utf8(&bytes)
            .map_err(|_| field_error("cards_file", "The uploaded file must be valid UTF-8 text."))?;

        let kind = explicit_format.unwrap_or(match ext.as_str() {
            "csv" => ImportPayloadKind::Tabular(crate::services::card_tabular::TabularFormat::Csv),
            "tsv" | "txt" => ImportPayloadKind::Tabular(crate::services::card_tabular::TabularFormat::Tsv),
            _ => ImportPayloadKind::Json,
        });

        return match kind {
            ImportPayloadKind::Json => {
                let parsed = parse_cards_json(raw).map_err(|msg| field_error("cards_file", msg))?;
                Ok((parsed, Some(filename), "json-import"))
            }
            ImportPayloadKind::Tabular(tab_fmt) => {
                let parsed = crate::services::card_tabular::parse_tabular_cards(raw, Some(tab_fmt))
                    .map_err(|msg| field_error("cards_file", msg))?;
                Ok((parsed, Some(filename), tab_fmt.import_source_label()))
            }
        };
    }

    if let Some(raw_json) = cards_json {
        let kind = explicit_format.unwrap_or(ImportPayloadKind::Json);
        return match kind {
            ImportPayloadKind::Json => {
                let parsed = parse_cards_json(&raw_json).map_err(|msg| field_error("cards_json", msg))?;
                Ok((parsed, None, "json-import"))
            }
            ImportPayloadKind::Tabular(tab_fmt) => {
                let parsed = crate::services::card_tabular::parse_tabular_cards(&raw_json, Some(tab_fmt))
                    .map_err(|msg| field_error("cards_json", msg))?;
                Ok((parsed, None, tab_fmt.import_source_label()))
            }
        };
    }

    let raw_text = cards_text.ok_or_else(|| field_error("cards_json", "Please upload a file or paste study cards."))?;
    let trimmed = raw_text.trim_start_matches('\u{feff}').trim();

    let kind = explicit_format.unwrap_or_else(|| {
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            ImportPayloadKind::Json
        } else {
            ImportPayloadKind::Tabular(crate::services::card_tabular::TabularFormat::Tsv)
        }
    });

    match kind {
        ImportPayloadKind::Json => {
            let parsed = parse_cards_json(&raw_text).map_err(|msg| field_error("cards_text", msg))?;
            Ok((parsed, None, "json-import"))
        }
        ImportPayloadKind::Tabular(tab_fmt) => {
            let parsed =
                crate::services::card_tabular::parse_tabular_cards(&raw_text, explicit_format.and(Some(tab_fmt)))
                    .map_err(|msg| field_error("cards_text", msg))?;
            let label = if raw_text.contains('\t') {
                "tsv-import"
            } else {
                "csv-import"
            };
            Ok((parsed, None, label))
        }
    }
}

#[derive(Clone, Copy)]
enum ImportPayloadKind {
    Json,
    Tabular(crate::services::card_tabular::TabularFormat),
}

pub fn parse_cards_json(raw: &str) -> Result<ParsedCardImport, String> {
    let trimmed = raw.trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err("The JSON payload is empty.".to_owned());
    }

    let value: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|err| format!("Invalid JSON syntax: {err}"))?;

    let (deck_title, deck_description, raw_cards, raw_quiz_questions) = match value {
        serde_json::Value::Array(ref items) => {
            let is_quiz_array = items
                .first()
                .and_then(serde_json::Value::as_object)
                .is_some_and(|obj| obj.contains_key("question") && !obj.contains_key("front"));

            if is_quiz_array {
                let questions: Vec<RawTransferQuizQuestion> =
                    serde_json::from_value(value).map_err(|err| format!("Invalid quiz questions array: {err}"))?;

                (None, None, Vec::new(), questions)
            } else {
                let cards: Vec<RawTransferCard> =
                    serde_json::from_value(value).map_err(|err| format!("Invalid cards array: {err}"))?;

                (None, None, cards, Vec::new())
            }
        }
        serde_json::Value::Object(_) => {
            let envelope: RawCardEnvelope =
                serde_json::from_value(value).map_err(|err| format!("Invalid JSON object: {err}"))?;

            if let Some(version) = envelope.version
                && version != EXPORT_VERSION
            {
                return Err(format!(
                    "Unsupported export format version {version}. Expected version {EXPORT_VERSION}."
                ));
            }

            if envelope.cards.is_none() && envelope.quiz_questions.is_none() {
                return Err("JSON object must contain a \"cards\" and/or \"quiz_questions\" array.".to_owned());
            }

            let (nested_title, nested_description) = match envelope.deck {
                Some(meta) => (meta.title, meta.description),
                None => (None, None),
            };

            let deck_title = normalize_optional(nested_title).or_else(|| normalize_optional(envelope.title));
            let deck_description =
                normalize_optional(nested_description).or_else(|| normalize_optional(envelope.description));

            (
                deck_title,
                deck_description,
                envelope.cards.unwrap_or_default(),
                envelope.quiz_questions.unwrap_or_default(),
            )
        }
        _ => {
            return Err(
                "Expected a JSON object with \"cards\" / \"quiz_questions\" or a JSON array of cards.".to_owned(),
            );
        }
    };

    if raw_cards.is_empty() && raw_quiz_questions.is_empty() {
        return Err("JSON must contain at least one card or quiz question.".to_owned());
    }

    let cards = validate_cards(raw_cards)?;
    let quiz_questions = validate_quiz_questions(raw_quiz_questions)?;

    Ok(ParsedCardImport {
        deck_title,
        deck_description,
        cards,
        quiz_questions,
    })
}

pub fn import_summary(card_count: usize, quiz_count: usize, deck_title: &str) -> String {
    let cards_part = match card_count {
        0 => None,
        1 => Some("1 card".to_owned()),
        n => Some(format!("{n} cards")),
    };
    let quiz_part = match quiz_count {
        0 => None,
        1 => Some("1 quiz question".to_owned()),
        n => Some(format!("{n} quiz questions")),
    };

    let items = match (cards_part, quiz_part) {
        (Some(cards), Some(quizzes)) => format!("{cards} and {quizzes}"),
        (Some(cards), None) => cards,
        (None, Some(quizzes)) => quizzes,
        (None, None) => "0 items".to_owned(),
    };

    format!("Imported {items} into \"{deck_title}\".")
}

pub fn filename_stem_title(filename: &str) -> Option<String> {
    let base = filename.rsplit(['/', '\\']).next().unwrap_or(filename);
    let stem = [".json", ".csv", ".tsv", ".txt"]
        .into_iter()
        .find_map(|ext| {
            let lower = base.to_ascii_lowercase();
            if lower.ends_with(ext) {
                Some(&base[..base.len() - ext.len()])
            } else {
                None
            }
        })
        .unwrap_or(base);
    let stem = stem
        .strip_suffix("-cards")
        .or_else(|| stem.strip_suffix("-anki"))
        .unwrap_or(stem);
    let cleaned = stem.replace(['_', '-'], " ").squish();

    if cleaned.is_empty() { None } else { Some(cleaned) }
}

pub fn field_error(field: &str, message: impl Into<String>) -> laravel::Error {
    let mut errors = InvalidInput::new();
    errors.add(field, message);
    errors.into()
}

fn validate_cards(raw_cards: Vec<RawTransferCard>) -> Result<Vec<TransferCard>, String> {
    if raw_cards.len() > MAX_IMPORT_CARDS {
        return Err(format!("You can import at most {MAX_IMPORT_CARDS} cards at once."));
    }

    let mut cards = Vec::with_capacity(raw_cards.len());

    for (index, raw_card) in raw_cards.into_iter().enumerate() {
        let number = index + 1;

        let front = normalize_optional(raw_card.front)
            .ok_or_else(|| format!("Card #{number} is missing a non-empty \"front\" field."))?;
        if front.chars().count() > MAX_FRONT_CHARS {
            return Err(format!(
                "Card #{number} \"front\" exceeds the {MAX_FRONT_CHARS}-character limit."
            ));
        }

        let back = normalize_optional(raw_card.back)
            .ok_or_else(|| format!("Card #{number} is missing a non-empty \"back\" field."))?;
        if back.chars().count() > MAX_BACK_CHARS {
            return Err(format!(
                "Card #{number} \"back\" exceeds the {MAX_BACK_CHARS}-character limit."
            ));
        }

        let hint = normalize_optional(raw_card.hint);
        if let Some(ref text) = hint
            && text.chars().count() > MAX_HINT_CHARS
        {
            return Err(format!(
                "Card #{number} \"hint\" exceeds the {MAX_HINT_CHARS}-character limit."
            ));
        }

        let explanation = normalize_optional(raw_card.explanation);
        if let Some(ref text) = explanation
            && text.chars().count() > MAX_EXPLANATION_CHARS
        {
            return Err(format!(
                "Card #{number} \"explanation\" exceeds the {MAX_EXPLANATION_CHARS}-character limit."
            ));
        }

        let source_citation =
            normalize_optional(raw_card.source_citation).map(|s| s.chars().take(MAX_SOURCE_CITATION_CHARS).collect());

        cards.push(TransferCard {
            front,
            back,
            hint,
            explanation,
            source_citation,
        });
    }

    Ok(cards)
}

fn validate_quiz_questions(raw_questions: Vec<RawTransferQuizQuestion>) -> Result<Vec<TransferQuizQuestion>, String> {
    if raw_questions.len() > MAX_IMPORT_QUIZ_QUESTIONS {
        return Err(format!(
            "You can import at most {MAX_IMPORT_QUIZ_QUESTIONS} quiz questions at once."
        ));
    }

    let mut questions = Vec::with_capacity(raw_questions.len());

    for (index, raw_question) in raw_questions.into_iter().enumerate() {
        let number = index + 1;

        let question = normalize_optional(raw_question.question)
            .ok_or_else(|| format!("Quiz question #{number} is missing a non-empty \"question\" field."))?;
        if question.chars().count() > MAX_QUESTION_CHARS {
            return Err(format!(
                "Quiz question #{number} \"question\" exceeds the {MAX_QUESTION_CHARS}-character limit."
            ));
        }

        let rationale = normalize_optional(raw_question.rationale).unwrap_or_default();
        if rationale.chars().count() > MAX_RATIONALE_CHARS {
            return Err(format!(
                "Quiz question #{number} \"rationale\" exceeds the {MAX_RATIONALE_CHARS}-character limit."
            ));
        }

        let source_citation = normalize_optional(raw_question.source_citation)
            .map(|s| s.chars().take(MAX_SOURCE_CITATION_CHARS).collect());

        let question_type = match raw_question.question_type {
            Some(kind) => kind,
            None => {
                if raw_question
                    .accepted_answers
                    .as_ref()
                    .is_some_and(|answers| !answers.is_empty())
                {
                    QuizQuestionType::ShortAnswer
                } else if raw_question
                    .matching_pairs
                    .as_ref()
                    .is_some_and(|pairs| !pairs.is_empty())
                {
                    QuizQuestionType::Matching
                } else if raw_question
                    .correct_indices
                    .as_ref()
                    .is_some_and(|indices| indices.len() >= 2)
                {
                    QuizQuestionType::MultipleSelect
                } else {
                    QuizQuestionType::SingleChoice
                }
            }
        };

        let validated = match question_type {
            QuizQuestionType::SingleChoice => {
                let options = parse_quiz_options(raw_question.options, number, MIN_QUIZ_OPTIONS, MAX_QUIZ_OPTIONS)?;
                let idx = parse_single_correct_index(
                    raw_question.correct_index,
                    raw_question.correct_indices,
                    options.len(),
                    number,
                )?;

                TransferQuizQuestion {
                    question_type: QuizQuestionType::SingleChoice,
                    question,
                    options,
                    correct_index: Some(idx),
                    correct_indices: vec![idx],
                    matching_pairs: Vec::new(),
                    accepted_answers: Vec::new(),
                    rationale,
                    source_citation,
                }
            }
            QuizQuestionType::MultipleSelect => {
                let options = parse_quiz_options(
                    raw_question.options,
                    number,
                    MIN_MULTIPLE_SELECT_OPTIONS,
                    MAX_QUIZ_OPTIONS,
                )?;
                let indices = parse_multiple_correct_indices(raw_question.correct_indices, options.len(), number)?;

                TransferQuizQuestion {
                    question_type: QuizQuestionType::MultipleSelect,
                    question,
                    options,
                    correct_index: None,
                    correct_indices: indices,
                    matching_pairs: Vec::new(),
                    accepted_answers: Vec::new(),
                    rationale,
                    source_citation,
                }
            }
            QuizQuestionType::TrueFalse => {
                let flip_index = match raw_question.options {
                    None => false,
                    Some(raw_opts) if raw_opts.is_empty() => false,
                    Some(raw_opts) => {
                        if raw_opts.len() != 2 {
                            return Err(format!(
                                "Quiz question #{number} (true_false) must have exactly 2 options (\"True\" and \"False\")."
                            ));
                        }
                        let first = raw_opts[0].trim().to_ascii_lowercase();
                        let second = raw_opts[1].trim().to_ascii_lowercase();
                        if first == "true" && second == "false" {
                            false
                        } else if first == "false" && second == "true" {
                            true
                        } else {
                            return Err(format!(
                                "Quiz question #{number} (true_false) options must be [\"True\", \"False\"]."
                            ));
                        }
                    }
                };

                let raw_idx =
                    parse_single_correct_index(raw_question.correct_index, raw_question.correct_indices, 2, number)?;
                let idx = if flip_index { 1 - raw_idx } else { raw_idx };

                TransferQuizQuestion {
                    question_type: QuizQuestionType::TrueFalse,
                    question,
                    options: vec!["True".to_owned(), "False".to_owned()],
                    correct_index: Some(idx),
                    correct_indices: vec![idx],
                    matching_pairs: Vec::new(),
                    accepted_answers: Vec::new(),
                    rationale,
                    source_citation,
                }
            }
            QuizQuestionType::Matching => {
                let raw_pairs = raw_question.matching_pairs.ok_or_else(|| {
                    format!("Quiz question #{number} (matching) is missing a \"matching_pairs\" array.")
                })?;

                if raw_pairs.len() < MIN_MATCHING_PAIRS || raw_pairs.len() > MAX_MATCHING_PAIRS {
                    return Err(format!(
                        "Quiz question #{number} (matching) must have between {MIN_MATCHING_PAIRS} and {MAX_MATCHING_PAIRS} pairs."
                    ));
                }

                let mut seen_left = HashSet::new();
                let mut seen_right = HashSet::new();
                let mut matching_pairs = Vec::with_capacity(raw_pairs.len());

                for (pair_idx, raw_pair) in raw_pairs.into_iter().enumerate() {
                    let pair_num = pair_idx + 1;
                    let left = normalize_optional(raw_pair.left).ok_or_else(|| {
                        format!("Quiz question #{number} pair #{pair_num} is missing a non-empty \"left\" field.")
                    })?;
                    if left.chars().count() > MAX_OPTION_CHARS {
                        return Err(format!(
                            "Quiz question #{number} pair #{pair_num} \"left\" exceeds the {MAX_OPTION_CHARS}-character limit."
                        ));
                    }

                    let right = normalize_optional(raw_pair.right).ok_or_else(|| {
                        format!("Quiz question #{number} pair #{pair_num} is missing a non-empty \"right\" field.")
                    })?;
                    if right.chars().count() > MAX_OPTION_CHARS {
                        return Err(format!(
                            "Quiz question #{number} pair #{pair_num} \"right\" exceeds the {MAX_OPTION_CHARS}-character limit."
                        ));
                    }

                    if !seen_left.insert(left.to_ascii_lowercase()) {
                        return Err(format!(
                            "Quiz question #{number} pair #{pair_num} has a duplicate \"left\" value."
                        ));
                    }
                    if !seen_right.insert(right.to_ascii_lowercase()) {
                        return Err(format!(
                            "Quiz question #{number} pair #{pair_num} has a duplicate \"right\" value."
                        ));
                    }

                    matching_pairs.push(MatchingPair { left, right });
                }

                TransferQuizQuestion {
                    question_type: QuizQuestionType::Matching,
                    question,
                    options: Vec::new(),
                    correct_index: None,
                    correct_indices: Vec::new(),
                    matching_pairs,
                    accepted_answers: Vec::new(),
                    rationale,
                    source_citation,
                }
            }
            QuizQuestionType::ShortAnswer => {
                let raw_answers = raw_question.accepted_answers.ok_or_else(|| {
                    format!("Quiz question #{number} (short_answer) is missing an \"accepted_answers\" array.")
                })?;

                let mut seen = HashSet::new();
                let mut accepted_answers = Vec::with_capacity(raw_answers.len());
                for (ans_idx, ans) in raw_answers.into_iter().enumerate() {
                    let trimmed = ans.trim();
                    if trimmed.is_empty() {
                        return Err(format!(
                            "Quiz question #{number} accepted answer #{} cannot be empty.",
                            ans_idx + 1
                        ));
                    }
                    if trimmed.chars().count() > MAX_ACCEPTED_ANSWER_CHARS {
                        return Err(format!(
                            "Quiz question #{number} accepted answer #{} exceeds the {MAX_ACCEPTED_ANSWER_CHARS}-character limit.",
                            ans_idx + 1
                        ));
                    }
                    if seen.insert(trimmed.to_ascii_lowercase()) {
                        accepted_answers.push(trimmed.to_owned());
                    }
                }

                if accepted_answers.len() < MIN_ACCEPTED_ANSWERS || accepted_answers.len() > MAX_ACCEPTED_ANSWERS {
                    return Err(format!(
                        "Quiz question #{number} (short_answer) must have between {MIN_ACCEPTED_ANSWERS} and {MAX_ACCEPTED_ANSWERS} accepted answers."
                    ));
                }

                TransferQuizQuestion {
                    question_type: QuizQuestionType::ShortAnswer,
                    question,
                    options: Vec::new(),
                    correct_index: None,
                    correct_indices: Vec::new(),
                    matching_pairs: Vec::new(),
                    accepted_answers,
                    rationale,
                    source_citation,
                }
            }
        };

        questions.push(validated);
    }

    Ok(questions)
}

fn parse_quiz_options(
    raw_options: Option<Vec<String>>,
    number: usize,
    min_options: usize,
    max_options: usize,
) -> Result<Vec<String>, String> {
    let raw_options = raw_options.ok_or_else(|| format!("Quiz question #{number} is missing an \"options\" array."))?;
    if raw_options.len() < min_options || raw_options.len() > max_options {
        return Err(format!(
            "Quiz question #{number} must have between {min_options} and {max_options} options."
        ));
    }

    let mut options = Vec::with_capacity(raw_options.len());
    for (opt_index, opt) in raw_options.into_iter().enumerate() {
        let trimmed = opt.trim();
        if trimmed.is_empty() {
            return Err(format!(
                "Quiz question #{number} option #{} cannot be empty.",
                opt_index + 1
            ));
        }
        if trimmed.chars().count() > MAX_OPTION_CHARS {
            return Err(format!(
                "Quiz question #{number} option #{} exceeds the {MAX_OPTION_CHARS}-character limit.",
                opt_index + 1
            ));
        }
        options.push(trimmed.to_owned());
    }

    Ok(options)
}

fn parse_single_correct_index(
    correct_index: Option<i64>,
    correct_indices: Option<Vec<i64>>,
    option_len: usize,
    number: usize,
) -> Result<i16, String> {
    let raw_correct = match (correct_index, correct_indices) {
        (Some(idx), _) => idx,
        (None, Some(indices)) if indices.len() == 1 => indices[0],
        (None, Some(_)) => {
            return Err(format!(
                "Quiz question #{number} must specify exactly 1 \"correct_index\"."
            ));
        }
        (None, None) => {
            return Err(format!("Quiz question #{number} is missing a \"correct_index\" field."));
        }
    };

    if raw_correct < 0 || (raw_correct as usize) >= option_len {
        return Err(format!(
            "Quiz question #{number} \"correct_index\" must be between 0 and {}.",
            option_len - 1
        ));
    }

    i16::try_from(raw_correct).map_err(|_| format!("Quiz question #{number} has an invalid \"correct_index\"."))
}

fn parse_multiple_correct_indices(
    correct_indices: Option<Vec<i64>>,
    option_len: usize,
    number: usize,
) -> Result<Vec<i16>, String> {
    let raw_indices = correct_indices
        .ok_or_else(|| format!("Quiz question #{number} (multiple_select) is missing a \"correct_indices\" array."))?;

    if raw_indices.len() < 2 {
        return Err(format!(
            "Quiz question #{number} (multiple_select) \"correct_indices\" must contain at least 2 indices."
        ));
    }

    let mut seen = HashSet::new();
    let mut parsed = Vec::with_capacity(raw_indices.len());

    for raw in raw_indices {
        if raw < 0 || (raw as usize) >= option_len {
            return Err(format!(
                "Quiz question #{number} \"correct_indices\" entries must be between 0 and {}.",
                option_len - 1
            ));
        }
        let idx = i16::try_from(raw)
            .map_err(|_| format!("Quiz question #{number} has an invalid \"correct_indices\" entry."))?;
        if !seen.insert(idx) {
            return Err(format!(
                "Quiz question #{number} \"correct_indices\" cannot contain duplicate indices."
            ));
        }
        parsed.push(idx);
    }

    parsed.sort_unstable();
    Ok(parsed)
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value.and_then(|text| {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}
