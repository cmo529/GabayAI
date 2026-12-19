use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use serde::Serialize;

use crate::http::handlers::dashboard::DeckSummary;
use crate::models::{Deck, DeckBookmark, User, normalize_tag_name};

const PUBLIC_DECKS_PER_PAGE: u64 = 12;

#[laravel::query]
pub struct PublicDeckFilters {
    pub q: Option<String>,
    pub tag: Option<String>,
    pub sort: Option<String>,
    #[default = false]
    pub mine: bool,
    #[default = false]
    pub saved: bool,
}

#[derive(Serialize)]
pub struct NormalizedPublicFilters {
    pub q: String,
    pub tag: String,
    pub sort: String,
    pub mine: bool,
    pub saved: bool,
}

#[derive(Serialize)]
pub struct PublicTagSummary {
    pub name: String,
    pub normalized_name: String,
    pub decks_count: u64,
}

#[derive(db::FromRow)]
struct PublicTagRow {
    name: String,
    normalized_name: String,
    decks_count: i64,
}

#[derive(db::FromRow)]
struct PublicDeckIdRow {
    deck_id: i64,
}

#[derive(db::FromRow)]
struct CountRow {
    total_count: i64,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<PublicDeckFilters>,
) -> laravel::Result<Page> {
    let search = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(str::to_owned);

    let tag_filter = filters
        .tag
        .as_deref()
        .map(normalize_tag_name)
        .filter(|tag| !tag.is_empty());

    let sort = match filters.sort.as_deref() {
        Some("cards") => "cards",
        Some("title") => "title",
        _ => "newest",
    };

    let mut query = Deck::query()
        .filter(Deck::is_public.eq(true) & Deck::archived_at.is_null())
        .with((Deck::user, Deck::tag, Deck::tags))
        .with_count((Deck::flashcards, Deck::quiz_questions));

    if filters.mine {
        query = query.filter(Deck::user_id.eq(user.id));
    }

    if filters.saved {
        let saved_ids = DeckBookmark::query()
            .filter(DeckBookmark::user_id.eq(user.id))
            .select_column(DeckBookmark::deck_id);
        query = query.filter(Deck::id.is_in(saved_ids));
    }

    if let Some(ref normalized_tag) = tag_filter {
        let matching_deck_ids = public_deck_ids_for_exact_tag(normalized_tag).await?;
        if matching_deck_ids.is_empty() {
            query = query.filter(Deck::id.eq(0));
        } else {
            query = query.filter(Deck::id.is_in(matching_deck_ids));
        }
    }

    if let Some(ref term) = search {
        let term_normalized = normalize_tag_name(term);
        let matching_deck_ids = public_deck_ids_for_tag_search(term, &term_normalized).await?;
        if matching_deck_ids.is_empty() {
            query = query.filter(Deck::title.contains(term) | Deck::description.contains(term));
        } else {
            query = query.filter(
                Deck::title.contains(term) | Deck::description.contains(term) | Deck::id.is_in(matching_deck_ids),
            );
        }
    }

    query = match sort {
        "cards" => query
            .order_by(
                db::raw!(
                    "(SELECT COUNT(*) FROM flashcards WHERE flashcards.deck_id = decks.id) + \
                     (SELECT COUNT(*) FROM quiz_questions WHERE quiz_questions.deck_id = decks.id)"
                )
                .desc(),
            )
            .order_by(Deck::id.desc()),
        "title" => query.order_by(Deck::title.asc()).order_by(Deck::id.desc()),
        _ => query.order_by(Deck::created_at.desc()).order_by(Deck::id.desc()),
    };

    let owner_scope = filters.mine.then_some(user.id);
    let saved_scope = filters.saved.then_some(user.id);
    let scoped_mine_future = async {
        if filters.mine {
            let mut q = Deck::query()
                .filter(Deck::is_public.eq(true) & Deck::archived_at.is_null() & Deck::user_id.eq(user.id));
            if filters.saved {
                let saved_ids = DeckBookmark::query()
                    .filter(DeckBookmark::user_id.eq(user.id))
                    .select_column(DeckBookmark::deck_id);
                q = q.filter(Deck::id.is_in(saved_ids));
            }
            q.count().await
        } else {
            Ok(0)
        }
    };

    let (paginated, total_public_decks, scoped_mine_decks, saved_public_decks_count, public_tags) = tokio::try_join!(
        query.paginate(PUBLIC_DECKS_PER_PAGE),
        Deck::query()
            .filter(Deck::is_public.eq(true) & Deck::archived_at.is_null())
            .count(),
        scoped_mine_future,
        count_saved_public_decks(user.id),
        load_public_tags(owner_scope, saved_scope),
    )?;

    let scoped_public_decks = if filters.mine {
        scoped_mine_decks
    } else if filters.saved {
        saved_public_decks_count
    } else {
        total_public_decks
    };

    let total = paginated.total();
    let per_page = paginated.per_page();
    let current_page = paginated.current_page();
    let page_decks = paginated.into_items();
    let summaries = DeckSummary::from_decks(page_decks, &user, laravel::now().timestamp()).await?;

    let paginated_decks = Paginator::new(summaries, total, per_page, current_page)
        .on_each_side(1)
        .with_query_string();

    let normalized_filters = NormalizedPublicFilters {
        q: search.unwrap_or_default(),
        tag: tag_filter.unwrap_or_default(),
        sort: sort.to_owned(),
        mine: filters.mine,
        saved: filters.saved,
    };

    Ok(inertia::render(
        "Decks/PublicIndex",
        props! {
            decks => paginated_decks,
            total_public_decks,
            scoped_public_decks,
            saved_public_decks_count,
            tags => public_tags,
            filters => normalized_filters,
        },
    ))
}

