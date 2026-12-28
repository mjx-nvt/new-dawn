//! New Dawn's own mailbox (D-110): a Gmail address the owner made for New Dawn alone. They forward to
//! it — by hand, or with a rule for a conversation — and New Dawn reads it 60 s after launch, every
//! 15 minutes, when the Mac wakes and on Refresh, filing each email into its project
//! (`modules::mail_track`). Only `imap.rs` touches the network (CLAUDE.md rule 3). The address and
//! its app password live in `mail-account.json` beside the library (owner-only, never a database,
//! backup or log); where the reading stands (the address read, its UIDVALIDITY and last UID, when,
//! what went wrong) in the library's settings. Removing the mailbox keeps where the reading stands,
//! so connecting the same address again (a new app password) doesn't bring back what was forgotten.

pub mod imap;

use std::time::Duration;

use anyhow::Result;
use serde::Serialize;
use specta::Type;
use sqlx::SqlitePool;
use tauri::{AppHandle, Manager};
use tauri_specta::Event;

use crate::error::AppError;
use crate::events::EmailsChanged;
use crate::kernel::hub::Hub;
use crate::kernel::owner_file;
use crate::modules::{eml, mail_track};

const ACCOUNT_FILE: &str = "mail-account.json";
const EVERY: Duration = Duration::from_secs(15 * 60);
/// Emails filed a run; the rest at the next.
const A_RUN: usize = 200;

/// The Mailbox pane and Inbox → Emails: the address, when it was read, what went wrong.
#[derive(Debug, Clone, Serialize, Type)]
pub struct MailboxStatus {
    /// None until the owner sets the mailbox up.
    pub address: Option<String>,
    pub checked_at: Option<String>,
    pub problem: Option<String>,
    /// Emails filed since New Dawn's mailbox was set up (or last changed).
    pub filed: u32,
}

/// One reading at a time.
static READING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn account(hub: &Hub) -> Result<Option<(String, String)>> {
    let map = owner_file::read(&hub.root().join(ACCOUNT_FILE))?;
    Ok(match (map.get("address"), map.get("password")) {
        (Some(a), Some(p)) if !a.is_empty() && !p.is_empty() => Some((a.clone(), p.clone())),
        _ => None,
    })
}

async fn setting(pool: &SqlitePool, key: &str) -> Result<Option<String>> {
    let row: Option<(String,)> = sqlx::query_as("SELECT value FROM setting WHERE key = ?").bind(key).fetch_optional(pool).await?;
    Ok(row.map(|(v,)| v))
}

