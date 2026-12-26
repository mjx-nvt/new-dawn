use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::{WorkspaceHub, LIBRARY_SLUG};
use crate::modules::people::{self, Person, PersonInput};

#[tauri::command]
#[specta::specta]
pub async fn list_people(
    hub: State<'_, WorkspaceHub>,
) -> Result<Vec<Person>, AppError> {
    Ok(people::list(&hub.pool(LIBRARY_SLUG)?).await?)
}

/// Adds (no id) or updates a remembered person.
#[tauri::command]
#[specta::specta]
pub async fn save_person(
    hub: State<'_, WorkspaceHub>,
    person: PersonInput,
) -> Result<Person, AppError> {
    Ok(people::save(&hub.pool(LIBRARY_SLUG)?, person).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn delete_person(
    hub: State<'_, WorkspaceHub>,
    id: String,
) -> Result<(), AppError> {
    Ok(people::delete(&hub.pool(LIBRARY_SLUG)?, &id).await?)
}

/// `other` becomes another spelling of `keep`.
#[tauri::command]
#[specta::specta]
pub async fn merge_people(
    hub: State<'_, WorkspaceHub>,
    keep: String,
    other: String,
) -> Result<Person, AppError> {
    Ok(people::merge(&hub.pool(LIBRARY_SLUG)?, &keep, &other).await?)
}
