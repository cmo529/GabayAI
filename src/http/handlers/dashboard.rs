use laravel::broadcast::Channel;
use laravel::db::{self, col};
use laravel::inertia::{self, Page, props};
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::events::DeckGenerationProgressed;
use crate::models::{
    AiProvider, Deck, DeckBookmark, DeckPolicy, DeckStatus, DeckTagBrief, FlashcardProgress, ReviewLog, Tag, User,
    UserRole, normalize_tag_name,
};

const DASHBOARD_DECKS_PER_PAGE: u64 = 12;

#[derive(Serialize)]
pub struct DeckSummary {
    pub id: u64,
    pub user_id: u64,
    pub author_name: String,
    pub author_role: UserRole,
    pub tag_id: Option<u64>,
    pub tag_name: Option<String>,
    pub tags: Vec<DeckTagBrief>,
    pub title: String,
    pub description: Option<String>,
    pub is_public: bool,
    pub is_bookmarked: bool,
    pub archived_at: Option<Timestamp>,
    pub is_owner: bool,
    pub can_edit: bool,
    pub can_delete: bool,
    pub ai_provider: AiProvider,
    pub model_name: String,
    pub status: DeckStatus,
    pub total_chunks: i32,
    pub completed_chunks: i32,
    pub error_message: Option<String>,
    pub total_cards: u64,
    pub due_cards: u64,
    pub quiz_count: u64,
    pub updated_at: Timestamp,
}

impl DeckSummary {
    pub async fn from_decks(decks: Vec<Deck>, viewer: &User, _now_ts: Timestamp) -> laravel::Result<Vec<Self>> {
        let deck_ids: Vec<u64> = decks.iter().map(|deck| deck.id).collect();
        let now = laravel::now();
        let (due_by_deck, bookmarked_ids) = tokio::try_join!(
            FlashcardProgress::due_counts_for_user_with_limits(viewer, &decks, now),
            DeckBookmark::bookmarked_ids_for_user(viewer.id, &deck_ids),
        )?;
        let mut summaries = Vec::with_capacity(decks.len());

        for deck in decks {
            let due_cards = due_by_deck.get(&deck.id).copied().unwrap_or(0);
            let is_bookmarked = bookmarked_ids.contains(&deck.id);
            let is_owner = deck.user_id == viewer.id;
            let can_edit = viewer.can(DeckPolicy::update, &deck).await?;
            let can_delete = viewer.can(DeckPolicy::delete, &deck).await?;
            let (author_name, author_role) = deck
                .user
                .try_loaded()
                .map(|author| (author.name.clone(), author.role))
                .unwrap_or_else(|| (String::from("Unknown"), UserRole::User));
            let tags = deck.resolved_tags();
            let tag_id = deck.tag_id.or_else(|| tags.first().map(|tag| tag.id));
            let tag_name = tags
                .iter()
                .find(|tag| Some(tag.id) == tag_id)
                .map(|tag| tag.name.clone())
                .or_else(|| deck.tag.as_ref().map(|tag| tag.name.clone()));

            summaries.push(Self {
                id: deck.id,
                user_id: deck.user_id,
                author_name,
                author_role,
                tag_id,
                tag_name,
                tags,
                title: deck.title,
                description: deck.description,
                is_public: deck.is_public,
                is_bookmarked,
                archived_at: deck.archived_at,
                is_owner,
                can_edit,
                can_delete,
                ai_provider: deck.ai_provider,
                model_name: deck.model_name,
                status: deck.status,
                total_chunks: deck.total_chunks,
                completed_chunks: deck.completed_chunks,
                error_message: deck.error_message,
                total_cards: deck.flashcards.count(),
                due_cards,
                quiz_count: deck.quiz_questions.count(),
                updated_at: deck.updated_at,
            });
        }

        Ok(summaries)
    }
}

#[derive(Serialize)]
pub struct DashboardStats {
    pub total_decks: u64,
    pub archived_decks_count: u64,
    pub total_due_cards: u64,
    pub reviewed_today: u64,
    pub public_decks_count: u64,
}

