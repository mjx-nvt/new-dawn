//! The owner's calendars (D-104): each connected account's private calendar link is read when the
//! app loads, when the Mac wakes and on Refresh — never on a timer — and its upcoming meetings with a
//! link are kept in memory for the Meetings page. The links live in `calendar-links.json` beside the
//! databases (owner-only, out of backups and logs); the accounts in the library's `calendar_account`.

pub mod fetch;
pub mod ics;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use anyhow::{Result, bail};
use chrono::Utc;
use serde::Serialize;
use specta::Type;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::error::AppError;
use crate::events::CalendarChanged;
use crate::kernel::hub::Hub;

/// How far ahead a repeating meeting's occurrences are listed; one-offs are listed however far.
pub const DAYS: i64 = 7;
const LINKS_FILE: &str = "calendar-links.json";

/// What the last reads found, by account; and one refresh at a time.
#[derive(Default)]
pub struct Calendars {
    found: RwLock<HashMap<String, Vec<ics::Occurrence>>>,
    refreshing: tokio::sync::Mutex<()>,
}

impl Calendars {
    fn set(&self, account: &str, occurrences: Vec<ics::Occurrence>) {
        self.found.write().unwrap_or_else(std::sync::PoisonError::into_inner).insert(account.to_owned(), occurrences);
    }
    fn forget(&self, account: &str) {
        self.found.write().unwrap_or_else(std::sync::PoisonError::into_inner).remove(account);
    }
    fn count(&self, account: &str) -> u32 {
        let now = Utc::now();
        self.found
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(account)
            .map_or(0, |o| o.iter().filter(|o| o.end > now).count() as u32)
    }
}

/// A connected account, as Settings → Accounts → Calendars shows it.
#[derive(Debug, Clone, Serialize, Type)]
pub struct CalendarAccount {
    pub id: String,
    /// "google" or "outlook".
    pub provider: String,
    pub email: String,
    /// The entities its meetings may use; empty = any.
    pub entity_ids: Vec<String>,
    /// The last time its link was read.
    pub checked_at: Option<String>,
    /// What went wrong at the last read, in words.
    pub problem: Option<String>,
    /// Its upcoming meetings (with a link, or in person), as last read.
    pub upcoming: u32,
}

/// A meeting coming up (with a link, or in person), for the Meetings and Today pages.
#[derive(Debug, Clone, Serialize, Type)]
pub struct UpcomingMeeting {
    /// "<event uid>@<start unix seconds>": kept on a meeting recorded from it.
    pub key: String,
    pub account_id: String,
    pub title: String,
    pub starts_at: String,
    pub ends_at: String,
    /// Empty for a meeting in person.
    pub link: String,
    /// "meet", "teams", "zoom" or "in_person".
    pub platform: String,
    pub repeats: bool,
    /// The meeting recorded from it, if any.
    pub meeting_id: Option<String>,
    /// The project its series' meetings are in (D-110): the newest recorded occurrence's.
    pub project_id: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    provider: String,
    email: String,
    entity_ids: String,
    checked_at: Option<String>,
    problem: Option<String>,
}

impl Row {
    fn account(self, calendars: &Calendars) -> CalendarAccount {
        let upcoming = calendars.count(&self.id);
        CalendarAccount {
            entity_ids: serde_json::from_str(&self.entity_ids).unwrap_or_default(),
            id: self.id,
            provider: self.provider,
            email: self.email,
            checked_at: self.checked_at,
            problem: self.problem,
            upcoming,
        }
    }
}

async fn rows(pool: &SqlitePool) -> Result<Vec<Row>> {
    Ok(sqlx::query_as("SELECT id, provider, email, entity_ids, checked_at, problem FROM calendar_account ORDER BY created_at, id").fetch_all(pool).await?)
}

