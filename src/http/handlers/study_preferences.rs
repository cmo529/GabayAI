use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{SchedulerAlgorithm, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateStudyPreferencesInput {
    pub scheduler: SchedulerAlgorithm,
    pub daily_new_limit: Option<i32>,
    pub daily_review_limit: Option<i32>,
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<UpdateStudyPreferencesInput>,
) -> laravel::Result<Redirect> {
    if let Some(limit) = input.daily_new_limit
        && !(1..=500).contains(&limit)
    {
        invalid!(daily_new_limit => "Daily new cards limit must be between 1 and 500.");
    }

    if let Some(limit) = input.daily_review_limit
        && !(1..=2_000).contains(&limit)
    {
        invalid!(daily_review_limit => "Daily review limit must be between 1 and 2000.");
    }

    update!(user {
        scheduler: input.scheduler,
        daily_new_limit: input.daily_new_limit,
        daily_review_limit: input.daily_review_limit,
    })
    .await?;

    inertia::flash("toast", "Study preferences updated.")?;

    Ok(Redirect::back())
}
