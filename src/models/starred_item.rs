use laravel::db;
use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{Flashcard, QuizQuestion, User};

#[model(table = "starred_flashcards")]
pub struct StarredFlashcard {
    pub id: u64,
    pub user_id: u64,
    pub flashcard_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub flashcard: BelongsTo<Flashcard>,
}

#[model(table = "starred_quiz_questions")]
pub struct StarredQuizQuestion {
    pub id: u64,
    pub user_id: u64,
    pub quiz_question_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub quiz_question: BelongsTo<QuizQuestion>,
}

#[derive(db::FromRow)]
struct StarredIdRow {
    item_id: i64,
}

impl StarredFlashcard {
    pub async fn ids_for_user_in_deck(user_id: u64, deck_id: u64) -> laravel::Result<Vec<u64>> {
        let rows: Vec<StarredIdRow> = db::query!(
            "SELECT sf.flashcard_id AS item_id \
             FROM starred_flashcards sf \
             INNER JOIN flashcards f ON f.id = sf.flashcard_id \
             WHERE sf.user_id = {user_id} AND f.deck_id = {deck_id} \
             ORDER BY sf.flashcard_id ASC"
        )
        .select_as()
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|row| u64::try_from(row.item_id).ok())
            .collect())
    }

    pub async fn ids_for_user_in_decks(user_id: u64, deck_ids: &[u64]) -> laravel::Result<Vec<u64>> {
        if deck_ids.is_empty() {
            return Ok(Vec::new());
        }

        let rows: Vec<StarredIdRow> = db::query!(
            "SELECT sf.flashcard_id AS item_id \
             FROM starred_flashcards sf \
             INNER JOIN flashcards f ON f.id = sf.flashcard_id \
             WHERE sf.user_id = {user_id} AND f.deck_id IN ({...deck_ids}) \
             ORDER BY sf.flashcard_id ASC"
        )
        .select_as()
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|row| u64::try_from(row.item_id).ok())
            .collect())
    }
}

impl StarredQuizQuestion {
    pub async fn ids_for_user_in_deck(user_id: u64, deck_id: u64) -> laravel::Result<Vec<u64>> {
        let rows: Vec<StarredIdRow> = db::query!(
            "SELECT sq.quiz_question_id AS item_id \
             FROM starred_quiz_questions sq \
             INNER JOIN quiz_questions q ON q.id = sq.quiz_question_id \
             WHERE sq.user_id = {user_id} AND q.deck_id = {deck_id} \
             ORDER BY sq.quiz_question_id ASC"
        )
        .select_as()
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|row| u64::try_from(row.item_id).ok())
            .collect())
    }
}
