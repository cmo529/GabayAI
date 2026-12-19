use laravel::db;
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;

use crate::actions::deck_items::{self, NewFlashcardItem, NewQuizQuestionItem};
use crate::http::handlers::{decks, shared_decks};
use crate::models::{Deck, DeckPolicy, DeckStatus, Flashcard, QuizQuestion, Tag, User};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut deck: Deck,
    session: Session,
) -> laravel::Result<Redirect> {
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::duplicate_with_token, (&deck, share_token.as_deref()))
        .await?;
    deck.load((Deck::tag, Deck::tags)).await?;
    let source_tags = deck.resolved_tags();

    let (flashcards, quiz_questions) = tokio::try_join!(
        Flashcard::query()
            .filter(Flashcard::deck_id.eq(deck.id))
            .order_by(Flashcard::source_chunk_index.asc())
            .order_by(Flashcard::id.asc())
            .get(),
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.eq(deck.id))
            .order_by(QuizQuestion::source_chunk_index.asc())
            .order_by(QuizQuestion::id.asc())
            .get(),
    )?;

    let flashcard_items: Vec<NewFlashcardItem> = flashcards
        .into_iter()
        .map(|card| NewFlashcardItem {
            source_chunk_index: card.source_chunk_index,
            source_citation: card.source_citation,
            front: card.front,
            back: card.back,
            hint: card.hint,
            explanation: card.explanation,
        })
        .collect();

    let quiz_items: Vec<NewQuizQuestionItem> = quiz_questions
        .into_iter()
        .map(|q| NewQuizQuestionItem {
            source_chunk_index: q.source_chunk_index,
            source_citation: q.source_citation,
            question_type: q.question_type,
            question: q.question,
            options: q.options.0,
            correct_index: q.correct_index,
            correct_indices: q.correct_indices.0,
            matching_pairs: q.matching_pairs.0,
            accepted_answers: q.accepted_answers.0,
            rationale: q.rationale,
        })
        .collect();

    let now = laravel::now().timestamp();
    let chunks = deck.total_chunks.max(1);

    let cloned = db::transaction(async |_| {
        let mut cloned_tags = Vec::with_capacity(source_tags.len());
        for tag_brief in &source_tags {
            let (tag, _) = Tag::find_or_create_for_user(user.id, &tag_brief.name).await?;
            cloned_tags.push(tag);
        }

        let mut cloned = create!(Deck {
            user: &user,
            tag_id: cloned_tags.first().map(|tag| tag.id),
            title: &deck.title,
            description: deck.description.clone(),
            is_public: false,
            ai_provider: deck.ai_provider,
            model_name: &deck.model_name,
            generation_mode: deck.generation_mode,
            difficulty: deck.difficulty,
            density: deck.density,
            output_language: &deck.output_language,
            custom_instructions: deck.custom_instructions.clone(),
            status: DeckStatus::Ready,
            total_chunks: chunks,
            completed_chunks: chunks,
        })
        .await?;

        if !cloned_tags.is_empty() {
            Tag::sync_for_deck(&mut cloned, &cloned_tags).await?;
        }

        deck_items::insert_flashcards(cloned.id, &flashcard_items, now).await?;
        deck_items::insert_quiz_questions(cloned.id, &quiz_items, now).await?;

        Ok::<Deck, laravel::Error>(cloned)
    })
    .await?;

    inertia::flash("toast", "Saved a private copy to your decks.")?;

    Ok(redirect!(decks::show, &cloned))
}
