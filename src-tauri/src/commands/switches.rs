use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::modules::switches::{self, Modules};

/// Which modules the library has on — Projects, CRM (D-059).
#[tauri::command]
#[specta::specta]
pub async fn get_modules(hub: State<'_, Hub>) -> Result<Modules, AppError> {
    Ok(switches::enabled(&hub.pool()?).await?)
}

/// Turns the library's modules on or off. Off hides the module and pauses its agents; its data
/// stays.
#[tauri::command]
#[specta::specta]
pub async fn set_modules(
    hub: State<'_, Hub>,
    modules: Modules,
) -> Result<Modules, AppError> {
    switches::set(&hub.pool()?, modules).await?;
    Ok(modules)
}
