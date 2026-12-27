use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::Hub;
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
