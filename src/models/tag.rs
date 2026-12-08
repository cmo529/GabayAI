use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, Faker, FoundOrCreated, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::{Deck, User};

pub const MAX_TAG_NAME_CHARS: usize = 60;

pub fn clean_tag_name(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn normalize_tag_name(raw: &str) -> String {
    clean_tag_name(raw).to_lowercase()
}

#[derive(Clone, Debug, Serialize)]
pub struct TagSummary {
    pub id: u64,
    pub name: String,
    pub decks_count: u64,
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
}

impl Tag {
    pub async fn list_for_user(user_id: u64) -> laravel::Result<Vec<TagSummary>> {
        let tags = Tag::query()
            .filter(Tag::user_id.eq(user_id))
            .with_count(Tag::decks)
            .order_by(Tag::name.asc())
            .order_by(Tag::id.asc())
            .get()
            .await?;

        Ok(tags
            .into_iter()
            .map(|tag| {
                let decks_count = tag.decks.count();
                TagSummary {
                    id: tag.id,
                    name: tag.name,
                    decks_count,
                }
            })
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
