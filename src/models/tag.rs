use std::collections::{HashMap, HashSet};

use laravel::auth::{Access, policy};
use laravel::db;
use laravel::model::{
    BelongsTo, BelongsToMany, Faker, FoundOrCreated, HasMany, IntoCreate, create, factory, model, update,
};
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::{Deck, User};

pub const MAX_TAG_NAME_CHARS: usize = 60;
pub const MAX_TAGS_PER_DECK: usize = 10;

pub fn clean_tag_name(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn normalize_tag_name(raw: &str) -> String {
    clean_tag_name(raw).to_lowercase()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DeckTagBrief {
    pub id: u64,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct TagSummary {
    pub id: u64,
    pub name: String,
    pub decks_count: u64,
}

#[derive(db::FromRow)]
struct TagCountRow {
    id: i64,
    name: String,
    decks_count: i64,
}

#[derive(db::FromRow)]
struct SingleTagCountRow {
    decks_count: i64,
}

#[derive(db::FromRow)]
struct DeckIdRow {
    deck_id: i64,
}

#[model]
pub struct Tag {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    #[serde(skip)]
    pub normalized_name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many]
    pub decks: HasMany<Deck>,
    #[belongs_to_many]
    pub tagged_decks: BelongsToMany<Deck>,
}

impl Tag {
    pub async fn list_for_user(user_id: u64) -> laravel::Result<Vec<TagSummary>> {
        let rows: Vec<TagCountRow> = db::query!(
            "SELECT t.id AS id, t.name AS name, COUNT(DISTINCT d.id) AS decks_count \
             FROM tags t \
             LEFT JOIN ( \
                 SELECT dt.tag_id, dt.deck_id FROM deck_tag dt \
                 UNION \
                 SELECT d2.tag_id, d2.id AS deck_id FROM decks d2 WHERE d2.tag_id IS NOT NULL \
             ) rel ON rel.tag_id = t.id \
             LEFT JOIN decks d ON d.id = rel.deck_id AND d.user_id = {user_id} AND d.archived_at IS NULL \
             WHERE t.user_id = {user_id} \
             GROUP BY t.id, t.name \
             ORDER BY LOWER(t.name) ASC, t.id ASC"
        )
        .select_as()
        .await?;

        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let id = u64::try_from(row.id).ok()?;
                let decks_count = u64::try_from(row.decks_count).unwrap_or(0);
                Some(TagSummary {
                    id,
                    name: row.name,
                    decks_count,
                })
            })
            .collect())
    }

    pub async fn count_decks_for_tag(user_id: u64, tag_id: u64) -> laravel::Result<u64> {
        let rows: Vec<SingleTagCountRow> = db::query!(
            "SELECT COUNT(DISTINCT d.id) AS decks_count \
             FROM ( \
                 SELECT dt.deck_id FROM deck_tag dt WHERE dt.tag_id = {tag_id} \
                 UNION \
                 SELECT d2.id AS deck_id FROM decks d2 WHERE d2.tag_id = {tag_id} \
             ) rel \
             INNER JOIN decks d ON d.id = rel.deck_id AND d.user_id = {user_id} AND d.archived_at IS NULL"
        )
        .select_as()
        .await?;

        Ok(rows
            .into_iter()
            .next()
            .and_then(|row| u64::try_from(row.decks_count).ok())
            .unwrap_or(0))
    }

    pub async fn deck_ids_for_user_tag(user_id: u64, tag_id: u64) -> laravel::Result<Vec<u64>> {
        Self::deck_ids_for_user_tag_with_archive(user_id, tag_id, false).await
    }

    pub async fn deck_ids_for_user_tag_with_archive(
        user_id: u64,
        tag_id: u64,
        archived: bool,
    ) -> laravel::Result<Vec<u64>> {
        let rows: Vec<DeckIdRow> = if archived {
            db::query!(
                "SELECT DISTINCT d.id AS deck_id \
                 FROM ( \
                     SELECT dt.deck_id FROM deck_tag dt WHERE dt.tag_id = {tag_id} \
                     UNION \
                     SELECT d2.id AS deck_id FROM decks d2 WHERE d2.tag_id = {tag_id} \
                 ) rel \
                 INNER JOIN decks d ON d.id = rel.deck_id AND d.user_id = {user_id} AND d.archived_at IS NOT NULL \
                 ORDER BY d.id ASC"
            )
            .select_as()
            .await?
        } else {
            db::query!(
                "SELECT DISTINCT d.id AS deck_id \
                 FROM ( \
                     SELECT dt.deck_id FROM deck_tag dt WHERE dt.tag_id = {tag_id} \
                     UNION \
                     SELECT d2.id AS deck_id FROM decks d2 WHERE d2.tag_id = {tag_id} \
                 ) rel \
                 INNER JOIN decks d ON d.id = rel.deck_id AND d.user_id = {user_id} AND d.archived_at IS NULL \
                 ORDER BY d.id ASC"
            )
            .select_as()
            .await?
        };

        Ok(rows
            .into_iter()
            .filter_map(|row| u64::try_from(row.deck_id).ok())
            .collect())
    }

    pub async fn deck_ids_for_user_tag_search(
        user_id: u64,
        term: &str,
        term_normalized: &str,
        archived: bool,
    ) -> laravel::Result<Vec<u64>> {
        let like_term = format!("%{term}%");
        let like_norm = format!("%{term_normalized}%");
        let rows: Vec<DeckIdRow> = if archived {
            db::query!(
                "SELECT DISTINCT d.id AS deck_id \
                 FROM decks d \
                 INNER JOIN ( \
                     SELECT dt.deck_id, dt.tag_id FROM deck_tag dt \
                     UNION \
                     SELECT d2.id AS deck_id, d2.tag_id FROM decks d2 WHERE d2.tag_id IS NOT NULL \
                 ) rel ON rel.deck_id = d.id \
                 INNER JOIN tags t ON t.id = rel.tag_id \
                 WHERE d.user_id = {user_id} AND d.archived_at IS NOT NULL \
                   AND (t.name LIKE {like_term} OR t.normalized_name LIKE {like_norm}) \
                 ORDER BY d.id ASC"
            )
            .select_as()
            .await?
        } else {
            db::query!(
                "SELECT DISTINCT d.id AS deck_id \
                 FROM decks d \
                 INNER JOIN ( \
                     SELECT dt.deck_id, dt.tag_id FROM deck_tag dt \
                     UNION \
                     SELECT d2.id AS deck_id, d2.tag_id FROM decks d2 WHERE d2.tag_id IS NOT NULL \
                 ) rel ON rel.deck_id = d.id \
                 INNER JOIN tags t ON t.id = rel.tag_id \
                 WHERE d.user_id = {user_id} AND d.archived_at IS NULL \
                   AND (t.name LIKE {like_term} OR t.normalized_name LIKE {like_norm}) \
                 ORDER BY d.id ASC"
            )
            .select_as()
            .await?
        };

        Ok(rows
            .into_iter()
            .filter_map(|row| u64::try_from(row.deck_id).ok())
            .collect())
    }

    pub async fn find_or_create_for_user(user_id: u64, raw_name: &str) -> laravel::Result<(Tag, bool)> {
        let cleaned = clean_tag_name(raw_name);
        let normalized = cleaned.to_lowercase();

        let result = Tag::first_or_create(
            Tag::user_id.eq(user_id) & Tag::normalized_name.eq(&normalized),
            create!(Tag { name: cleaned, .. }),
        )
        .found_or_created()
        .await?;

        match result {
            FoundOrCreated::Created(tag) => Ok((tag, true)),
            FoundOrCreated::Found(tag) => Ok((tag, false)),
        }
    }

    pub async fn resolve_for_user(
        user_id: u64,
        tag_id: Option<u64>,
        tag_name: Option<&str>,
    ) -> laravel::Result<Option<Tag>> {
        if let Some(raw_name) = tag_name {
            let cleaned = clean_tag_name(raw_name);
            if !cleaned.is_empty() {
                if cleaned.chars().count() > MAX_TAG_NAME_CHARS {
                    invalid!(tag_name => "Tag name may not exceed 60 characters.");
                }
                let (tag, _) = Self::find_or_create_for_user(user_id, &cleaned).await?;
                return Ok(Some(tag));
            }
        }

        if let Some(id) = tag_id {
            let Some(tag) = Tag::first_where(Tag::id.eq(id) & Tag::user_id.eq(user_id)).await? else {
                invalid!(tag_id => "Selected tag was not found.");
            };
            return Ok(Some(tag));
        }

        Ok(None)
    }

    pub async fn resolve_many_for_user(
        user_id: u64,
        tag_ids: &[u64],
        tag_names: &[String],
        legacy_tag_id: Option<u64>,
        legacy_tag_name: Option<&str>,
    ) -> laravel::Result<Vec<Tag>> {
        let mut unique_ids = Vec::new();
        let mut seen_ids = HashSet::new();
        for &id in tag_ids {
            if seen_ids.insert(id) {
                unique_ids.push(id);
            }
        }

        let cleaned_legacy_name = legacy_tag_name.map(clean_tag_name).filter(|name| !name.is_empty());

        if let Some(ref cleaned) = cleaned_legacy_name
            && cleaned.chars().count() > MAX_TAG_NAME_CHARS
        {
            invalid!(tag_name => "Tag name may not exceed 60 characters.");
        }

        let mut cleaned_names = Vec::new();
        for raw_name in tag_names {
            let cleaned = clean_tag_name(raw_name);
            if cleaned.is_empty() {
                continue;
            }
            if cleaned.chars().count() > MAX_TAG_NAME_CHARS {
                invalid!(tag_names => "Tag name may not exceed 60 characters.");
            }
            cleaned_names.push(cleaned);
        }

        let mut resolved = Vec::new();
        let mut resolved_ids = HashSet::new();

        if !unique_ids.is_empty() {
            let owned_tags = Tag::query()
                .filter(Tag::user_id.eq(user_id) & Tag::id.is_in(&unique_ids))
                .get()
                .await?;
            let by_id: HashMap<u64, Tag> = owned_tags.into_iter().map(|t| (t.id, t)).collect();
            for id in unique_ids {
                let Some(tag) = by_id.get(&id) else {
                    invalid!(tag_ids => "One or more selected tags were not found.");
                };
                if resolved_ids.insert(tag.id) {
                    resolved.push(tag.clone());
                }
            }
        }

        if cleaned_legacy_name.is_none()
            && let Some(id) = legacy_tag_id
            && !resolved_ids.contains(&id)
        {
            let Some(tag) = Tag::first_where(Tag::id.eq(id) & Tag::user_id.eq(user_id)).await? else {
                invalid!(tag_id => "Selected tag was not found.");
            };
            resolved_ids.insert(tag.id);
            resolved.push(tag);
        }

        for name in cleaned_names {
            let (tag, _) = Self::find_or_create_for_user(user_id, &name).await?;
            if resolved_ids.insert(tag.id) {
                resolved.push(tag);
            }
        }

        if let Some(name) = cleaned_legacy_name {
            let (tag, _) = Self::find_or_create_for_user(user_id, &name).await?;
            if resolved_ids.insert(tag.id) {
                resolved.push(tag);
            }
        }

        if resolved.len() > MAX_TAGS_PER_DECK {
            invalid!(tag_ids => "A deck may have at most 10 tags.");
        }

        Ok(resolved)
    }

    pub async fn sync_for_deck(deck: &mut Deck, tags: &[Tag]) -> laravel::Result<()> {
        let ids: Vec<u64> = tags.iter().map(|tag| tag.id).collect();
        deck.tags().sync(&ids).await?;
        let primary_tag_id = ids.first().copied();
        if deck.tag_id != primary_tag_id {
            update!(deck { tag_id: primary_tag_id }).await?;
        }
        Ok(())
    }
}

pub struct TagPolicy;

#[policy]
impl TagPolicy {
    pub fn view(user: &User, tag: &Tag) -> Access {
        if user.id == tag.user_id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn update(user: &User, tag: &Tag) -> Access {
        Self::view(user, tag)
    }

    pub fn delete(user: &User, tag: &Tag) -> Access {
        Self::view(user, tag)
    }
}

#[factory(Tag)]
pub struct TagFactory;

impl TagFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Tag> {
        let name = clean_tag_name(&fake.unique().word());
        let normalized_name = name.to_lowercase();
        create!(Tag {
            user: User::factory(),
            name,
            normalized_name,
        })
    }
}
