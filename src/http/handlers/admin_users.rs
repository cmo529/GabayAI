use std::collections::HashMap;

use laravel::db::{self, col};
use laravel::hash::{self, Password};
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::pagination::{self, Paginator};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::{ValidRequest, invalid};
use serde::Serialize;
use serde_json::json;

use crate::actions::audit::AuditEntry;
use crate::models::{AuditCategory, AuditLog, AuditSeverity, Deck, User, UserPolicy, UserRole};

const USERS_PER_PAGE: u64 = 20;

#[laravel::input]
#[validate(authenticated)]
pub struct CreateAdminUserInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    pub email: String,
    #[validate(required, password, confirmed)]
    pub password: Password,
    #[serde(default)]
    pub role: UserRole,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateUserRoleInput {
    pub role: UserRole,
}

#[laravel::query]
pub struct AdminUserFilters {
    pub q: Option<String>,
    pub role: Option<String>,
    pub status: Option<String>,
    pub sort: Option<String>,
}

#[derive(Serialize)]
pub struct NormalizedAdminUserFilters {
    pub q: String,
    pub role: String,
    pub status: String,
    pub sort: String,
}

#[derive(Serialize)]
pub struct AdminUserRow {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub role: UserRole,
    pub is_suspended: bool,
    pub suspended_at: Option<Timestamp>,
    pub suspended_reason: Option<String>,
    pub email_verified: bool,
    pub is_logged_in: bool,
    pub is_online: bool,
    pub active_sessions_count: u64,
    pub last_login_at: Option<Timestamp>,
    pub last_active_at: Option<Timestamp>,
    pub last_login_ip: Option<String>,
    pub last_user_agent: Option<String>,
    pub login_count: i64,
    pub decks_count: u64,
    pub public_decks_count: u64,
    pub reviews_count: u64,
    pub quizzes_count: u64,
    pub created_at: Timestamp,
}

#[derive(Serialize)]
pub struct AdminOverviewStats {
    pub total_users: u64,
    pub admin_count: u64,
    pub suspended_users: u64,
    pub logged_in_users: u64,
    pub active_sessions_count: u64,
    pub online_users: u64,
    pub active_last_24h: u64,
    pub total_decks: u64,
    pub public_decks_count: u64,
    pub audit_events_24h: u64,
}

#[derive(Serialize)]
pub struct AdminUserSessionItem {
    pub session_hint: String,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub last_activity: Timestamp,
}

#[derive(Serialize)]
pub struct AdminUserDetail {
    pub user: AdminUserRow,
    pub active_sessions: Vec<AdminUserSessionItem>,
    pub recent_audit_logs: Vec<AuditLog>,
}

#[derive(db::FromRow)]
struct UserCountRow {
    user_id: i64,
    total_count: i64,
}

#[derive(db::FromRow)]
struct SessionRow {
    id: String,
    user_id: Option<i64>,
    ip_address: Option<String>,
    user_agent: Option<String>,
    last_activity: Timestamp,
}

