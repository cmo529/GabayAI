use laravel::auth::{Access, Authenticatable, RememberToken, policy};
use laravel::hash::PasswordHash;
use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{Deck, Tag};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
    #[default]
    User,
    Admin,
}

impl UserRole {
    pub fn is_admin(self) -> bool {
        matches!(self, Self::Admin)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::User => "User",
            Self::Admin => "Admin",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SchedulerAlgorithm {
    #[default]
    Sm2,
    Fsrs,
}

impl SchedulerAlgorithm {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sm2 => "sm2",
            Self::Fsrs => "fsrs",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sm2 => "SM-2 (Classic)",
            Self::Fsrs => "FSRS (Modern Adaptive)",
        }
    }
}

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub name: String,
    pub email: String,
    #[default]
    pub role: UserRole,
    #[default]
    pub scheduler: SchedulerAlgorithm,
    pub daily_new_limit: Option<i32>,
    pub daily_review_limit: Option<i32>,
    pub email_verified_at: Option<Timestamp>,
    pub last_login_at: Option<Timestamp>,
    pub last_login_ip: Option<String>,
    pub last_active_at: Option<Timestamp>,
    pub suspended_at: Option<Timestamp>,
    pub suspended_reason: Option<String>,
    #[default]
    pub login_count: i64,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many]
    pub decks: HasMany<Deck>,
    #[has_many]
    pub tags: HasMany<Tag>,
}

impl User {
    pub fn is_admin(&self) -> bool {
        self.role.is_admin()
    }

    pub fn is_suspended(&self) -> bool {
        self.suspended_at.is_some()
    }
}

pub struct UserPolicy;

#[policy]
impl UserPolicy {
    pub fn manage(actor: &User) -> bool {
        actor.is_admin()
    }

    pub fn update_role(actor: &User, target: &User) -> Access {
        if !actor.is_admin() {
            return Access::deny("Admin access required.");
        }

        if actor.id == target.id {
            return Access::deny("You cannot change your own role.");
        }

        Access::allow()
    }

    pub fn revoke_sessions(actor: &User, target: &User) -> Access {
        if !actor.is_admin() {
            return Access::deny("Admin access required.");
        }

        if actor.id == target.id {
            return Access::deny("Use Sign out to end your own session.");
        }

        Access::allow()
    }

    pub fn suspend(actor: &User, target: &User) -> Access {
        if !actor.is_admin() {
            return Access::deny("Admin access required.");
        }

        if actor.id == target.id {
            return Access::deny("You cannot suspend your own account.");
        }

        Access::allow()
    }

    pub fn create_reset_link(actor: &User, _target: &User) -> Access {
        if !actor.is_admin() {
            return Access::deny("Admin access required.");
        }

        Access::allow()
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            role: UserRole::User,
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn admin(self) -> Self {
        self.state(|user, _| user.role(UserRole::Admin))
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }

    pub fn suspended(self) -> Self {
        self.state(|user, _| {
            user.suspended_at(Some(laravel::now().timestamp()))
                .suspended_reason(Some("Suspended by administrator".to_owned()))
        })
    }
}
