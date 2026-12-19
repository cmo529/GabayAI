use laravel::http::Download;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::shared_decks;
use crate::models::{Deck, DeckPolicy, Flashcard, QuizQuestion, User};
use crate::services::card_tabular::TabularFormat;
use crate::services::{card_json, card_tabular};

#[laravel::query]
pub struct ExportCardsQuery {
    pub format: Option<String>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    mut deck: Deck,
    session: Session,
    Query(query): Query<ExportCardsQuery>,
) -> laravel::Result<Download> {
    let share_token = shared_decks::token_for_deck(&session, deck.id);
    user.authorize(DeckPolicy::view_with_token, (&deck, share_token.as_deref()))
        .await?;

    let format = query
        .format
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase);

    let flashcards = Flashcard::query()
        .filter(Flashcard::deck_id.eq(deck.id))
        .order_by(Flashcard::source_chunk_index.asc())
        .order_by(Flashcard::id.asc())
        .get()
        .await?;

    match format.as_deref() {
        None | Some("json") => {
            let quiz_questions = QuizQuestion::query()
                .filter(QuizQuestion::deck_id.eq(deck.id))
                .order_by(QuizQuestion::source_chunk_index.asc())
                .order_by(QuizQuestion::id.asc())
                .get()
                .await?;
            let json =
                card_json::serialize_deck_cards(&deck, &flashcards, &quiz_questions, laravel::now().timestamp())?;
            let filename = card_json::export_filename(&deck.title);
            Ok(Download::new(filename, json).with_header("content-type", "application/json; charset=utf-8"))
        }
        Some("csv") => {
            let csv = card_tabular::serialize_deck_csv(&flashcards);
            let filename = card_tabular::export_filename(&deck.title, TabularFormat::Csv);
            Ok(Download::new(filename, csv).with_header("content-type", TabularFormat::Csv.content_type()))
        }
        Some("tsv") => {
            let tsv = card_tabular::serialize_deck_tsv(&flashcards);
            let filename = card_tabular::export_filename(&deck.title, TabularFormat::Tsv);
            Ok(Download::new(filename, tsv).with_header("content-type", TabularFormat::Tsv.content_type()))
        }
        Some("anki") => {
            deck.load((Deck::tag, Deck::tags)).await?;
            let tags = deck.resolved_tags();
            let anki = card_tabular::serialize_deck_anki_tsv(&flashcards, &tags);
            let filename = card_tabular::export_filename(&deck.title, TabularFormat::AnkiTsv);
            Ok(Download::new(filename, anki).with_header("content-type", TabularFormat::AnkiTsv.content_type()))
        }
        Some(_) => invalid!(format => "Unsupported export format. Use json, csv, tsv, or anki."),
    }
}
