use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::modules::people::{self, Person, PersonInput};

#[tauri::command]
#[specta::specta]
pub async fn list_people(
    hub: State<'_, Hub>,
) -> Result<Vec<Person>, AppError> {
    Ok(people::list(&hub.pool()?).await?)
}

/// Adds (no id) or updates a remembered person.
#[tauri::command]
#[specta::specta]
pub async fn save_person(
    hub: State<'_, Hub>,
    person: PersonInput,
) -> Result<Person, AppError> {
    Ok(people::save(&hub.pool()?, person).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn delete_person(
    hub: State<'_, Hub>,
    id: String,
) -> Result<(), AppError> {
    Ok(people::delete(&hub.pool()?, &id).await?)
}

/// `other` becomes another spelling of `keep`.
#[tauri::command]
#[specta::specta]
pub async fn merge_people(
    hub: State<'_, Hub>,
    keep: String,
    other: String,
) -> Result<Person, AppError> {
    Ok(people::merge(&hub.pool()?, &keep, &other).await?)
}
