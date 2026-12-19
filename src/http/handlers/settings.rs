use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::User;

pub async fn edit(Authenticated(_user): Authenticated<User>) -> Page {
    inertia::render("Settings/Edit", props! {})
}
