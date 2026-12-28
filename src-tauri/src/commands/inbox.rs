use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::kernel::mail::{self, MailboxStatus};
use crate::modules::inbox::{self, EmailItem};
use crate::modules::mail_track;

/// The emails read, newest first, with what came of each.
#[tauri::command]
#[specta::specta]
pub async fn list_emails(
    hub: State<'_, Hub>,
) -> Result<Vec<EmailItem>, AppError> {
    Ok(inbox::list(&hub.pool()?).await?)
}

/// Reads an .eml file the owner chose (D-056).
#[tauri::command]
#[specta::specta]
pub async fn read_email_file(
    app: AppHandle,
    path: String,
) -> Result<EmailItem, AppError> {
    Ok(inbox::read_file(&app, &path).await?)
}

/// Reads the email selected in Apple Mail.
#[tauri::command]
#[specta::specta]
pub async fn read_mail_selection(app: AppHandle) -> Result<EmailItem, AppError> {
    Ok(inbox::read_mail(&app).await?)
}

/// Forgets an email: its text and the proposals still waiting.
#[tauri::command]
#[specta::specta]
pub async fn forget_email(
    hub: State<'_, Hub>,
    id: String,
) -> Result<(), AppError> {
    Ok(inbox::forget(&hub.pool()?, &id).await?)
}

/// Add to Tasks: an email's proposed task becomes the owner's.
#[tauri::command]
#[specta::specta]
pub async fn add_email_task(
    hub: State<'_, Hub>,
    id: String,
) -> Result<(), AppError> {
    Ok(inbox::add_task(&hub.pool()?, &id).await?)
}

/// Dismisses an email's proposed task.
#[tauri::command]
#[specta::specta]
pub async fn dismiss_email_task(
    hub: State<'_, Hub>,
    id: String,
) -> Result<(), AppError> {
    Ok(inbox::dismiss_task(&hub.pool()?, &id).await?)
}

/// A project's emails, oldest first (D-110).
#[tauri::command]
#[specta::specta]
pub async fn project_emails(hub: State<'_, Hub>, project_id: String) -> Result<Vec<EmailItem>, AppError> {
    Ok(inbox::of_project(&hub.pool()?, &project_id).await?)
}

/// Opens an email: its text, and it's read.
#[tauri::command]
#[specta::specta]
pub async fn open_email(hub: State<'_, Hub>, id: String) -> Result<String, AppError> {
    Ok(inbox::open(&hub.pool()?, &id).await?)
}

/// Read with AI: the Email reading agent on a kept email (D-110).
#[tauri::command]
#[specta::specta]
pub async fn read_email_with_ai(app: AppHandle, id: String) -> Result<EmailItem, AppError> {
    Ok(inbox::read_kept(&app, &id).await?)
}

/// Files an email's conversation in a project, or takes it out (None) (D-110).
#[tauri::command]
#[specta::specta]
pub async fn file_email(hub: State<'_, Hub>, id: String, project_id: Option<String>) -> Result<(), AppError> {
    Ok(mail_track::file_conversation(&hub.pool()?, &id, project_id.as_deref().filter(|p| !p.is_empty())).await?)
}

/// .eml files added to a project; how many were new (D-110).
#[tauri::command]
#[specta::specta]
pub async fn add_project_emails(app: AppHandle, project_id: String, paths: Vec<String>) -> Result<u32, AppError> {
    Ok(mail_track::add_files(&app, &project_id, &paths).await?)
}

/// New Dawn's mailbox: its address, when it was read, what went wrong (D-110).
#[tauri::command]
#[specta::specta]
pub async fn mailbox_status(app: AppHandle) -> Result<MailboxStatus, AppError> {
    Ok(mail::status(&app).await?)
}

/// Sets New Dawn's mailbox up (signs in once to check).
#[tauri::command]
#[specta::specta]
pub async fn set_mailbox(app: AppHandle, address: String, password: String) -> Result<MailboxStatus, AppError> {
    Ok(mail::set(&app, &address, &password).await?)
}

/// Forgets New Dawn's mailbox (the emails filed stay).
#[tauri::command]
#[specta::specta]
pub async fn remove_mailbox(app: AppHandle) -> Result<MailboxStatus, AppError> {
    Ok(mail::remove(&app).await?)
}

/// Reads New Dawn's mailbox now.
#[tauri::command]
#[specta::specta]
pub async fn refresh_mailbox(app: AppHandle) -> Result<MailboxStatus, AppError> {
    Ok(mail::refresh(&app).await?)
}