#[derive(Default)]
struct UserSessionSummary {
    active_sessions_count: u64,
    latest_activity: Option<Timestamp>,
    latest_ip: Option<String>,
    latest_user_agent: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(filters): Query<AdminUserFilters>,
) -> laravel::Result<Page> {
    user.authorize(UserPolicy::manage, ()).await?;

    let now = laravel::now().timestamp();
    let session_cutoff = session_cutoff(now);
    let online_cutoff = now.minus(5.minutes());
    let day_cutoff = now.minus(24.hours());
    let session_table = laravel::config().session.table.clone();
    let is_public = true;

    let (users, public_rows, review_rows, quiz_rows, session_rows, total_decks, public_decks_count, audit_events_24h) =
        tokio::try_join!(
            User::query().with_count(User::decks).get(),
            db::query!(
                "SELECT user_id, COUNT(*) AS total_count \
             FROM decks \
             WHERE is_public = {is_public} \
             GROUP BY user_id"
            )
            .select_as::<UserCountRow>(),
            db::query!(
                "SELECT user_id, COUNT(*) AS total_count \
             FROM review_logs \
             GROUP BY user_id"
            )
            .select_as::<UserCountRow>(),
            db::query!(
                "SELECT user_id, COUNT(*) AS total_count \
             FROM quiz_session_logs \
             GROUP BY user_id"
            )
            .select_as::<UserCountRow>(),
            db::table(session_table.as_str())
                .select(["id", "user_id", "ip_address", "user_agent", "last_activity"])
                .filter(col("user_id").is_not_null() & col("last_activity").ge(session_cutoff))
                .order_by(col("last_activity").desc())
                .get::<SessionRow>(),
            Deck::query().count(),
            Deck::query().filter(Deck::is_public.eq(true)).count(),
            AuditLog::query().filter(AuditLog::created_at.ge(day_cutoff)).count(),
        )?;

    let public_by_user = map_counts(public_rows);
    let reviews_by_user = map_counts(review_rows);
    let quizzes_by_user = map_counts(quiz_rows);

    let mut sessions_by_user: HashMap<u64, UserSessionSummary> = HashMap::new();
    let mut active_sessions_count: u64 = 0;

    for row in session_rows {
        let Some(raw_user_id) = row.user_id else {
            continue;
        };
        let Ok(user_id) = u64::try_from(raw_user_id) else {
            continue;
        };

        active_sessions_count = active_sessions_count.saturating_add(1);
        let summary = sessions_by_user.entry(user_id).or_default();
        summary.active_sessions_count = summary.active_sessions_count.saturating_add(1);

        if summary.latest_activity.is_none_or(|prev| row.last_activity > prev) {
            summary.latest_activity = Some(row.last_activity);
            summary.latest_ip = row.ip_address;
            summary.latest_user_agent = row.user_agent;
        }
    }

    let total_users = users.len() as u64;
    let admin_count = users.iter().filter(|u| u.is_admin()).count() as u64;
    let suspended_users = users.iter().filter(|u| u.is_suspended()).count() as u64;

    let mut all_rows: Vec<AdminUserRow> = users
        .into_iter()
        .map(|u| {
            let decks_count = u.decks.count();
            let public_decks_count = public_by_user.get(&u.id).copied().unwrap_or(0);
            let reviews_count = reviews_by_user.get(&u.id).copied().unwrap_or(0);
            let quizzes_count = quizzes_by_user.get(&u.id).copied().unwrap_or(0);
            let session_summary = sessions_by_user.remove(&u.id);
            build_user_row(
                u,
                decks_count,
                public_decks_count,
                reviews_count,
                quizzes_count,
                session_summary,
                online_cutoff,
            )
        })
        .collect();

    let logged_in_users = all_rows.iter().filter(|r| r.is_logged_in).count() as u64;
    let online_users = all_rows.iter().filter(|r| r.is_online).count() as u64;
    let active_last_24h = all_rows
        .iter()
        .filter(|r| r.last_active_at.is_some_and(|ts| ts >= day_cutoff))
        .count() as u64;

    let stats = AdminOverviewStats {
        total_users,
        admin_count,
        suspended_users,
        logged_in_users,
        active_sessions_count,
        online_users,
        active_last_24h,
        total_decks,
        public_decks_count,
        audit_events_24h,
    };

    let search = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(str::to_owned);

    let role_filter = match filters.role.as_deref().map(str::trim) {
        Some("admin") => "admin",
        Some("user") => "user",
        _ => "",
    };

    let status_filter = match filters.status.as_deref().map(str::trim) {
        Some("logged_in") => "logged_in",
        Some("online") => "online",
        Some("offline") => "offline",
        Some("never_logged_in") => "never_logged_in",
        Some("suspended") => "suspended",
        _ => "",
    };

    let sort = match filters.sort.as_deref().map(str::trim) {
        Some("last_login") => "last_login",
        Some("newest") => "newest",
        Some("oldest") => "oldest",
        Some("name") => "name",
        Some("decks") => "decks",
        _ => "last_active",
    };

    all_rows.retain(|row| {
        if let Some(ref term) = search {
            let needle = term.to_lowercase();
            let matches_name = row.name.to_lowercase().contains(&needle);
            let matches_email = row.email.to_lowercase().contains(&needle);
            if !matches_name && !matches_email {
                return false;
            }
        }

        match role_filter {
            "admin" if row.role != UserRole::Admin => return false,
            "user" if row.role != UserRole::User => return false,
            _ => {}
        }

        match status_filter {
            "logged_in" if !row.is_logged_in => return false,
            "online" if !row.is_online => return false,
            "offline" if row.is_online => return false,
            "never_logged_in" if row.last_login_at.is_some() => return false,
            "suspended" if !row.is_suspended => return false,
            _ => {}
        }

        true
    });

    sort_user_rows(&mut all_rows, sort);

    let page = pagination::current_page().max(1);
    let filtered_total = all_rows.len() as u64;
    let offset = ((page - 1) * USERS_PER_PAGE) as usize;
    let page_items: Vec<AdminUserRow> = all_rows
        .into_iter()
        .skip(offset)
        .take(USERS_PER_PAGE as usize)
        .collect();

    let paginated_users = Paginator::new(page_items, filtered_total, USERS_PER_PAGE, page)
        .on_each_side(1)
        .with_query_string();

    let normalized_filters = NormalizedAdminUserFilters {
        q: search.unwrap_or_default(),
        role: role_filter.to_owned(),
        status: status_filter.to_owned(),
        sort: sort.to_owned(),
    };

    Ok(inertia::render(
        "Admin/Users",
        props! {
            users => paginated_users,
            stats,
            filters => normalized_filters,
        },
    ))
}

