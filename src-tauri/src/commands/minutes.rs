use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::export::pdf::{self, ConverterInfo};
use crate::kernel::hub::WorkspaceHub;
use crate::modules::meetings::minutes::{self, ExportOptions, MinutesExport, MinutesFile};

#[tauri::command]
#[specta::specta]
pub async fn export_minutes_docx(
    app: AppHandle,
    slug: String,
    meeting_id: String,
    options: ExportOptions,
) -> Result<MinutesExport, AppError> {
    Ok(minutes::export_docx(&app, &slug, &meeting_id, options).await?)
}

/// PDF of an existing export's DOCX (picks up edits made in Word since; replaces an older PDF).
#[tauri::command]
#[specta::specta]
pub async fn export_minutes_pdf(
    hub: State<'_, WorkspaceHub>,
    slug: String,
    export_id: String,
) -> Result<MinutesExport, AppError> {
    Ok(minutes::export_pdf(&hub, &slug, &export_id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_minutes_exports(
    hub: State<'_, WorkspaceHub>,
    slug: String,
    meeting_id: String,
) -> Result<Vec<MinutesExport>, AppError> {
    Ok(minutes::list(&hub.pool(&slug)?, &meeting_id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_converters() -> Result<Vec<ConverterInfo>, AppError> {
    Ok(pdf::list())
}

/// Opens an export's DOCX or PDF in its default app, or shows it in Finder (`reveal`).
#[tauri::command]
#[specta::specta]
pub async fn open_minutes_file(
    hub: State<'_, WorkspaceHub>,
    slug: String,
    export_id: String,
    file: MinutesFile,
    reveal: bool,
) -> Result<(), AppError> {
    Ok(minutes::open_file(&hub, &slug, &export_id, file, reveal).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn delete_minutes_export(
    hub: State<'_, WorkspaceHub>,
    slug: String,
    export_id: String,
) -> Result<(), AppError> {
    Ok(minutes::delete_export(&hub, &slug, &export_id).await?)
}

// ---- the minutes as a document (plan v6, D-099) ----

use crate::kernel::brand::brands::Labels;
use crate::kernel::hub::LIBRARY_SLUG;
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
