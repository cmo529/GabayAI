use std::collections::{HashMap, HashSet};

use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;
use laravel::{db, storage, workflow};

use crate::actions::deck_items::{self, NewFlashcardItem, NewQuizQuestionItem};
use crate::http::handlers::decks;
use crate::models::{Deck, DeckStatus, Flashcard, GenerationMode, QuizQuestion, Source, Tag, User};

#[laravel::input]
#[validate(authenticated)]
pub struct MergeDecksInput {
    #[validate(required, max_length(160))]
    pub title: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    #[validate(min_items(2), max_items(20))]
    pub deck_ids: Vec<u64>,
    #[serde(default)]
    pub delete_originals: bool,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<MergeDecksInput>,
) -> laravel::Result<Redirect> {
    let mut unique_ids = Vec::with_capacity(input.deck_ids.len());
    let mut seen_ids = HashSet::new();
    for id in input.deck_ids {
        if seen_ids.insert(id) {
            unique_ids.push(id);
        }
    }

    if unique_ids.len() < 2 {
        invalid!(deck_ids => "Select at least two distinct decks to merge.");
    }

    let fetched_decks = Deck::query()
        .filter(Deck::user_id.eq(user.id) & Deck::id.is_in(&unique_ids))
        .with((Deck::tag, Deck::tags))
        .get()
        .await?;

    if fetched_decks.len() != unique_ids.len() {
        invalid!(deck_ids => "One or more selected decks could not be found.");
    }

    let mut decks_by_id: HashMap<u64, Deck> = fetched_decks.into_iter().map(|d| (d.id, d)).collect();
    let mut ordered_decks = Vec::with_capacity(unique_ids.len());
    for id in &unique_ids {
        if let Some(deck) = decks_by_id.remove(id) {
            ordered_decks.push(deck);
        }
    }

    let (all_flashcards, all_questions) = tokio::try_join!(
        Flashcard::query()
            .filter(Flashcard::deck_id.is_in(&unique_ids))
            .order_by(Flashcard::source_chunk_index.asc())
            .order_by(Flashcard::id.asc())
            .get(),
        QuizQuestion::query()
            .filter(QuizQuestion::deck_id.is_in(&unique_ids))
            .order_by(QuizQuestion::source_chunk_index.asc())
            .order_by(QuizQuestion::id.asc())
            .get(),
    )?;

    let mut cards_by_deck: HashMap<u64, Vec<Flashcard>> = HashMap::new();
    for card in all_flashcards {
        cards_by_deck.entry(card.deck_id).or_default().push(card);
    }

    let mut questions_by_deck: HashMap<u64, Vec<QuizQuestion>> = HashMap::new();
    for question in all_questions {
        questions_by_deck.entry(question.deck_id).or_default().push(question);
    }

    let mut merged_tags: Vec<Tag> = Vec::new();
    let mut seen_tag_ids = HashSet::new();
    let mut flashcard_items = Vec::new();
    let mut quiz_items = Vec::new();

    for deck in &ordered_decks {
        for tag in deck.resolved_tags() {
            if seen_tag_ids.insert(tag.id)
                && let Some(full_tag) = Tag::first_where(Tag::id.eq(tag.id) & Tag::user_id.eq(user.id)).await?
            {
                merged_tags.push(full_tag);
            }
        }

        if let Some(cards) = cards_by_deck.remove(&deck.id) {
            for card in cards {
                flashcard_items.push(NewFlashcardItem {
                    source_chunk_index: 0,
                    source_citation: card.source_citation,
                    front: card.front,
                    back: card.back,
                    hint: card.hint,
                    explanation: card.explanation,
                });
            }
        }

        if let Some(questions) = questions_by_deck.remove(&deck.id) {
            for question in questions {
                quiz_items.push(NewQuizQuestionItem {
                    source_chunk_index: 0,
                    source_citation: question.source_citation,
                    question_type: question.question_type,
                    question: question.question,
                    options: question.options.0,
                    correct_index: question.correct_index,
                    correct_indices: question.correct_indices.0,
                    matching_pairs: question.matching_pairs.0,
                    accepted_answers: question.accepted_answers.0,
                    rationale: question.rationale,
                });
            }
        }
    }

    let generation_mode = match (!flashcard_items.is_empty(), !quiz_items.is_empty()) {
        (true, false) => GenerationMode::FlashcardsOnly,
        (false, true) => GenerationMode::QuizOnly,
        _ => GenerationMode::Both,
    };

    let (source_paths, workflow_run_ids) = if input.delete_originals {
        let paths: Vec<String> = Source::query()
            .filter(Source::deck_id.is_in(&unique_ids) & Source::storage_path.is_not_null())
            .pluck(Source::storage_path)
            .await?
            .into_iter()
            .flatten()
            .collect();
        let run_ids = ordered_decks
            .iter()
            .filter_map(|deck| deck.workflow_run_id)
            .collect::<Vec<_>>();
        (paths, run_ids)
    } else {
        (Vec::new(), Vec::new())
    };

    let now = laravel::now().timestamp();
    let primary_tag_id = merged_tags.first().map(|tag| tag.id);

    let merged = db::transaction_with_attempts(5, async |_| {
        let mut merged = create!(Deck {
            user: &user,
            tag_id: primary_tag_id,
            title: &input.title,
            description: input.description.clone(),
            is_public: false,
            model_name: "merged",
            generation_mode,
            status: DeckStatus::Ready,
            total_chunks: 1,
            completed_chunks: 1,
        })
        .await?;

        if !merged_tags.is_empty() {
            Tag::sync_for_deck(&mut merged, &merged_tags).await?;
        }

        deck_items::insert_flashcards(merged.id, &flashcard_items, now).await?;
        deck_items::insert_quiz_questions(merged.id, &quiz_items, now).await?;

        if input.delete_originals {
            Deck::query()
                .filter(Deck::user_id.eq(user.id) & Deck::id.is_in(&unique_ids))
                .delete()
                .await?;
        }

        Ok::<Deck, laravel::Error>(merged)
    })
    .await?;

    for run_id in workflow_run_ids {
        let _ = workflow::cancel(run_id).reason("Deck merged").await;
    }
    for path in source_paths {
        let _ = storage::delete(&path).await;
    }

    let toast = if input.delete_originals {
        format!("Merged {} decks and removed the originals.", ordered_decks.len())
    } else {
        format!("Created merged deck from {} decks.", ordered_decks.len())
    };
    inertia::flash("toast", toast)?;

    Ok(redirect!(decks::show, &merged))
}
