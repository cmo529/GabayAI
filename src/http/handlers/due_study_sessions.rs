use std::collections::{HashMap, HashSet};

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::study_sessions::{apply_daily_limits_to_due_cards, is_hard_or_lapsed};
use crate::models::{Deck, Flashcard, FlashcardProgress, StarredFlashcard, Tag, User};

#[laravel::query]
pub struct DueStudyQuery {
    pub tag: Option<u64>,
    pub mode: Option<String>,
}

#[derive(Serialize)]
pub struct StudyCard {
    #[serde(flatten)]
    pub card: Flashcard,
    pub deck_title: Option<String>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<DueStudyQuery>,
) -> laravel::Result<Page> {
    let now_dt = laravel::now();
    let now = now_dt.timestamp();

    let selected_tag = if let Some(tag_id) = query.tag {
        Tag::first_where(Tag::id.eq(tag_id) & Tag::user_id.eq(user.id)).await?
    } else {
        None
    };

    let decks = if let Some(ref tag) = selected_tag {
        let matching_deck_ids = Tag::deck_ids_for_user_tag(user.id, tag.id).await?;
        if matching_deck_ids.is_empty() {
            Vec::new()
        } else {
            Deck::query()
                .filter(Deck::user_id.eq(user.id) & Deck::archived_at.is_null() & Deck::id.is_in(matching_deck_ids))
                .order_by(Deck::id.asc())
                .get()
                .await?
        }
    } else {
        Deck::query()
            .filter(Deck::user_id.eq(user.id) & Deck::archived_at.is_null())
            .order_by(Deck::id.asc())
            .get()
            .await?
    };

    let deck_ids: Vec<u64> = decks.iter().map(|deck| deck.id).collect();
    let titles_by_deck: HashMap<u64, String> = decks.iter().map(|deck| (deck.id, deck.title.clone())).collect();

    let (all_cards, starred_flashcard_ids) = if deck_ids.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        tokio::try_join!(
            Flashcard::query()
                .filter(Flashcard::deck_id.is_in(&deck_ids))
                .order_by(Flashcard::id.asc())
                .get(),
            StarredFlashcard::ids_for_user_in_decks(user.id, &deck_ids),
        )?
    };

    let total_cards = all_cards.len() as u64;
    let mut resolved_cards = FlashcardProgress::apply_for_user_decks(user.id, &decks, all_cards, now).await?;
    let starred_set: HashSet<u64> = starred_flashcard_ids.iter().copied().collect();

    let (study_mode, daily_limits) = if query.mode.as_deref() == Some("hard") {
        resolved_cards.retain(is_hard_or_lapsed);
        resolved_cards.sort_by(|a, b| a.next_review_at.cmp(&b.next_review_at).then_with(|| a.id.cmp(&b.id)));
        ("hard", None)
    } else if query.mode.as_deref() == Some("starred") {
        resolved_cards.retain(|card| starred_set.contains(&card.id));
        resolved_cards.sort_by(|a, b| a.next_review_at.cmp(&b.next_review_at).then_with(|| a.id.cmp(&b.id)));
        ("starred", None)
    } else {
        resolved_cards.retain(|card| card.next_review_at <= now);
        let (limited_cards, status) = apply_daily_limits_to_due_cards(&user, resolved_cards, now_dt).await?;
        resolved_cards = limited_cards;
        ("due", Some(status))
    };

    let study_cards: Vec<StudyCard> = resolved_cards
        .into_iter()
        .map(|card| {
            let deck_title = titles_by_deck.get(&card.deck_id).cloned();
            StudyCard { card, deck_title }
        })
        .collect();

    let session_title = match (&selected_tag, study_mode) {
        (Some(tag), "hard") => format!("Hard Cards — {}", tag.name),
        (Some(tag), "starred") => format!("Starred Cards — {}", tag.name),
        (Some(tag), _) => format!("Due Cards — {}", tag.name),
        (None, "hard") => "Hard & Lapsed Cards".to_owned(),
        (None, "starred") => "Starred Cards".to_owned(),
        (None, _) => "All Due Cards".to_owned(),
    };

    Ok(inertia::render(
        "Study/Show",
        props! {
            deck => Option::<Deck>::None,
            session_title,
            study_mode,
            scheduler => user.scheduler,
            daily_limits,
            cards => study_cards,
            starred_flashcard_ids,
            total_cards,
            practice_all => false,
        },
    ))
}
