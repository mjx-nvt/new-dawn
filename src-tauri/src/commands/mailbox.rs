//! Apple Mail as the connected account (D-066, 0.10.9): a record's email threads and calendar,
//! the mail settings, the blocklist, a person added from a thread.

use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::{WorkspaceHub, LIBRARY_SLUG};
use crate::kernel::records::types::Json;
use crate::kernel::records;
use crate::modules::crm::CalendarEvent;
use crate::modules::mailbox::{self, Blocked, EmailMessage, EmailThreads, MailSettings};

/// The record's threads from the cache, read from Mail again when `refresh` or when stale.
#[tauri::command]
#[specta::specta]
pub async fn list_email_threads(hub: State<'_, WorkspaceHub>, object: String, id: String, refresh: bool) -> Result<EmailThreads, AppError> {
    let pool = hub.pool(LIBRARY_SLUG)?;
    let def = records::object(&pool, &object).await?;
    Ok(mailbox::threads(&pool, &def, &id, refresh).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_email_messages(hub: State<'_, WorkspaceHub>, thread_id: String) -> Result<Vec<EmailMessage>, AppError> {
    Ok(mailbox::messages(&hub.pool(LIBRARY_SLUG)?, &thread_id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn mail_settings(hub: State<'_, WorkspaceHub>) -> Result<MailSettings, AppError> {
    Ok(mailbox::settings(&hub.pool(LIBRARY_SLUG)?).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_mail_settings(hub: State<'_, WorkspaceHub>, settings: MailSettings) -> Result<(), AppError> {
    Ok(mailbox::set_settings(&hub.pool(LIBRARY_SLUG)?, &settings).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_blocklist(hub: State<'_, WorkspaceHub>) -> Result<Vec<Blocked>, AppError> {
    Ok(mailbox::blocklist(&hub.pool(LIBRARY_SLUG)?).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn block_handle(hub: State<'_, WorkspaceHub>, handle: String) -> Result<Blocked, AppError> {
    Ok(mailbox::block(&hub.pool(LIBRARY_SLUG)?, &handle).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn unblock_handle(hub: State<'_, WorkspaceHub>, id: String) -> Result<(), AppError> {
    Ok(mailbox::unblock(&hub.pool(LIBRARY_SLUG)?, &id).await?)
}

/// A person the CRM didn't know, from a thread's participant.
#[tauri::command]
#[specta::specta]
pub async fn add_person_from_email(hub: State<'_, WorkspaceHub>, handle: String, name: String) -> Result<Json, AppError> {
    let actor = records::actor_of(&hub, LIBRARY_SLUG).await?;
    Ok(Json(mailbox::add_person(&hub.pool(LIBRARY_SLUG)?, &handle, &name, &actor).await?))
}

#[tauri::command]
#[specta::specta]
pub async fn calendar_events(hub: State<'_, WorkspaceHub>, object: String, id: String) -> Result<Vec<CalendarEvent>, AppError> {
    let pool = hub.pool(LIBRARY_SLUG)?;
    let def = records::object(&pool, &object).await?;
    Ok(mailbox::calendar(&pool, &def, &id).await?)
}

/// Whether Mail is running (the Accounts pane's status).
#[tauri::command]
#[specta::specta]
pub async fn mail_running() -> Result<bool, AppError> {
    Ok(mailbox::mail_running().await)
}
