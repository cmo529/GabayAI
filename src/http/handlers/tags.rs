use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::User;
use crate::models::{MAX_TAG_NAME_CHARS, Tag, TagPolicy, TagSummary, clean_tag_name};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreTagInput {
    #[validate(required, max_length(60))]
    pub name: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateTagInput {
    #[validate(required, max_length(60))]
    pub name: String,
}

#[derive(Serialize)]
pub struct TagResponse {
    pub tag: TagSummary,
    pub created: bool,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StoreTagInput>,
) -> laravel::Result<Json<TagResponse>> {
    let cleaned = clean_tag_name(&input.name);
    if cleaned.is_empty() {
        invalid!(name => "Please enter a tag name.");
    }
    if cleaned.chars().count() > MAX_TAG_NAME_CHARS {
        invalid!(name => "Tag name may not exceed 60 characters.");
    }

    let (tag, created) = Tag::find_or_create_for_user(user.id, &cleaned).await?;
    let decks_count = if created { 0 } else { tag.decks().count().await? };

    Ok(Json(TagResponse {
        tag: TagSummary {
            id: tag.id,
            name: tag.name,
            decks_count,
        },
        created,
    }))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut tag: Tag,
    Valid(input): Valid<UpdateTagInput>,
) -> laravel::Result<Redirect> {
    user.authorize(TagPolicy::update, &tag).await?;

    let cleaned = clean_tag_name(&input.name);
    if cleaned.is_empty() {
        invalid!(name => "Please enter a tag name.");
    }
    if cleaned.chars().count() > MAX_TAG_NAME_CHARS {
        invalid!(name => "Tag name may not exceed 60 characters.");
    }

    let normalized = cleaned.to_lowercase();
    let duplicate = Tag::query()
        .filter(Tag::user_id.eq(user.id) & Tag::normalized_name.eq(&normalized) & Tag::id.ne(tag.id))
        .exists()
        .await?;

    if duplicate {
        invalid!(name => "You already have a tag with that name.");
    }

    update!(tag {
        name: cleaned,
        normalized_name: normalized,
    })
    .await?;

    inertia::flash("toast", "Tag renamed.")?;

    Ok(Redirect::back())
}

pub async fn destroy(Authenticated(user): Authenticated<User>, tag: Tag) -> laravel::Result<Redirect> {
    user.authorize(TagPolicy::delete, &tag).await?;

    tag.delete().await?;

    inertia::flash("toast", "Tag deleted. Any decks using it are now Untagged.")?;

    Ok(Redirect::back())
}
