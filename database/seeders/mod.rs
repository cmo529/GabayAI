use laravel::db::seeder;
use laravel::model::create;

use crate::models::{User, UserRole};

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    User::first_or_create(
        User::email.eq("admin@gabayai.local"),
        create!(User {
            name: "Admin User",
            role: UserRole::Admin,
            email_verified_at: Some(laravel::now()),
            password: "password",
            ..
        }),
    )
    .await?;

    User::first_or_create(
        User::email.eq("user@gabayai.local"),
        create!(User {
            name: "Study User",
            role: UserRole::User,
            email_verified_at: Some(laravel::now()),
            password: "password",
            ..
        }),
    )
    .await?;

    Ok(())
}
