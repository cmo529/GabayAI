use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::workflow::RunId;
use serde::{Deserialize, Serialize};

use crate::models::{AiProvider, Flashcard, QuizQuestion, QuizSessionLog, ReviewLog, Source, Tag, User};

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
    pub ai_provider: AiProvider,
    pub model_name: String,
    #[default]
    pub generation_mode: GenerationMode,
    #[default]
    pub status: DeckStatus,
    #[default]
    pub total_chunks: i32,
    #[default]
    pub completed_chunks: i32,
    pub error_message: Option<String>,
    pub workflow_run_id: Option<RunId>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub tag: BelongsTo<Option<Tag>>,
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

pub struct DeckPolicy;

#[policy]
impl DeckPolicy {
    pub fn view(user: &User, deck: &Deck) -> Access {
        if user.id == deck.user_id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn update(user: &User, deck: &Deck) -> Access {
        Self::view(user, deck)
    }

    pub fn delete(user: &User, deck: &Deck) -> Access {
        Self::view(user, deck)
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
            model_name: "llama3.2",
            status: DeckStatus::Ready,
            total_chunks: 1,
            completed_chunks: 1,
        })
    }

    pub fn pending(self) -> Self {
        self.state(|deck, _| deck.status(DeckStatus::Pending).total_chunks(0).completed_chunks(0))
    }
}
