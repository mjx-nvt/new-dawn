use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::modules::cockpit::{self, Today};

/// What needs the owner today, in the library (D-057).
#[tauri::command]
#[specta::specta]
pub async fn cockpit_today(hub: State<'_, Hub>) -> Result<Today, AppError> {
    Ok(cockpit::today(&hub).await?)
}
