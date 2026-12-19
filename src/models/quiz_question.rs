use laravel::db;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::Enum;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Deck;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum QuizQuestionType {
    #[default]
    SingleChoice,
    MultipleSelect,
    TrueFalse,
    Matching,
    ShortAnswer,
}

impl QuizQuestionType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SingleChoice => "single_choice",
            Self::MultipleSelect => "multiple_select",
            Self::TrueFalse => "true_false",
            Self::Matching => "matching",
            Self::ShortAnswer => "short_answer",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SingleChoice => "Single Choice",
            Self::MultipleSelect => "Multiple Answer",
            Self::TrueFalse => "True / False",
            Self::Matching => "Matching",
            Self::ShortAnswer => "Short Answer",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchingPair {
    pub left: String,
    pub right: String,
}

#[model]
pub struct QuizQuestion {
    pub id: u64,
    pub deck_id: u64,
    #[default]
    pub source_chunk_index: i32,
    pub source_citation: Option<String>,
    #[default]
    pub question_type: QuizQuestionType,
    pub question: String,
    pub options: db::Json<Vec<String>>,
    pub correct_index: i16,
    #[default]
    pub correct_indices: db::Json<Vec<i16>>,
    #[default]
    pub matching_pairs: db::Json<Vec<MatchingPair>>,
    #[default]
    pub accepted_answers: db::Json<Vec<String>>,
    pub rationale: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub deck: BelongsTo<Deck>,
}

impl QuizQuestion {
    pub fn resolved_correct_indices(&self) -> Vec<usize> {
        if matches!(
            self.question_type,
            QuizQuestionType::Matching | QuizQuestionType::ShortAnswer
        ) {
            return Vec::new();
        }

        let len = self.options.0.len();
        let mut indices: Vec<usize> = self
            .correct_indices
            .0
            .iter()
            .filter_map(|&idx| usize::try_from(idx).ok().filter(|&i| i < len))
            .collect();

        if indices.is_empty()
            && let Ok(idx) = usize::try_from(self.correct_index)
            && idx < len
        {
            indices.push(idx);
        }

        indices.sort_unstable();
        indices.dedup();
        indices
    }
}

#[factory(QuizQuestion)]
pub struct QuizQuestionFactory;

impl QuizQuestionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<QuizQuestion> {
        create!(QuizQuestion {
            deck: Deck::factory(),
            source_chunk_index: 0,
            question_type: QuizQuestionType::SingleChoice,
            question: fake.sentence(),
            options: db::Json(vec![
                "Option A".to_owned(),
                "Option B".to_owned(),
                "Option C".to_owned(),
                "Option D".to_owned(),
            ]),
            correct_index: 0,
            correct_indices: db::Json(vec![0]),
            matching_pairs: db::Json(vec![]),
            rationale: fake.sentence(),
        })
    }

    pub fn multiple_select(self) -> Self {
        self.state(|question, _| {
            question
                .question_type(QuizQuestionType::MultipleSelect)
                .options(db::Json(vec![
                    "Option A".to_owned(),
                    "Option B".to_owned(),
                    "Option C".to_owned(),
                    "Option D".to_owned(),
                ]))
                .correct_index(0)
                .correct_indices(db::Json(vec![0, 2]))
                .matching_pairs(db::Json(vec![]))
        })
    }

    pub fn true_false(self) -> Self {
        self.state(|question, _| {
            question
                .question_type(QuizQuestionType::TrueFalse)
                .options(db::Json(vec!["True".to_owned(), "False".to_owned()]))
                .correct_index(0)
                .correct_indices(db::Json(vec![0]))
                .matching_pairs(db::Json(vec![]))
        })
    }

    pub fn matching(self) -> Self {
        self.state(|question, _| {
            question
                .question_type(QuizQuestionType::Matching)
                .options(db::Json(vec![]))
                .correct_index(0)
                .correct_indices(db::Json(vec![]))
                .matching_pairs(db::Json(vec![
                    MatchingPair {
                        left: "TCP".to_owned(),
                        right: "Reliable ordered stream".to_owned(),
                    },
                    MatchingPair {
                        left: "UDP".to_owned(),
                        right: "Connectionless datagrams".to_owned(),
                    },
                    MatchingPair {
                        left: "DNS".to_owned(),
                        right: "Resolves domain names".to_owned(),
                    },
                ]))
        })
    }

    pub fn short_answer(self) -> Self {
        self.state(|question, _| {
            question
                .question_type(QuizQuestionType::ShortAnswer)
                .options(db::Json(vec![]))
                .correct_index(0)
                .correct_indices(db::Json(vec![]))
                .matching_pairs(db::Json(vec![]))
                .accepted_answers(db::Json(vec![
                    "Transmission Control Protocol".to_owned(),
                    "TCP".to_owned(),
                ]))
        })
    }
}
