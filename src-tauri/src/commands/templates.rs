use tauri::State;

use crate::error::AppError;
use crate::kernel::ai::whisper::Language;
use crate::kernel::hub::Hub;
use crate::modules::meetings::templates::{self, BuiltinTemplate, Template};
use crate::modules::meetings::types::{self, MeetingTypeView};

/// The meeting types, the default first (a first one is made if there are none).
#[tauri::command]
#[specta::specta]
pub async fn list_meeting_type_templates(hub: State<'_, Hub>) -> Result<Vec<MeetingTypeView>, AppError> {
    Ok(types::list(&hub.pool()?).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn create_meeting_type(hub: State<'_, Hub>, name: String, language: Language) -> Result<Vec<MeetingTypeView>, AppError> {
    Ok(types::create(&hub.pool()?, &name, language).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn update_meeting_type(hub: State<'_, Hub>, id: String, name: String, language: Language) -> Result<Vec<MeetingTypeView>, AppError> {
    Ok(types::update(&hub.pool()?, &id, &name, language).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_default_meeting_type(hub: State<'_, Hub>, id: String) -> Result<Vec<MeetingTypeView>, AppError> {
    Ok(types::set_default(&hub.pool()?, &id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn delete_meeting_type(hub: State<'_, Hub>, id: String) -> Result<Vec<MeetingTypeView>, AppError> {
    Ok(types::delete(&hub.pool()?, &id).await?)
}

/// The built-in summary templates (0.13.4, D-106).
#[tauri::command]
#[specta::specta]
pub fn list_summary_templates() -> Result<Vec<BuiltinTemplate>, AppError> {
    Ok(templates::builtins())
}

/// A meeting type's template: its summary's and minutes' sections.
#[tauri::command]
#[specta::specta]
pub async fn set_meeting_type_template(hub: State<'_, Hub>, id: String, template: Template) -> Result<Vec<MeetingTypeView>, AppError> {
    let pool = hub.pool()?;
    templates::set(&pool, &id, template).await?;
    Ok(types::list(&pool).await?)
}

/// Section titles in Vietnamese, by the translator on this Mac.
#[tauri::command]
#[specta::specta]
pub async fn translate_template_titles(hub: State<'_, Hub>, titles: Vec<String>) -> Result<Vec<String>, AppError> {
    Ok(templates::translate_titles(&hub.pool()?, &titles).await?)
}
