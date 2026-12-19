use std::collections::HashSet;

use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, BelongsToMany, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::workflow::RunId;
use serde::{Deserialize, Serialize};

use crate::models::{AiProvider, DeckTagBrief, Flashcard, QuizQuestion, QuizSessionLog, ReviewLog, Source, Tag, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GenerationMode {
    #[default]
    Both,
    FlashcardsOnly,
    QuizOnly,
}

impl GenerationMode {
    pub fn includes_flashcards(self) -> bool {
        matches!(self, Self::Both | Self::FlashcardsOnly)
    }

    pub fn includes_quiz(self) -> bool {
        matches!(self, Self::Both | Self::QuizOnly)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Both => "both",
            Self::FlashcardsOnly => "flashcards_only",
            Self::QuizOnly => "quiz_only",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Both => "Flashcards & Quiz",
            Self::FlashcardsOnly => "Flashcards Only",
            Self::QuizOnly => "Quiz Only",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GenerationDifficulty {
    Intro,
    #[default]
    Standard,
    ExamHard,
}

impl GenerationDifficulty {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Intro => "intro",
            Self::Standard => "standard",
            Self::ExamHard => "exam_hard",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Intro => "Introductory",
            Self::Standard => "Standard",
            Self::ExamHard => "Exam-Hard",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum GenerationDensity {
    Light,
    #[default]
    Normal,
    Thorough,
}

impl GenerationDensity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Normal => "normal",
            Self::Thorough => "thorough",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Normal => "Normal",
            Self::Thorough => "Thorough",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DeckStatus {
    Pending,
    Processing,
    Ready,
    Failed,
}

#[model]
pub struct Deck {
    pub id: u64,
    pub user_id: u64,
    pub tag_id: Option<u64>,
    pub title: String,
    pub description: Option<String>,
    #[default]
    pub is_public: bool,
    #[default]
    pub ai_provider: AiProvider,
    pub model_name: String,
    #[default]
    pub generation_mode: GenerationMode,
    #[default]
    pub difficulty: GenerationDifficulty,
    #[default]
    pub density: GenerationDensity,
    #[default]
    pub output_language: String,
    pub custom_instructions: Option<String>,
    #[default]
    pub status: DeckStatus,
    #[default]
    pub total_chunks: i32,
    #[default]
    pub completed_chunks: i32,
    pub error_message: Option<String>,
    pub workflow_run_id: Option<RunId>,
    pub archived_at: Option<Timestamp>,
    #[serde(skip)]
    pub share_token: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub tag: BelongsTo<Option<Tag>>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
    #[has_many]
    pub sources: HasMany<Source>,
    #[has_many]
    pub flashcards: HasMany<Flashcard>,
    #[has_many]
    pub quiz_questions: HasMany<QuizQuestion>,
    #[has_many]
    pub quiz_session_logs: HasMany<QuizSessionLog>,
    #[has_many]
    pub review_logs: HasMany<ReviewLog>,
}

impl Deck {
    pub fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }

    pub fn matches_share_token(&self, candidate: Option<&str>) -> bool {
        let Some(expected) = self.share_token.as_deref() else {
            return false;
        };
        let Some(cand) = candidate else {
            return false;
        };
        !expected.is_empty() && expected == cand
    }

    pub fn resolved_tags(&self) -> Vec<DeckTagBrief> {
        let mut seen = HashSet::new();
        let mut collected = Vec::new();

        if let Some(loaded_tags) = self.tags.try_loaded() {
            for tag in loaded_tags {
                if seen.insert(tag.id) {
                    collected.push(DeckTagBrief {
                        id: tag.id,
                        name: tag.name.clone(),
                    });
                }
            }
        }

        if let Some(Some(primary_tag)) = self.tag.try_loaded()
            && seen.insert(primary_tag.id)
        {
            collected.push(DeckTagBrief {
                id: primary_tag.id,
                name: primary_tag.name.clone(),
            });
        }

        let primary_id = self.tag_id;
        collected.sort_by(|a, b| {
            let a_primary = primary_id == Some(a.id);
            let b_primary = primary_id == Some(b.id);
            b_primary
                .cmp(&a_primary)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.id.cmp(&b.id))
        });

        collected
    }
}

pub struct DeckPolicy;

#[policy]
impl DeckPolicy {
    pub fn view(user: &User, deck: &Deck) -> Access {
        if deck.is_public || user.id == deck.user_id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn view_with_token(user: &User, deck: &Deck, share_token: Option<&str>) -> Access {
        if deck.is_public || user.id == deck.user_id || deck.matches_share_token(share_token) {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn update(user: &User, deck: &Deck) -> Access {
        if user.id == deck.user_id {
            Access::allow()
        } else if deck.is_public {
            Access::deny("Only the deck owner can edit this deck.")
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn delete(user: &User, deck: &Deck) -> Access {
        if user.id == deck.user_id || (deck.is_public && user.is_admin()) {
            Access::allow()
        } else if deck.is_public {
            Access::deny("Only the deck owner or an admin can delete a public deck.")
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn duplicate(user: &User, deck: &Deck) -> Access {
        Self::view(user, deck)
    }

    pub fn duplicate_with_token(user: &User, deck: &Deck, share_token: Option<&str>) -> Access {
        Self::view_with_token(user, deck, share_token)
    }
}

#[factory(Deck)]
pub struct DeckFactory;

impl DeckFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Deck> {
        create!(Deck {
            user: User::factory(),
            title: fake.sentence(),
            description: Some(fake.sentence()),
            is_public: false,
            model_name: "llama3.2",
            status: DeckStatus::Ready,
            total_chunks: 1,
            completed_chunks: 1,
        })
    }

    pub fn public(self) -> Self {
        self.state(|deck, _| deck.is_public(true))
    }

    pub fn pending(self) -> Self {
        self.state(|deck, _| deck.status(DeckStatus::Pending).total_chunks(0).completed_chunks(0))
    }
}
