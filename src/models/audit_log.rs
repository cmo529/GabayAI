use laravel::auth::policy;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AuditCategory {
    #[default]
    Auth,
    Account,
    Admin,
    Moderation,
    System,
}

impl AuditCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auth => "Auth",
            Self::Account => "Account",
            Self::Admin => "Admin",
            Self::Moderation => "Moderation",
            Self::System => "System",
        }
    }

    pub fn from_filter(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auth" => Some(Self::Auth),
            "account" => Some(Self::Account),
            "admin" => Some(Self::Admin),
            "moderation" => Some(Self::Moderation),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AuditSeverity {
    #[default]
    Info,
    Warning,
    Critical,
}

impl AuditSeverity {
    pub fn from_filter(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "info" => Some(Self::Info),
            "warning" => Some(Self::Warning),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }
}

#[model]
pub struct AuditLog {
    pub id: u64,
    pub actor_id: Option<u64>,
    pub actor_name: Option<String>,
    pub actor_email: Option<String>,
    pub action: String,
    pub category: AuditCategory,
    #[default]
    pub severity: AuditSeverity,
    pub target_type: Option<String>,
    pub target_id: Option<String>,
    pub target_label: Option<String>,
    pub summary: String,
    pub metadata: Option<serde_json::Value>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub actor: BelongsTo<Option<User>>,
}

pub struct AuditLogPolicy;

#[policy]
impl AuditLogPolicy {
    pub fn view_any(actor: &User) -> bool {
        actor.is_admin()
    }
}