async fn count_saved_public_decks(user_id: u64) -> laravel::Result<u64> {
    let is_public = true;
    let rows: Vec<CountRow> = db::query!(
        "SELECT COUNT(*) AS total_count \
         FROM deck_bookmarks b \
         INNER JOIN decks d ON d.id = b.deck_id \
         WHERE b.user_id = {user_id} AND d.is_public = {is_public} AND d.archived_at IS NULL"
    )
    .select_as()
    .await?;

    Ok(rows
        .into_iter()
        .next()
        .and_then(|row| u64::try_from(row.total_count).ok())
        .unwrap_or(0))
}

async fn public_deck_ids_for_exact_tag(normalized_tag: &str) -> laravel::Result<Vec<u64>> {
    let is_public = true;
    let rows: Vec<PublicDeckIdRow> = db::query!(
        "SELECT DISTINCT d.id AS deck_id \
         FROM decks d \
         INNER JOIN ( \
             SELECT dt.deck_id, dt.tag_id FROM deck_tag dt \
             UNION \
             SELECT d2.id AS deck_id, d2.tag_id FROM decks d2 WHERE d2.tag_id IS NOT NULL \
         ) rel ON rel.deck_id = d.id \
         INNER JOIN tags t ON t.id = rel.tag_id \
         WHERE d.is_public = {is_public} AND d.archived_at IS NULL AND t.normalized_name = {normalized_tag}"
    )
    .select_as()
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| u64::try_from(row.deck_id).ok())
        .collect())
}

async fn public_deck_ids_for_tag_search(term: &str, term_normalized: &str) -> laravel::Result<Vec<u64>> {
    let is_public = true;
    let like_term = format!("%{term}%");
    let like_norm = format!("%{term_normalized}%");
    let rows: Vec<PublicDeckIdRow> = db::query!(
        "SELECT DISTINCT d.id AS deck_id \
         FROM decks d \
         INNER JOIN ( \
             SELECT dt.deck_id, dt.tag_id FROM deck_tag dt \
             UNION \
             SELECT d2.id AS deck_id, d2.tag_id FROM decks d2 WHERE d2.tag_id IS NOT NULL \
         ) rel ON rel.deck_id = d.id \
         INNER JOIN tags t ON t.id = rel.tag_id \
         WHERE d.is_public = {is_public} AND d.archived_at IS NULL \
           AND (t.name LIKE {like_term} OR t.normalized_name LIKE {like_norm})"
    )
    .select_as()
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| u64::try_from(row.deck_id).ok())
        .collect())
}

