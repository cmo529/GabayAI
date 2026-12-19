use laravel::model::create;
use laravel::prelude::*;

use crate::models::{AuditCategory, AuditLog, AuditSeverity, User};

pub struct AuditEntry {
    actor_id: Option<u64>,
    actor_name: Option<String>,
    actor_email: Option<String>,
    action: &'static str,
    category: AuditCategory,
    severity: AuditSeverity,
    target_type: Option<&'static str>,
    target_id: Option<String>,
    target_label: Option<String>,
    summary: String,
    metadata: Option<serde_json::Value>,
    ip_address: Option<String>,
    user_agent: Option<String>,
}

impl AuditEntry {
    pub fn new(action: &'static str, category: AuditCategory, summary: impl Into<String>) -> Self {
        Self {
            actor_id: None,
            actor_name: None,
            actor_email: None,
            action,
            category,
            severity: AuditSeverity::Info,
            target_type: None,
            target_id: None,
            target_label: None,
            summary: summary.into(),
            metadata: None,
            ip_address: None,
            user_agent: None,
        }
    }

    pub fn severity(mut self, severity: AuditSeverity) -> Self {
        self.severity = severity;
        self
    }

    pub fn actor(mut self, user: &User) -> Self {
        self.actor_id = Some(user.id);
        self.actor_name = Some(truncate_chars(&user.name, 120));
        self.actor_email = Some(truncate_chars(&user.email, 255));
        self
    }

    pub fn actor_email(mut self, email: impl Into<String>) -> Self {
        self.actor_email = Some(truncate_chars(&email.into(), 255));
        self
    }

    pub fn target(
        mut self,
        target_type: &'static str,
        target_id: impl ToString,
        target_label: impl Into<String>,
    ) -> Self {
        self.target_type = Some(target_type);
        self.target_id = Some(truncate_chars(&target_id.to_string(), 64));
        self.target_label = Some(truncate_chars(&target_label.into(), 255));
        self
    }

    pub fn metadata(mut self, metadata: serde_json::Value) -> Self {
        self.metadata = Some(metadata);
        self
    }

    pub fn request(mut self, request: &Request) -> Self {
        self.ip_address = Some(request.ip().to_string());
        self.user_agent = request.header("user-agent").map(|ua| truncate_chars(ua, 512));
        self
    }

    pub async fn record(self) -> laravel::Result<AuditLog> {
        let summary = truncate_chars(&self.summary, 500);

        create!(AuditLog {
            actor_id: self.actor_id,
            actor_name: self.actor_name,
            actor_email: self.actor_email,
            action: self.action,
            category: self.category,
            severity: self.severity,
            target_type: self.target_type.map(str::to_owned),
            target_id: self.target_id,
            target_label: self.target_label,
            summary,
            metadata: self.metadata,
            ip_address: self.ip_address,
            user_agent: self.user_agent,
        })
        .await
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}
