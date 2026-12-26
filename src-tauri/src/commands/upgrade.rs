use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::hub::WorkspaceHub;
use crate::kernel::upgrade::{self, UpgradeReport, UpgradeStatus};

/// Whether the library still has to be made from the workspaces (plan v6, D-100).
#[tauri::command]
#[specta::specta]
pub async fn upgrade_status(hub: State<'_, WorkspaceHub>) -> Result<UpgradeStatus, AppError> {
    Ok(upgrade::status(hub.root(), hub.registry()).await?)
}

/// Makes the library (`UpgradeProgress` tells each step), then opens it as a launch would.
#[tauri::command]
#[specta::specta]
pub async fn run_upgrade(app: AppHandle) -> Result<UpgradeReport, AppError> {
    Ok(crate::upgrade_and_open(&app).await?)
}

/// The report of the upgrade that made the library, if one did.
#[tauri::command]
#[specta::specta]
pub async fn upgrade_report(hub: State<'_, WorkspaceHub>) -> Result<Option<UpgradeReport>, AppError> {
    Ok(upgrade::report(hub.root()))
}