async fn load_public_tags(owner_id: Option<u64>, saved_user_id: Option<u64>) -> laravel::Result<Vec<PublicTagSummary>> {
    let is_public = true;
    let rows: Vec<PublicTagRow> =
        match (owner_id, saved_user_id) {
            (Some(user_id), Some(saved_uid)) => db::query!(
                "SELECT MIN(t.name) AS name, t.normalized_name AS normalized_name, COUNT(DISTINCT d.id) AS decks_count \
                 FROM decks d \
                 INNER JOIN ( \
                     SELECT dt.deck_id, dt.tag_id FROM deck_tag dt \
                     UNION \
                     SELECT d2.id AS deck_id, d2.tag_id FROM decks d2 WHERE d2.tag_id IS NOT NULL \
                 ) rel ON rel.deck_id = d.id \
                 INNER JOIN tags t ON t.id = rel.tag_id \
                 INNER JOIN deck_bookmarks b ON b.deck_id = d.id AND b.user_id = {saved_uid} \
                 WHERE d.is_public = {is_public} AND d.archived_at IS NULL AND d.user_id = {user_id} \
                 GROUP BY t.normalized_name \
                 ORDER BY t.normalized_name ASC"
            )
            .select_as()
            .await?,
            (Some(user_id), None) => db::query!(
                "SELECT MIN(t.name) AS name, t.normalized_name AS normalized_name, COUNT(DISTINCT d.id) AS decks_count \
                 FROM decks d \
                 INNER JOIN ( \
                     SELECT dt.deck_id, dt.tag_id FROM deck_tag dt \
                     UNION \
                     SELECT d2.id AS deck_id, d2.tag_id FROM decks d2 WHERE d2.tag_id IS NOT NULL \
                 ) rel ON rel.deck_id = d.id \
                 INNER JOIN tags t ON t.id = rel.tag_id \
                 WHERE d.is_public = {is_public} AND d.archived_at IS NULL AND d.user_id = {user_id} \
                 GROUP BY t.normalized_name \
                 ORDER BY t.normalized_name ASC"
            )
            .select_as()
            .await?,
            (None, Some(saved_uid)) => db::query!(
                "SELECT MIN(t.name) AS name, t.normalized_name AS normalized_name, COUNT(DISTINCT d.id) AS decks_count \
                 FROM decks d \
                 INNER JOIN ( \
                     SELECT dt.deck_id, dt.tag_id FROM deck_tag dt \
                     UNION \
                     SELECT d2.id AS deck_id, d2.tag_id FROM decks d2 WHERE d2.tag_id IS NOT NULL \
                 ) rel ON rel.deck_id = d.id \
                 INNER JOIN tags t ON t.id = rel.tag_id \
                 INNER JOIN deck_bookmarks b ON b.deck_id = d.id AND b.user_id = {saved_uid} \
                 WHERE d.is_public = {is_public} AND d.archived_at IS NULL \
                 GROUP BY t.normalized_name \
                 ORDER BY t.normalized_name ASC"
            )
            .select_as()
            .await?,
            (None, None) => db::query!(
                "SELECT MIN(t.name) AS name, t.normalized_name AS normalized_name, COUNT(DISTINCT d.id) AS decks_count \
                 FROM decks d \
                 INNER JOIN ( \
                     SELECT dt.deck_id, dt.tag_id FROM deck_tag dt \
                     UNION \
                     SELECT d2.id AS deck_id, d2.tag_id FROM decks d2 WHERE d2.tag_id IS NOT NULL \
                 ) rel ON rel.deck_id = d.id \
                 INNER JOIN tags t ON t.id = rel.tag_id \
                 WHERE d.is_public = {is_public} AND d.archived_at IS NULL \
                 GROUP BY t.normalized_name \
                 ORDER BY t.normalized_name ASC"
            )
            .select_as()
            .await?,
        };

    Ok(rows
        .into_iter()
        .map(|row| PublicTagSummary {
            name: row.name,
            normalized_name: row.normalized_name,
            decks_count: u64::try_from(row.decks_count).unwrap_or(0),
        })
        .collect())
}
