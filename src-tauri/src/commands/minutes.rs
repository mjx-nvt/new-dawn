use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::WorkspaceHub;
use crate::modules::meetings::minutes::{self, MinutesExport, MinutesFile};

/// The minutes as a PDF: `html` is the print page the window made from the canvas.
#[tauri::command]
#[specta::specta]
pub async fn export_minutes_pdf(hub: State<'_, WorkspaceHub>, meeting_id: String, html: String, file_name: Option<String>) -> Result<MinutesExport, AppError> {
    Ok(minutes::export_pdf(&hub, &meeting_id, &html, file_name.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_minutes_exports(hub: State<'_, WorkspaceHub>, meeting_id: String) -> Result<Vec<MinutesExport>, AppError> {
    Ok(minutes::list(&hub.pool(LIBRARY_SLUG)?, &meeting_id).await?)
}

/// Opens an export's file, or shows it in Finder.
#[tauri::command]
#[specta::specta]
pub async fn open_minutes_file(hub: State<'_, WorkspaceHub>, export_id: String, file: MinutesFile, reveal: bool) -> Result<(), AppError> {
    Ok(minutes::open_file(&hub, &export_id, file, reveal).await?)
}

/// Moves an export's files to the Trash.
#[tauri::command]
#[specta::specta]
pub async fn delete_minutes_export(hub: State<'_, WorkspaceHub>, export_id: String) -> Result<(), AppError> {
    Ok(minutes::delete_export(&hub, &export_id).await?)
}

// ---- the minutes as a document (plan v6, D-099) ----

use crate::kernel::hub::LIBRARY_SLUG;

use crate::kernel::brand::brands::Labels;
use crate::kernel::upgrade::library_dir;
use crate::modules::meetings::minutes_doc::{self, Minutes, MinutesVersion};

async fn owner(hub: &WorkspaceHub) -> Result<String, AppError> {
    Ok(crate::kernel::profile::get(hub).await?.name)
}

/// A meeting's minutes: made from its summary the first time, kept in step with it until edited.
#[tauri::command]
#[specta::specta]
pub async fn get_minutes(hub: State<'_, WorkspaceHub>, meeting_id: String) -> Result<Minutes, AppError> {
    let owner = owner(&hub).await?;
    Ok(minutes_doc::get(&hub.pool(LIBRARY_SLUG)?, &library_dir(hub.root()), &meeting_id, &owner).await?)
}

/// The owner's edit: the editor's JSON.
#[tauri::command]
#[specta::specta]
pub async fn save_minutes(hub: State<'_, WorkspaceHub>, meeting_id: String, doc: String) -> Result<Minutes, AppError> {
    Ok(minutes_doc::save(&hub.pool(LIBRARY_SLUG)?, &library_dir(hub.root()), &meeting_id, &doc).await?)
}

/// Made again from the summary, in `labels` when given (what they were is kept as a version).
#[tauri::command]
#[specta::specta]
pub async fn regenerate_minutes(hub: State<'_, WorkspaceHub>, meeting_id: String, labels: Option<Labels>) -> Result<Minutes, AppError> {
    let owner = owner(&hub).await?;
    let reason = if labels.is_some() { "before changing the labels" } else { "before making them again" };
    Ok(minutes_doc::regenerate(&hub.pool(LIBRARY_SLUG)?, &library_dir(hub.root()), &meeting_id, &owner, labels, reason).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_minutes_brand(hub: State<'_, WorkspaceHub>, meeting_id: String, brand_id: Option<String>) -> Result<Minutes, AppError> {
    let owner = owner(&hub).await?;
    Ok(minutes_doc::set_brand(&hub.pool(LIBRARY_SLUG)?, &library_dir(hub.root()), &meeting_id, &owner, brand_id.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_minutes_versions(hub: State<'_, WorkspaceHub>, meeting_id: String) -> Result<Vec<MinutesVersion>, AppError> {
    Ok(minutes_doc::versions(&hub.pool(LIBRARY_SLUG)?, &meeting_id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn restore_minutes_version(hub: State<'_, WorkspaceHub>, meeting_id: String, version_id: String) -> Result<Minutes, AppError> {
    Ok(minutes_doc::restore(&hub.pool(LIBRARY_SLUG)?, &library_dir(hub.root()), &meeting_id, &version_id).await?)
}
