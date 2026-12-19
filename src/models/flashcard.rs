use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Deck, ReviewLog};

#[model]
pub struct Flashcard {
    pub id: u64,
    pub deck_id: u64,
    #[default]
    pub source_chunk_index: i32,
    pub source_citation: Option<String>,
    pub front: String,
    pub back: String,
    pub hint: Option<String>,
    pub explanation: Option<String>,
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
    pub deck: BelongsTo<Deck>,
    #[has_many]
    pub review_logs: HasMany<ReviewLog>,
}

#[factory(Flashcard)]
pub struct FlashcardFactory;

impl FlashcardFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Flashcard> {
        create!(Flashcard {
            deck: Deck::factory(),
            source_chunk_index: 0,
            front: fake.sentence(),
            back: fake.sentence(),
            hint: Some(fake.sentence()),
            explanation: Some(fake.sentence()),
            next_review_at: laravel::now(),
        })
    }
}