async fn row(pool: &SqlitePool, id: &str) -> Result<Row> {
    sqlx::query_as("SELECT id, provider, email, entity_ids, checked_at, problem FROM calendar_account WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::not_found("That calendar isn't connected any more").into())
}

pub async fn list(pool: &SqlitePool, calendars: &Calendars) -> Result<Vec<CalendarAccount>> {
    Ok(rows(pool).await?.into_iter().map(|r| r.account(calendars)).collect())
}

pub async fn get(pool: &SqlitePool, calendars: &Calendars, id: &str) -> Result<CalendarAccount> {
    Ok(row(pool, id).await?.account(calendars))
}

// ---- the links file ----

fn links_path(root: &Path) -> PathBuf {
    root.join(LINKS_FILE)
}

fn read_links(root: &Path) -> Result<HashMap<String, String>> {
    crate::kernel::owner_file::read(&links_path(root))
}

fn save_link(root: &Path, id: &str, link: &str) -> Result<()> {
    crate::kernel::owner_file::put(&links_path(root), id, link)
}

fn drop_link(root: &Path, id: &str) -> Result<()> {
    crate::kernel::owner_file::remove(&links_path(root), id)
}

// ---- reading ----

/// One account's link read now: its occurrences, or what went wrong.
async fn read_one(provider: &str, email: &str, link: &str) -> Result<Vec<ics::Occurrence>, fetch::Problem> {
    let text = fetch::get(provider, link).await?;
    let read = ics::read(&text, email, Utc::now(), DAYS);
    if read.busy_only {
        return Err(fetch::Problem {
            message: "This link shows only when you're busy: publish the calendar with “Can view all details” and paste the new link.".into(),
            offline: false,
        });
    }
    Ok(read.occurrences)
}

async fn record(pool: &SqlitePool, id: &str, problem: Option<&str>) -> Result<()> {
    if problem.is_some() {
        sqlx::query("UPDATE calendar_account SET problem = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
            .bind(problem)
            .bind(id)
            .execute(pool)
            .await?;
    } else {
        sqlx::query(
            "UPDATE calendar_account SET problem = NULL, checked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), \
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
        )
        .bind(id)
        .execute(pool)
        .await?;
    }
    Ok(())
}

fn changed(app: &AppHandle) {
    let _ = CalendarChanged {}.emit(app);
}

/// Reads every account's link (one refresh at a time: a second call waits for the running one and
/// returns). False when a provider couldn't be reached (offline).
pub async fn refresh(app: &AppHandle) -> Result<bool> {
    let calendars = app.state::<Calendars>();
    let Ok(_turn) = calendars.refreshing.try_lock() else {
        let _ = calendars.refreshing.lock().await;
        return Ok(true);
    };
    let hub = app.state::<Hub>();
    let pool = hub.pool()?;
    let links = read_links(hub.root())?;
    let reads = rows(&pool).await?.into_iter().map(|r| {
        let link = links.get(&r.id).cloned();
        async move {
            let result = match link {
                Some(link) => read_one(&r.provider, &r.email, &link).await,
                None => Err(fetch::Problem { message: "Its link is missing: paste it again (Replace link).".into(), offline: false }),
            };
            (r.id, result)
        }
    });
    let mut reached = true;
    for (id, result) in futures_util::future::join_all(reads).await {
        match result {
            Ok(found) => {
                calendars.set(&id, found);
                record(&pool, &id, None).await?;
            }
            Err(problem) => {
                reached &= !problem.offline;
                tracing::info!("calendar {id} not read: {}", problem.message);
                record(&pool, &id, Some(&problem.message)).await?;
            }
        }
    }
    // An account removed while this ran isn't brought back by its read.
    let current: Vec<String> = rows(&pool).await?.into_iter().map(|r| r.id).collect();
    calendars.found.write().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|id, _| current.contains(id));
    changed(app);
    Ok(reached)
}

/// After the Mac wakes: the network may take a moment, so up to three tries.
async fn refresh_after_wake(app: &AppHandle) {
    for wait in [5, 20, 40] {
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        match refresh(app).await {
            Ok(true) => return,
            Ok(false) => continue,
            Err(err) => {
                tracing::warn!("calendars not refreshed after wake: {err:#}");
                return;
            }
        }
    }
}

/// Refreshes the calendars each time the Mac wakes from sleep (NSWorkspaceDidWakeNotification).
pub fn watch_wake(app: &AppHandle) {
    use objc2_app_kit::{NSWorkspace, NSWorkspaceDidWakeNotification};
    let app = app.clone();
    let block = block2::RcBlock::new(move |_: std::ptr::NonNull<objc2_foundation::NSNotification>| {
        let app = app.clone();
        // New Dawn's mailbox too (D-110), once the network is back.
        let mail = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            crate::kernel::mail::soon(&mail);
        });
        tauri::async_runtime::spawn(async move { refresh_after_wake(&app).await });
    });
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: a static AppKit constant; no object or queue (the block runs where it's posted, and
    // only spawns a task).
    let observer = unsafe { center.addObserverForName_object_queue_usingBlock(Some(NSWorkspaceDidWakeNotification), None, None, &block) };
    // For the app's life.
    std::mem::forget(observer);
}

