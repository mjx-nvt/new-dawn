use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::kernel::upgrade::library_dir;
use crate::modules::entities::{self, Entity, EntityInput, EntityPatch};

/// The entities (D-097); archived ones too when asked.
#[tauri::command]
#[specta::specta]
pub async fn list_entities(hub: State<'_, Hub>, archived: bool) -> Result<Vec<Entity>, AppError> {
    Ok(entities::list(&hub.pool()?, archived).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn create_entity(hub: State<'_, Hub>, input: EntityInput) -> Result<Entity, AppError> {
    Ok(entities::create(&hub.pool()?, input).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn update_entity(hub: State<'_, Hub>, id: String, patch: EntityPatch) -> Result<Entity, AppError> {
    Ok(entities::update(&hub.pool()?, &id, patch).await?)
}

/// `to`'s brand takes `from`'s look and files ("Copy brand from…", D-103).
#[tauri::command]
#[specta::specta]
pub async fn copy_entity_brand(hub: State<'_, Hub>, from: String, to: String) -> Result<Entity, AppError> {
    Ok(entities::copy_brand(&hub.pool()?, &library_dir(hub.root()), &from, &to).await?)
}

/// Settings → Entities → Edit: the entity's page in the main window.
#[tauri::command]
#[specta::specta]
pub fn open_entity(app: AppHandle, id: String) -> Result<(), AppError> {
    Ok(crate::kernel::windows::open_entity(&app, id)?)
}

/// `from`'s meetings and projects become `into`'s; `from` is archived.
#[tauri::command]
#[specta::specta]
pub async fn merge_entities(hub: State<'_, Hub>, from: String, into: String) -> Result<Entity, AppError> {
    Ok(entities::merge(&hub.pool()?, &from, &into).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_meeting_entity(
    hub: State<'_, Hub>,
    meeting_id: String,
    entity_id: Option<String>,
) -> Result<(), AppError> {
    Ok(entities::set_meeting(&hub.pool()?, &meeting_id, entity_id.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_project_entity(
    hub: State<'_, Hub>,
    project_id: String,
    entity_id: Option<String>,
) -> Result<(), AppError> {
    Ok(entities::set_project(&hub.pool()?, &project_id, entity_id.as_deref()).await?)
}
