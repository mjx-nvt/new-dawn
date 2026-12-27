//! A record's files (0.10.6): add, save as, delete — the library's `files/` folder through the hub.

use std::path::Path;

use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::kernel::records;
use crate::kernel::records::files;
use crate::kernel::records::types::Json;

/// Copies a file into the library and attaches it to the record.
#[tauri::command]
#[specta::specta]
pub async fn add_attachment(hub: State<'_, Hub>, object: String, id: String, path: String) -> Result<Json, AppError> {
    let actor = records::actor_of(&hub).await?;
    let folder = hub.folder();
    let pool = hub.pool()?;
    let object = records::object(&pool, &object).await?;
    Ok(Json(files::add(&pool, &folder, &object, &id, Path::new(&path), &actor).await?))
}

/// A picture pasted or dropped into the editor, as bytes.
#[tauri::command]
#[specta::specta]
pub async fn add_attachment_bytes(hub: State<'_, Hub>, object: String, id: String, name: String, bytes: Vec<u8>) -> Result<Json, AppError> {
    let actor = records::actor_of(&hub).await?;
    let folder = hub.folder();
    let pool = hub.pool()?;
    let object = records::object(&pool, &object).await?;
    Ok(Json(files::add_bytes(&pool, &folder, &object, &id, &name, &bytes, &actor).await?))
}

/// Copies an attachment's file to where the owner chose.
#[tauri::command]
#[specta::specta]
pub async fn save_attachment(hub: State<'_, Hub>, id: String, to: String) -> Result<(), AppError> {
    let folder = hub.folder();
    Ok(files::save_as(&hub.pool()?, &folder, &id, Path::new(&to)).await?)
}

/// The attachment's file on disk (for Open and Reveal in Finder).
#[tauri::command]
#[specta::specta]
pub async fn attachment_path(hub: State<'_, Hub>, id: String) -> Result<String, AppError> {
    let folder = hub.folder();
    Ok(files::path_of(&hub.pool()?, &folder, &id).await?.to_string_lossy().into_owned())
}

#[tauri::command]
#[specta::specta]
pub async fn delete_attachment(hub: State<'_, Hub>, id: String) -> Result<(), AppError> {
    let actor = records::actor_of(&hub).await?;
    Ok(files::remove(&hub.pool()?, &id, &actor).await?)
}