// ---- accounts ----

fn check_email(email: &str) -> Result<String> {
    let email = email.trim();
    if !email.contains('@') || email.len() > 200 {
        bail!(AppError::invalid("Type the account's email address."));
    }
    Ok(email.to_owned())
}

fn check_provider(provider: &str) -> Result<()> {
    if provider != "google" && provider != "outlook" {
        bail!(AppError::invalid("Pick Google or Outlook."));
    }
    Ok(())
}

/// Connects an account: its link is read first (nothing is kept if that fails), then saved.
pub async fn add(app: &AppHandle, provider: &str, email: &str, link: &str) -> Result<CalendarAccount> {
    check_provider(provider)?;
    let email = check_email(email)?;
    let link = fetch::link(provider, link).map_err(AppError::invalid)?;
    let found = read_one(provider, &email, &link).await.map_err(|p| AppError::invalid(p.message))?;
    let hub = app.state::<Hub>();
    let pool = hub.pool()?;
    let id = uuid::Uuid::now_v7().to_string();
    save_link(hub.root(), &id, &link)?;
    sqlx::query("INSERT INTO calendar_account (id, provider, email, checked_at) VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))")
        .bind(&id)
        .bind(provider)
        .bind(&email)
        .execute(&pool)
        .await?;
    let calendars = app.state::<Calendars>();
    calendars.set(&id, found);
    changed(app);
    get(&pool, &calendars, &id).await
}

/// A new link for an account (the old one was reset): read first, then kept.
pub async fn replace_link(app: &AppHandle, id: &str, link: &str) -> Result<CalendarAccount> {
    let hub = app.state::<Hub>();
    let pool = hub.pool()?;
    let account = row(&pool, id).await?;
    let link = fetch::link(&account.provider, link).map_err(AppError::invalid)?;
    let found = read_one(&account.provider, &account.email, &link).await.map_err(|p| AppError::invalid(p.message))?;
    save_link(hub.root(), id, &link)?;
    record(&pool, id, None).await?;
    let calendars = app.state::<Calendars>();
    calendars.set(id, found);
    changed(app);
    get(&pool, &calendars, id).await
}

/// The entities an account's meetings may use (active ones only — archived or gone ones are dropped; empty = any).
pub async fn set_entities(app: &AppHandle, id: &str, entity_ids: Vec<String>) -> Result<CalendarAccount> {
    let hub = app.state::<Hub>();
    let pool = hub.pool()?;
    row(&pool, id).await?;
    let mut kept = Vec::new();
    for entity in entity_ids {
        let active: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM entity WHERE id = ? AND archived = 0)")
            .bind(&entity)
            .fetch_one(&pool)
            .await?;
        if !active {
            continue; // archived since it was picked: dropped, so the rest can still be edited
        }
        if !kept.contains(&entity) {
            kept.push(entity);
        }
    }
    sqlx::query("UPDATE calendar_account SET entity_ids = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(serde_json::to_string(&kept)?)
        .bind(id)
        .execute(&pool)
        .await?;
    changed(app);
    get(&pool, &app.state::<Calendars>(), id).await
}