pub async fn show(Authenticated(actor): Authenticated<User>, target: User) -> laravel::Result<Json<AdminUserDetail>> {
    actor.authorize(UserPolicy::manage, ()).await?;

    let now = laravel::now().timestamp();
    let session_cutoff = session_cutoff(now);
    let online_cutoff = now.minus(5.minutes());
    let session_table = laravel::config().session.table.clone();
    let target_id_i64 = i64::try_from(target.id).unwrap_or(i64::MAX);
    let target_id_str = target.id.to_string();

    let (decks_count, public_decks_count, reviews_count, quizzes_count, session_rows, recent_audit_logs) = tokio::try_join!(
        Deck::query().filter(Deck::user_id.eq(target.id)).count(),
        Deck::query()
            .filter(Deck::user_id.eq(target.id) & Deck::is_public.eq(true))
            .count(),
        db::table("review_logs")
            .filter(col("user_id").eq(target_id_i64))
            .count(),
        db::table("quiz_session_logs")
            .filter(col("user_id").eq(target_id_i64))
            .count(),
        db::table(session_table.as_str())
            .select(["id", "user_id", "ip_address", "user_agent", "last_activity"])
            .filter(col("user_id").eq(target_id_i64) & col("last_activity").ge(session_cutoff))
            .order_by(col("last_activity").desc())
            .get::<SessionRow>(),
        AuditLog::query()
            .filter(
                AuditLog::actor_id.eq(target.id)
                    | (AuditLog::target_type.eq("user") & AuditLog::target_id.eq(&target_id_str)),
            )
            .order_by(AuditLog::created_at.desc())
            .order_by(AuditLog::id.desc())
            .limit(15)
            .get(),
    )?;

    let mut summary = UserSessionSummary::default();
    let mut active_sessions = Vec::with_capacity(session_rows.len());

    for row in session_rows {
        summary.active_sessions_count = summary.active_sessions_count.saturating_add(1);
        if summary.latest_activity.is_none_or(|prev| row.last_activity > prev) {
            summary.latest_activity = Some(row.last_activity);
            summary.latest_ip = row.ip_address.clone();
            summary.latest_user_agent = row.user_agent.clone();
        }

        let session_hint: String = row.id.chars().take(8).collect();
        active_sessions.push(AdminUserSessionItem {
            session_hint,
            ip_address: row.ip_address,
            user_agent: row.user_agent,
            last_activity: row.last_activity,
        });
    }

    let summary_opt = (summary.active_sessions_count > 0).then_some(summary);
    let user_row = build_user_row(
        target,
        decks_count,
        public_decks_count,
        reviews_count,
        quizzes_count,
        summary_opt,
        online_cutoff,
    );

    Ok(Json(AdminUserDetail {
        user: user_row,
        active_sessions,
        recent_audit_logs,
    }))
}

pub async fn store(
    Authenticated(actor): Authenticated<User>,
    input: ValidRequest<CreateAdminUserInput>,
) -> laravel::Result<Redirect> {
    actor.authorize(UserPolicy::manage, ()).await?;

    let password_hash = hash::make(&input.password).await?;
    let now = laravel::now().timestamp();
    let created = create!(User {
        name: input.name.trim(),
        email: &input.email,
        role: input.role,
        email_verified_at: Some(now),
        password: &password_hash,
    })
    .await?;

    let severity = if created.is_admin() {
        AuditSeverity::Warning
    } else {
        AuditSeverity::Info
    };

    AuditEntry::new(
        "admin.user_created",
        AuditCategory::Admin,
        format!(
            "{} created {} account for {}",
            actor.email,
            created.role.label().to_lowercase(),
            created.email
        ),
    )
    .severity(severity)
    .actor(&actor)
    .target("user", created.id, format!("{} ({})", created.name, created.email))
    .request(input.request())
    .metadata(json!({ "role": created.role }))
    .record()
    .await?;

    inertia::flash(
        "toast",
        format!(
            "Created {} account for {}.",
            created.role.label().to_lowercase(),
            created.name
        ),
    )?;

    Ok(Redirect::back())
}