#[laravel::query]
pub struct DashboardQuery {
    #[default = false]
    pub archived: bool,
    pub q: Option<String>,
    pub tag: Option<String>,
    pub visibility: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct NormalizedDashboardFilters {
    pub q: String,
    pub tag: String,
    pub visibility: String,
    pub archived: bool,
}

#[laravel::auth::page(home)]
pub async fn show(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<DashboardQuery>,
) -> laravel::Result<Page> {
    let user_id = user.id;
    let show_archived = query.archived;
    let search = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(str::to_owned);
    let tag_filter = match query.tag.as_deref().map(str::trim) {
        Some("untagged") => Some("untagged".to_owned()),
        Some(raw) if raw.parse::<u64>().is_ok_and(|id| id > 0) => Some(raw.to_owned()),
        _ => None,
    };
    let visibility_filter = match query.visibility.as_deref().map(str::trim) {
        Some("private") => "private".to_owned(),
        Some("public") => "public".to_owned(),
        _ => String::new(),
    };

    let normalized_filters = NormalizedDashboardFilters {
        q: search.clone().unwrap_or_default(),
        tag: tag_filter.clone().unwrap_or_default(),
        visibility: visibility_filter.clone(),
        archived: show_archived,
    };

    let viewer_for_decks = user.clone();
    let viewer_for_pagination = user.clone();
    let viewer_for_stats = user;
    let filters_for_decks = normalized_filters.clone();
    let filters_for_pagination = normalized_filters.clone();
    let user_channel = Channel::private(format!("users.{user_id}.decks"))?;

    Ok(inertia::render(
        "Dashboard",
        props! {
            decks => inertia::lazy(async move || {
                let (summaries, _) = load_deck_page(&viewer_for_decks, &filters_for_decks).await?;
                Ok::<_, laravel::Error>(summaries)
            })
            .live(inertia::on_channel::<DeckGenerationProgressed>(user_channel.clone()))
            .throttle(500.milliseconds()),
            decks_pagination => inertia::lazy(async move || {
                let (_, paginator) = load_deck_page(&viewer_for_pagination, &filters_for_pagination).await?;
                Ok::<_, laravel::Error>(paginator)
            })
            .live(inertia::on_channel::<DeckGenerationProgressed>(user_channel.clone()))
            .throttle(500.milliseconds()),
            tags => inertia::lazy(async move || Tag::list_for_user(user_id).await),
            stats => inertia::defer(async move || load_stats(&viewer_for_stats).await)
                .live(inertia::on_channel::<DeckGenerationProgressed>(user_channel)),
            showing_archived => show_archived,
            filters => normalized_filters,
        },
    ))
}

async fn load_deck_page(
    viewer: &User,
    filters: &NormalizedDashboardFilters,
) -> laravel::Result<(Vec<DeckSummary>, Paginator<()>)> {
    let now = laravel::now().timestamp();

    let mut query = Deck::query().filter(Deck::user_id.eq(viewer.id));
    if filters.archived {
        query = query.filter(Deck::archived_at.is_not_null());
    } else {
        query = query.filter(Deck::archived_at.is_null());
    }

    match filters.visibility.as_str() {
        "private" => {
            query = query.filter(Deck::is_public.eq(false));
        }
        "public" => {
            query = query.filter(Deck::is_public.eq(true));
        }
        _ => {}
    }

    if filters.tag == "untagged" {
        query = query.filter(
            Deck::tag_id.is_null()
                & !db::exists(db::table("deck_tag").filter(col("deck_tag.deck_id").eq(col("decks.id")))),
        );
    } else if let Ok(tag_id) = filters.tag.parse::<u64>()
        && tag_id > 0
    {
        let matching_deck_ids = Tag::deck_ids_for_user_tag_with_archive(viewer.id, tag_id, filters.archived).await?;
        if matching_deck_ids.is_empty() {
            query = query.filter(Deck::id.eq(0));
        } else {
            query = query.filter(Deck::id.is_in(matching_deck_ids));
        }
    }

    if !filters.q.is_empty() {
        let term = &filters.q;
        let term_normalized = normalize_tag_name(term);
        let matching_deck_ids =
            Tag::deck_ids_for_user_tag_search(viewer.id, term, &term_normalized, filters.archived).await?;
        if matching_deck_ids.is_empty() {
            query = query.filter(Deck::title.contains(term) | Deck::description.contains(term));
        } else {
            query = query.filter(
                Deck::title.contains(term) | Deck::description.contains(term) | Deck::id.is_in(matching_deck_ids),
            );
        }
    }

    let paginated = query
        .with((Deck::user, Deck::tag, Deck::tags))
        .with_count((Deck::flashcards, Deck::quiz_questions))
        .order_by(Deck::created_at.desc())
        .order_by(Deck::id.desc())
        .paginate(DASHBOARD_DECKS_PER_PAGE)
        .await?;

    let total = paginated.total();
    let per_page = paginated.per_page();
    let current_page = paginated.current_page();
    let decks = paginated.into_items();
    let summaries = DeckSummary::from_decks(decks, viewer, now).await?;
    let meta_paginator = Paginator::new(vec![(); summaries.len()], total, per_page, current_page)
        .on_each_side(1)
        .with_query_string();

    Ok((summaries, meta_paginator))
}

async fn load_stats(user: &User) -> laravel::Result<DashboardStats> {
    let user_id = user.id;
    let now = laravel::now();
    let start_of_today = now.start_of_day()?.timestamp();

    let (owned_decks, archived_decks_count, reviewed_today, public_decks_count) = tokio::try_join!(
        Deck::query()
            .filter(Deck::user_id.eq(user_id) & Deck::archived_at.is_null())
            .get(),
        Deck::query()
            .filter(Deck::user_id.eq(user_id) & Deck::archived_at.is_not_null())
            .count(),
        ReviewLog::query()
            .filter(ReviewLog::user_id.eq(user_id) & ReviewLog::reviewed_at.ge(start_of_today))
            .count(),
        Deck::query()
            .filter(Deck::is_public.eq(true) & Deck::archived_at.is_null())
            .count(),
    )?;

    let total_decks = owned_decks.len() as u64;
    let total_due_cards = FlashcardProgress::total_due_for_user_with_limits(user, &owned_decks, now).await?;

    Ok(DashboardStats {
        total_decks,
        archived_decks_count,
        total_due_cards,
        reviewed_today,
        public_decks_count,
    })
}
