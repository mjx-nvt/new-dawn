use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::modules::projects::{self, Project, ProjectDossier, ProjectPatch};

/// The projects: active first, then on hold, then done.
#[tauri::command]
#[specta::specta]
pub async fn list_projects(
    hub: State<'_, Hub>,
) -> Result<Vec<Project>, AppError> {
    Ok(projects::list(&hub.pool()?).await?)
}

/// A project's page: the project, the updates waiting, its history and meetings.
#[tauri::command]
#[specta::specta]
pub async fn get_project(
    hub: State<'_, Hub>,
    id: String,
) -> Result<ProjectDossier, AppError> {
    Ok(projects::dossier(&hub.pool()?, &id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn update_project(
    hub: State<'_, Hub>,
    id: String,
    patch: ProjectPatch,
) -> Result<Project, AppError> {
    Ok(projects::update(&hub.pool()?, &id, patch).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn delete_project(
    hub: State<'_, Hub>,
    id: String,
) -> Result<(), AppError> {
    // With its Plane side and its work items' files (D-074).
    let folder = hub.folder();
    Ok(crate::modules::pm::delete(&hub.pool()?, &folder, &id, "me").await?)
}

/// Apply: the proposed change goes into the project.
#[tauri::command]
#[specta::specta]
pub async fn apply_project_update(
    hub: State<'_, Hub>,
    id: String,
) -> Result<Project, AppError> {
    Ok(projects::apply(&hub.pool()?, &id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn dismiss_project_update(
    hub: State<'_, Hub>,
    id: String,
) -> Result<Project, AppError> {
    Ok(projects::dismiss(&hub.pool()?, &id).await?)
}

/// "Find project updates": reads a meeting's summary against the projects now. Returns how many
/// updates it proposed.
#[tauri::command]
#[specta::specta]
pub async fn find_project_updates(
    app: AppHandle,
    meeting_id: String,
) -> Result<u32, AppError> {
    Ok(projects::propose(&app, &meeting_id, true).await?)
}