pub async fn update(
    Authenticated(actor): Authenticated<User>,
    mut target: User,
    input: ValidRequest<UpdateUserRoleInput>,
) -> laravel::Result<Redirect> {
    actor.authorize(UserPolicy::update_role, &target).await?;

    if target.role == UserRole::Admin
        && input.role == UserRole::User
        && !User::query()
            .filter(User::role.eq(UserRole::Admin) & User::id.ne(target.id) & User::suspended_at.is_null())
            .exists()
            .await?
    {
        invalid!(role => "At least one active administrator account must remain.");
    }

    let previous_role = target.role;
    if previous_role != input.role {
        update!(target { role: input.role }).await?;

        let severity = if target.role == UserRole::Admin {
            AuditSeverity::Critical
        } else {
            AuditSeverity::Warning
        };

        AuditEntry::new(
            "admin.user_role_updated",
            AuditCategory::Admin,
            format!(
                "{} changed {}'s role from {} to {}",
                actor.email,
                target.email,
                previous_role.label(),
                target.role.label()
            ),
        )
        .severity(severity)
        .actor(&actor)
        .target("user", target.id, format!("{} ({})", target.name, target.email))
        .request(input.request())
        .metadata(json!({
            "from_role": previous_role,
            "to_role": target.role,
        }))
        .record()
        .await?;
    }

    inertia::flash(
        "toast",
        format!("Updated {}'s role to {}.", target.name, target.role.label()),
    )?;

    Ok(Redirect::back())
}

fn session_cutoff(now: Timestamp) -> Timestamp {
    let lifetime = *laravel::config().session.lifetime;
    now.checked_sub(lifetime).unwrap_or(Timestamp::MIN)
}

fn map_counts(rows: Vec<UserCountRow>) -> HashMap<u64, u64> {
    let mut map = HashMap::with_capacity(rows.len());
    for row in rows {
        if let (Ok(user_id), Ok(count)) = (u64::try_from(row.user_id), u64::try_from(row.total_count)) {
            map.insert(user_id, count);
        }
    }
    map
}

fn build_user_row(
    u: User,
    decks_count: u64,
    public_decks_count: u64,
    reviews_count: u64,
    quizzes_count: u64,
    session_summary: Option<UserSessionSummary>,
    online_cutoff: Timestamp,
) -> AdminUserRow {
    let active_sessions_count = session_summary.as_ref().map_or(0, |s| s.active_sessions_count);
    let session_activity = session_summary.as_ref().and_then(|s| s.latest_activity);
    let session_ip = session_summary.as_ref().and_then(|s| s.latest_ip.clone());
    let last_user_agent = session_summary.and_then(|s| s.latest_user_agent);

    let effective_last_active = match (u.last_active_at, session_activity) {
        (Some(a), Some(b)) => Some(if a >= b { a } else { b }),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };

    let is_logged_in = active_sessions_count > 0;
    let is_online = effective_last_active.is_some_and(|ts| ts >= online_cutoff);
    let last_login_ip = session_ip.or(u.last_login_ip);

    AdminUserRow {
        id: u.id,
        name: u.name,
        email: u.email,
        role: u.role,
        is_suspended: u.suspended_at.is_some(),
        suspended_at: u.suspended_at,
        suspended_reason: u.suspended_reason,
        email_verified: u.email_verified_at.is_some(),
        is_logged_in,
        is_online,
        active_sessions_count,
        last_login_at: u.last_login_at,
        last_active_at: effective_last_active,
        last_login_ip,
        last_user_agent,
        login_count: u.login_count,
        decks_count,
        public_decks_count,
        reviews_count,
        quizzes_count,
        created_at: u.created_at,
    }
}

fn sort_user_rows(rows: &mut [AdminUserRow], sort: &str) {
    rows.sort_by(|a, b| match sort {
        "last_login" => b
            .last_login_at
            .is_some()
            .cmp(&a.last_login_at.is_some())
            .then_with(|| b.last_login_at.cmp(&a.last_login_at))
            .then_with(|| a.id.cmp(&b.id)),
        "newest" => b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)),
        "oldest" => a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)),
        "name" => a
            .name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id)),
        "decks" => b
            .decks_count
            .cmp(&a.decks_count)
            .then_with(|| b.public_decks_count.cmp(&a.public_decks_count))
            .then_with(|| a.id.cmp(&b.id)),
        _ => b
            .last_active_at
            .is_some()
            .cmp(&a.last_active_at.is_some())
            .then_with(|| b.last_active_at.cmp(&a.last_active_at))
            .then_with(|| b.last_login_at.is_some().cmp(&a.last_login_at.is_some()))
            .then_with(|| b.last_login_at.cmp(&a.last_login_at))
            .then_with(|| a.id.cmp(&b.id)),
    });
}
