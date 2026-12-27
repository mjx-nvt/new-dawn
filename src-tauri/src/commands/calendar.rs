use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::calendar::{self, CalendarAccount, Calendars, UpcomingMeeting};
use crate::kernel::hub::Hub;

/// Settings → Accounts → Calendars (D-104).
#[tauri::command]
#[specta::specta]
pub async fn calendar_accounts(hub: State<'_, Hub>, calendars: State<'_, Calendars>) -> Result<Vec<CalendarAccount>, AppError> {
    Ok(calendar::list(&hub.pool()?, &calendars).await?)
}

/// Connects an account by its private calendar link, read once first.
#[tauri::command]
#[specta::specta]
pub async fn add_calendar(app: AppHandle, provider: String, email: String, link: String) -> Result<CalendarAccount, AppError> {
    Ok(calendar::add(&app, &provider, &email, &link).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn replace_calendar_link(app: AppHandle, id: String, link: String) -> Result<CalendarAccount, AppError> {
    Ok(calendar::replace_link(&app, &id, &link).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_calendar_entities(app: AppHandle, id: String, entity_ids: Vec<String>) -> Result<CalendarAccount, AppError> {
    Ok(calendar::set_entities(&app, &id, entity_ids).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn remove_calendar(app: AppHandle, id: String) -> Result<(), AppError> {
    Ok(calendar::remove(&app, &id).await?)
}

/// Meetings → Upcoming meetings, as last read.
#[tauri::command]
#[specta::specta]
pub async fn upcoming_meetings(hub: State<'_, Hub>, calendars: State<'_, Calendars>) -> Result<Vec<UpcomingMeeting>, AppError> {
    Ok(calendar::upcoming(&hub.pool()?, &calendars).await?)
}

/// Reads every calendar now (the window loading, Refresh).
#[tauri::command]
#[specta::specta]
pub async fn refresh_calendars(app: AppHandle) -> Result<(), AppError> {
    calendar::refresh(&app).await?;
    Ok(())
}
