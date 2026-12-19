use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::ToSpan;
use serde::Serialize;

use crate::models::{AuditCategory, AuditLog, AuditLogPolicy, AuditSeverity, User};

const AUDIT_LOGS_PER_PAGE: u64 = 25;

#[laravel::query]
pub struct AuditLogFilters {
    pub q: Option<String>,
    pub category: Option<String>,
    pub severity: Option<String>,
    pub action: Option<String>,
    pub actor_id: Option<u64>,
    pub range: Option<String>,
}

#[derive(Serialize)]
pub struct NormalizedAuditLogFilters {
    pub q: String,
    pub category: String,
    pub severity: String,
    pub action: String,
    pub actor_id: Option<u64>,
    pub range: String,
}

#[derive(Serialize)]
pub struct AuditLogStats {
    pub total_events: u64,
    pub events_24h: u64,
    pub failed_logins_24h: u64,
    pub warning_and_critical_24h: u64,
    pub admin_actions_7d: u64,
}

#[derive(Serialize)]
pub struct AuditActorSummary {
    pub id: u64,
    pub name: String,
    pub email: String,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<AuditLogFilters>,
) -> laravel::Result<Page> {
    user.authorize(AuditLogPolicy::view_any, ()).await?;

    let search = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(str::to_owned);

    let category = filters.category.as_deref().and_then(AuditCategory::from_filter);
    let severity = filters.severity.as_deref().and_then(AuditSeverity::from_filter);
    let action_filter = filters
        .action
        .as_deref()
        .map(str::trim)
        .filter(|action| !action.is_empty())
        .map(str::to_owned);

    let now = laravel::now().timestamp();
    let day_cutoff = now.minus(24.hours());
    let week_cutoff = now.minus(7.days());
    let month_cutoff = now.minus(30.days());

    let (range_key, range_cutoff) = match filters.range.as_deref().map(str::trim) {
        Some("24h") => ("24h", Some(day_cutoff)),
        Some("7d") => ("7d", Some(week_cutoff)),
        Some("30d") => ("30d", Some(month_cutoff)),
        _ => ("all", None),
    };

    let mut query = AuditLog::query();

    if let Some(cat) = category {
        query = query.filter(AuditLog::category.eq(cat));
    }
    if let Some(sev) = severity {
        query = query.filter(AuditLog::severity.eq(sev));
    }
    if let Some(ref action) = action_filter {
        query = query.filter(AuditLog::action.eq(action));
    }
    if let Some(actor_id) = filters.actor_id {
        let actor_id_str = actor_id.to_string();
        query = query.filter(
            AuditLog::actor_id.eq(actor_id) | (AuditLog::target_type.eq("user") & AuditLog::target_id.eq(actor_id_str)),
        );
    }
    if let Some(cutoff) = range_cutoff {
        query = query.filter(AuditLog::created_at.ge(cutoff));
    }
    if let Some(ref term) = search {
        query = query.filter(
            AuditLog::summary.contains(term)
                | AuditLog::actor_name.contains(term)
                | AuditLog::actor_email.contains(term)
                | AuditLog::action.contains(term)
                | AuditLog::target_label.contains(term)
                | AuditLog::ip_address.contains(term),
        );
    }

    let actor_lookup = async {
        match filters.actor_id {
            Some(id) => User::find(id).await,
            None => Ok(None),
        }
    };

    let (
        logs,
        total_events,
        events_24h,
        failed_logins_24h,
        warning_and_critical_24h,
        admin_actions_7d,
        raw_actions,
        actor_model,
    ) = tokio::try_join!(
        query
            .order_by(AuditLog::created_at.desc())
            .order_by(AuditLog::id.desc())
            .paginate(AUDIT_LOGS_PER_PAGE),
        AuditLog::query().count(),
        AuditLog::query().filter(AuditLog::created_at.ge(day_cutoff)).count(),
        AuditLog::query()
            .filter(AuditLog::action.eq("auth.login_failed") & AuditLog::created_at.ge(day_cutoff))
            .count(),
        AuditLog::query()
            .filter(
                (AuditLog::severity.eq(AuditSeverity::Warning) | AuditLog::severity.eq(AuditSeverity::Critical))
                    & AuditLog::created_at.ge(day_cutoff),
            )
            .count(),
        AuditLog::query()
            .filter(
                (AuditLog::category.eq(AuditCategory::Admin) | AuditLog::category.eq(AuditCategory::Moderation))
                    & AuditLog::created_at.ge(week_cutoff),
            )
            .count(),
        AuditLog::query().distinct().pluck(AuditLog::action),
        actor_lookup,
    )?;

    let logs = logs.on_each_side(1).with_query_string();

    let mut available_actions = raw_actions;
    available_actions.sort();
    available_actions.dedup();

    let stats = AuditLogStats {
        total_events,
        events_24h,
        failed_logins_24h,
        warning_and_critical_24h,
        admin_actions_7d,
    };

    let filtered_actor = actor_model.map(|u| AuditActorSummary {
        id: u.id,
        name: u.name,
        email: u.email,
    });

    let normalized_filters = NormalizedAuditLogFilters {
        q: search.unwrap_or_default(),
        category: filters
            .category
            .as_deref()
            .filter(|_| category.is_some())
            .map(|v| v.trim().to_ascii_lowercase())
            .unwrap_or_default(),
        severity: filters
            .severity
            .as_deref()
            .filter(|_| severity.is_some())
            .map(|v| v.trim().to_ascii_lowercase())
            .unwrap_or_default(),
        action: action_filter.unwrap_or_default(),
        actor_id: filters.actor_id,
        range: range_key.to_owned(),
    };

    Ok(inertia::render(
        "Admin/AuditLogs",
        props! {
            logs,
            stats,
            available_actions,
            filtered_actor,
            filters => normalized_filters,
        },
    ))
}
