use tauri::AppHandle;

use crate::kernel::hub::LIBRARY_SLUG;
use crate::error::AppError;
use crate::kernel::brand::tokens::{self, BrandPatch, BrandView};

#[tauri::command]
#[specta::specta]
pub async fn get_brand(app: AppHandle) -> Result<BrandView, AppError> {
    Ok(tokens::get(&app, LIBRARY_SLUG).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn update_brand(
    app: AppHandle,
    patch: BrandPatch,
) -> Result<BrandView, AppError> {
    Ok(tokens::update(&app, LIBRARY_SLUG, patch).await?)
}

/// A picked SVG/PNG becomes the logo (`on_dark`: the variant for dark backgrounds); `None` clears.
#[tauri::command]
#[specta::specta]
pub async fn set_brand_logo(
    app: AppHandle,
    path: Option<String>,
    on_dark: bool,
) -> Result<BrandView, AppError> {
    Ok(tokens::set_logo(&app, LIBRARY_SLUG, path.as_deref(), on_dark).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn reset_brand(app: AppHandle) -> Result<BrandView, AppError> {
    Ok(tokens::reset(&app, LIBRARY_SLUG).await?)
}

/// The English slogan in Vietnamese, by the Translation agent (the UI saves it).
#[tauri::command]
#[specta::specta]
pub async fn translate_slogan(
    app: AppHandle,
    text: String,
) -> Result<String, AppError> {
    Ok(crate::modules::brand::translate_slogan(&app, LIBRARY_SLUG, &text).await?)
}