/// Disconnects an account: its row, its link and what was read from it.
pub async fn remove(app: &AppHandle, id: &str) -> Result<()> {
    let hub = app.state::<Hub>();
    let pool = hub.pool()?;
    sqlx::query("DELETE FROM calendar_account WHERE id = ?").bind(id).execute(&pool).await?;
    drop_link(hub.root(), id)?;
    app.state::<Calendars>().forget(id);
    changed(app);
    Ok(())
}

/// Every account's meetings still to end, soonest first, each with the meeting recorded
/// from it if there is one.
pub async fn upcoming(pool: &SqlitePool, calendars: &Calendars) -> Result<Vec<UpcomingMeeting>> {
    let now = Utc::now();
    let horizon = now + chrono::Duration::days(DAYS);
    let mut list: Vec<UpcomingMeeting> = {
        let found = calendars.found.read().unwrap_or_else(std::sync::PoisonError::into_inner);
        found
            .iter()
            .flat_map(|(account, occurrences)| {
                occurrences.iter().filter(|o| o.end > now && (!o.repeats || o.start < horizon)).map(move |o| UpcomingMeeting {
                    key: o.key(),
                    account_id: account.clone(),
                    title: o.title.clone(),
                    starts_at: o.start.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    ends_at: o.end.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                    link: o.link.clone(),
                    platform: o.platform.to_owned(),
                    repeats: o.repeats,
                    meeting_id: None,
                    project_id: None,
                })
            })
            .collect()
    };
    list.sort_by(|a, b| a.starts_at.cmp(&b.starts_at).then_with(|| a.title.cmp(&b.title)));
    if !list.is_empty() {
        let keys = serde_json::to_string(&list.iter().map(|u| &u.key).collect::<Vec<_>>())?;
        let recorded: Vec<(String, String)> = sqlx::query_as(
            "SELECT calendar_event, id FROM meeting WHERE calendar_event IN (SELECT value FROM json_each(?)) ORDER BY held_on",
        )
        .bind(keys)
        .fetch_all(pool)
        .await?;
        let recorded: HashMap<String, String> = recorded.into_iter().collect();
        // A series' project: the newest of its recorded meetings that is in one (oldest first,
        // so the newest wins).
        let filed: Vec<(String, String)> = sqlx::query_as(
            "SELECT calendar_event, project_id FROM meeting WHERE calendar_event IS NOT NULL AND project_id IS NOT NULL ORDER BY held_on",
        )
        .fetch_all(pool)
        .await?;
        let mut series: HashMap<&str, String> = HashMap::new();
        for (key, project) in &filed {
            series.insert(uid_of(key), project.clone());
        }
        for u in &mut list {
            u.meeting_id = recorded.get(&u.key).cloned();
            u.project_id = series.get(uid_of(&u.key)).cloned();
        }
    }
    Ok(list)
}

/// The event's uid in an occurrence's key ("<uid>@<start>"; a uid may hold an @ itself).
fn uid_of(key: &str) -> &str {
    key.rsplit_once('@').map_or(key, |(uid, _)| uid)
}

