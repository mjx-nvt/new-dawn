use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::brand::brands::{self, Brand, BrandEdit};
use crate::kernel::hub::Hub;
use crate::kernel::upgrade::library_dir;

/// The brands (D-098, D-103: one per entity), by name.
#[tauri::command]
#[specta::specta]
pub async fn list_brands(hub: State<'_, Hub>) -> Result<Vec<Brand>, AppError> {
    Ok(brands::list(&hub.pool()?, &library_dir(hub.root())).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn save_brand(hub: State<'_, Hub>, id: String, patch: BrandEdit) -> Result<Brand, AppError> {
    Ok(brands::update(&hub.pool()?, &library_dir(hub.root()), &id, patch).await?)
}

/// A logo file for the brand (None removes it); `white`: the white logo itself.
#[tauri::command]
#[specta::specta]
pub async fn pick_brand_logo(
    hub: State<'_, Hub>,
    id: String,
    path: Option<String>,
    white: bool,
) -> Result<Brand, AppError> {
    Ok(brands::set_logo(&hub.pool()?, &library_dir(hub.root()), &id, path.as_deref(), white).await?)
}

/// A font file kept with the brand for its headings or its body.
#[tauri::command]
#[specta::specta]
pub async fn pick_brand_font(hub: State<'_, Hub>, id: String, path: String, heading: bool) -> Result<Brand, AppError> {
    Ok(brands::set_font(&hub.pool()?, &library_dir(hub.root()), &id, &path, heading).await?)
}

/// The `@font-face` rules a document in this brand needs (absolute paths; the window turns them
/// into asset URLs).
#[tauri::command]
#[specta::specta]
pub async fn brand_font_css(app: AppHandle, hub: State<'_, Hub>, id: String) -> Result<String, AppError> {
    use tauri::Manager;
    let library = library_dir(hub.root());
    let brand = brands::get(&hub.pool()?, &library, &id).await?;
    let fonts = app
        .path()
        .resolve("fonts", tauri::path::BaseDirectory::Resource)
        .map_err(|e| AppError::from(anyhow::anyhow!(e)))?;
    Ok(brands::font_css(&fonts, &library, &brand))
}