async fn set_setting(pool: &SqlitePool, key: &str, value: Option<&str>) -> Result<()> {
    match value {
        Some(value) => {
            sqlx::query(
                "INSERT INTO setting (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value, \
                 updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            )
            .bind(key)
            .bind(value)
            .execute(pool)
            .await?;
        }
        None => {
            sqlx::query("DELETE FROM setting WHERE key = ?").bind(key).execute(pool).await?;
        }
    }
    Ok(())
}

pub async fn status(app: &AppHandle) -> Result<MailboxStatus> {
    let hub = app.state::<Hub>();
    let pool = hub.pool()?;
    let address = account(&hub)?.map(|(a, _)| a);
    Ok(MailboxStatus {
        checked_at: setting(&pool, "mailbox.checked_at").await?,
        problem: setting(&pool, "mailbox.problem").await?,
        filed: setting(&pool, "mailbox.filed").await?.and_then(|n| n.parse().ok()).unwrap_or(0),
        address,
    })
}

fn check_address(address: &str) -> Result<String> {
    let address = address.trim().to_lowercase();
    let ok = address.split_once('@').is_some_and(|(l, d)| !l.is_empty() && d.contains('.')) && address.len() <= 200 && !address.contains(char::is_whitespace);
    if !ok {
        anyhow::bail!(AppError::invalid("Type the mailbox's Gmail address."));
    }
    if address.split_once('@').is_some_and(|(l, _)| l.contains('+')) {
        anyhow::bail!(AppError::invalid("Type the address without a +: the + addresses are the projects'."));
    }
    Ok(address)
}

/// Sets the mailbox up: signs in once to check the address and the app password, then keeps them
/// and reads it in the background. A new address reads from its start.
pub async fn set(app: &AppHandle, address: &str, password: &str) -> Result<MailboxStatus> {
    let address = check_address(address)?;
    // Google shows app passwords in groups of four ("abcd efgh ijkl mnop").
    let password: String = password.chars().filter(|c| !c.is_whitespace()).collect();
    if password.len() < 8 || password.len() > 64 {
        anyhow::bail!(AppError::invalid("Paste the app password Google made for New Dawn (16 letters)."));
    }
    let mut session = imap::Session::open(&address, &password).await.map_err(problem)?;
    session.examine().await.map_err(problem)?;
    session.logout().await;
    let hub = app.state::<Hub>();
    let pool = hub.pool()?;
    let file = hub.root().join(ACCOUNT_FILE);
    {
        // Not while a reading of the old mailbox still writes where it stands.
        let _turn = READING.lock().await;
        if setting(&pool, "mailbox.address").await?.as_deref() != Some(address.as_str()) {
            for key in ["mailbox.uidvalidity", "mailbox.last_uid", "mailbox.filed", "mailbox.problem", "mailbox.checked_at"] {
                set_setting(&pool, key, None).await?;
            }
            set_setting(&pool, "mailbox.address", Some(&address)).await?;
        }
        set_setting(&pool, "mailbox.problem", None).await?;
        owner_file::put(&file, "address", &address)?;
        owner_file::put(&file, "password", &password)?;
    }
    soon(app);
    status(app).await
}

/// Forgets the mailbox: the address and password go; the emails already filed stay, and so does
/// where the reading stands (the same address connected again goes on from there).
pub async fn remove(app: &AppHandle) -> Result<MailboxStatus> {
    let hub = app.state::<Hub>();
    let file = hub.root().join(ACCOUNT_FILE);
    let pool = hub.pool()?;
    let _turn = READING.lock().await;
    owner_file::remove(&file, "password")?;
    owner_file::remove(&file, "address")?;
    for key in ["mailbox.problem", "mailbox.checked_at"] {
        set_setting(&pool, key, None).await?;
    }
    let _ = EmailsChanged {}.emit(app);
    status(app).await
}

/// A sign-in or reading failure as the owner should read it.
fn problem(err: anyhow::Error) -> anyhow::Error {
    match err.downcast::<imap::Problem>() {
        Ok(p) => AppError::new("mailbox", p.message).into(),
        Err(err) => err,
    }
}

/// Reads what's new in the mailbox and files it. A second call while one runs waits for it.
pub async fn refresh(app: &AppHandle) -> Result<MailboxStatus> {
    let Ok(_turn) = READING.try_lock() else {
        let _ = READING.lock().await;
        return status(app).await;
    };
    let hub = app.state::<Hub>();
    let Some((address, password)) = account(&hub)? else {
        return status(app).await;
    };
    let pool = hub.pool()?;
    // Its emails are Projects' (the Inbox): with Projects off they'd pile up unseen.
    if !crate::modules::switches::enabled(&pool).await?.projects {
        return status(app).await;
    }
    let read = read_new(&pool, &address, &password).await;
    let when = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    match &read {
        Ok(n) => {
            set_setting(&pool, "mailbox.problem", None).await?;
            if *n > 0 {
                let filed = setting(&pool, "mailbox.filed").await?.and_then(|n| n.parse::<u32>().ok()).unwrap_or(0) + n;
                set_setting(&pool, "mailbox.filed", Some(&filed.to_string())).await?;
            }
        }
        Err(err) => {
            let message = match err.downcast_ref::<imap::Problem>() {
                Some(p) => p.message.clone(),
                None => format!("{err:#}"),
            };
            tracing::info!("mailbox not read: {message}");
            set_setting(&pool, "mailbox.problem", Some(&message)).await?;
        }
    }
    set_setting(&pool, "mailbox.checked_at", Some(&when)).await?;
    let _ = EmailsChanged {}.emit(app);
    status(app).await
}

/// One sign-in: the emails above the last UID read, filed one by one (the last UID kept after
/// each, so a run cut short starts where it stopped). How many were new.
async fn read_new(pool: &SqlitePool, address: &str, password: &str) -> Result<u32> {
    let mut session = imap::Session::open(address, password).await?;
    let (validity, _) = session.examine().await?;
    let kept_validity = setting(pool, "mailbox.uidvalidity").await?.and_then(|v| v.parse::<u32>().ok());
    // A new UIDVALIDITY means the UIDs were renumbered: read from the start (kept emails are
    // recognised by their Message-ID).
    let mut last = if kept_validity == Some(validity) {
        setting(pool, "mailbox.last_uid").await?.and_then(|v| v.parse().ok()).unwrap_or(0)
    } else {
        set_setting(pool, "mailbox.last_uid", Some("0")).await?;
        set_setting(pool, "mailbox.uidvalidity", Some(&validity.to_string())).await?;
        0
    };
    let mut filed = 0;
    for uid in session.uids_after(last).await?.into_iter().take(A_RUN) {
        let raw = session.fetch(uid).await?;
        let email = tauri::async_runtime::spawn_blocking(move || eml::parse(&raw)).await?;
        if mail_track::file(pool, address, email).await? {
            filed += 1;
        }
        last = uid;
        set_setting(pool, "mailbox.last_uid", Some(&last.to_string())).await?;
    }
    session.logout().await;
    Ok(filed)
}

/// Reads the mailbox in the background now (after it's set up, after the Mac wakes).
pub fn soon(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = refresh(&app).await {
            tracing::warn!("mailbox: {err:#}");
        }
    });
}

/// 60 s after launch, then every 15 minutes while New Dawn runs. Emails kept before 0.13.9 get
/// their conversation key first.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(60)).await;
        if let Ok(pool) = app.state::<Hub>().pool() {
            if let Err(err) = mail_track::backfill_keys(&pool).await {
                tracing::warn!("email conversation keys: {err:#}");
            }
        }
        loop {
            if let Err(err) = refresh(&app).await {
                tracing::warn!("mailbox: {err:#}");
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mailbox_address_is_checked() {
        assert_eq!(check_address(" Box.NewDawn@Gmail.com ").unwrap(), "box.newdawn@gmail.com");
        assert!(check_address("box+ctso@gmail.com").is_err());
        assert!(check_address("not an address").is_err());
        assert!(check_address("box@localhost").is_err());
    }
}