/// A meeting started from an Upcoming row remembers its occurrence, and joins the project its
/// series' earlier meetings are in, unless the owner chose one (D-110).
pub async fn link_meeting(pool: &SqlitePool, meeting_id: &str, key: &str) -> Result<()> {
    sqlx::query("UPDATE meeting SET calendar_event = ? WHERE id = ?").bind(key).bind(meeting_id).execute(pool).await?;
    let series = format!("{}@", uid_of(key));
    // The project of the series' latest meeting in one — unless that project is done or archived.
    let found: Option<(String, bool)> = sqlx::query_as(
        "SELECT m.project_id, (p.status <> 'done' AND pm.archived_at IS NULL) FROM meeting m \
         JOIN project p ON p.id = m.project_id LEFT JOIN pm_project pm ON pm.project_id = p.id \
         WHERE m.id <> ?1 AND substr(m.calendar_event, 1, length(?2)) = ?2 ORDER BY m.held_on DESC LIMIT 1",
    )
    .bind(meeting_id)
    .bind(&series)
    .fetch_optional(pool)
    .await?;
    if let Some((project, true)) = found {
        sqlx::query("UPDATE meeting SET project_id = ?, project_by = 'series' WHERE id = ? AND project_by IS NULL")
            .bind(project)
            .bind(meeting_id)
            .execute(pool)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_links_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("newdawn-cal-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(read_links(&dir).unwrap().is_empty());
        save_link(&dir, "a", "https://calendar.google.com/x").unwrap();
        save_link(&dir, "b", "https://outlook.office365.com/y").unwrap();
        let links = read_links(&dir).unwrap();
        assert_eq!(links.len(), 2);
        let mode = std::fs::metadata(links_path(&dir)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_meeting_joins_its_series_project_unless_one_was_chosen() {
        let root = std::env::temp_dir().join(format!("nd-series-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&root).unwrap();
        let hub = crate::kernel::hub::Hub::open(root.clone()).await.unwrap();
        hub.open_library().await.unwrap();
        let pool = hub.pool().unwrap();
        sqlx::query("INSERT INTO project (id, name, status) VALUES ('p1', 'Site', 'active')").execute(&pool).await.unwrap();
        for (id, day) in [("m1", "2026-12-01"), ("m2", "2026-12-08"), ("m3", "2026-12-15"), ("m4", "2026-12-15"), ("m5", "2026-12-22")] {
            sqlx::query("INSERT INTO meeting (id, title, held_on) VALUES (?, 'Weekly', ?)").bind(id).bind(day).execute(&pool).await.unwrap();
        }
        let project = |id: &'static str| {
            let pool = pool.clone();
            async move { sqlx::query_as::<_, (Option<String>, Option<String>)>("SELECT project_id, project_by FROM meeting WHERE id = ?").bind(id).fetch_one(&pool).await.unwrap() }
        };
        // The first of a series has nothing to follow.
        link_meeting(&pool, "m1", "weekly@x.com@2026-12-01T09:00").await.unwrap();
        assert_eq!(project("m1").await, (None, None));
        sqlx::query("UPDATE meeting SET project_id = 'p1', project_by = 'you' WHERE id = 'm1'").execute(&pool).await.unwrap();
        // The next follows it (a uid may hold an @).
        link_meeting(&pool, "m2", "weekly@x.com@2026-12-08T09:00").await.unwrap();
        assert_eq!(project("m2").await, (Some("p1".into()), Some("series".into())));
        // Another series doesn't.
        link_meeting(&pool, "m3", "weekly@x.co@2026-12-15T09:00").await.unwrap();
        assert_eq!(project("m3").await, (None, None));
        // The owner's choice, even "no project", wins.
        sqlx::query("UPDATE meeting SET project_by = 'you' WHERE id = 'm4'").execute(&pool).await.unwrap();
        link_meeting(&pool, "m4", "weekly@x.com@2026-12-15T09:00").await.unwrap();
        assert_eq!(project("m4").await, (None, Some("you".into())));
        // A done project takes no more meetings.
        sqlx::query("UPDATE project SET status = 'done' WHERE id = 'p1'").execute(&pool).await.unwrap();
        link_meeting(&pool, "m5", "weekly@x.com@2026-12-22T09:00").await.unwrap();
        assert_eq!(project("m5").await, (None, None));
        drop(pool);
        drop(hub);
        let _ = std::fs::remove_dir_all(&root);
    }
}
