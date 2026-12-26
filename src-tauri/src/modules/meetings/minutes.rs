//! Meeting minutes files (D-099): the PDF printed from the minutes' print page, and the files
//! exported before it (Word documents and PDFs, D-024), still listed. Every one is a
//! `document_export` row; new files go to `library/exports/`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;

use crate::error::AppError;
use crate::kernel::export::pdf;
use crate::kernel::hub::{LIBRARY_SLUG, WorkspaceHub};
use crate::kernel::upgrade::library_dir;

#[derive(Debug, Clone, Serialize, Type, sqlx::FromRow)]
pub struct MinutesExport {
    pub id: String,
    pub meeting_id: String,
    /// A Word document exported before 0.13.0.
    pub docx_path: Option<String>,
    pub pdf_path: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

pub async fn list(pool: &SqlitePool, meeting_id: &str) -> Result<Vec<MinutesExport>> {
    Ok(sqlx::query_as(
        "SELECT id, meeting_id, docx_path, pdf_path, created_at, updated_at \
         FROM document_export WHERE meeting_id = ? ORDER BY created_at DESC",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?)
}

async fn get(pool: &SqlitePool, id: &str) -> Result<MinutesExport> {
    let found: Option<MinutesExport> = sqlx::query_as(
        "SELECT id, meeting_id, docx_path, pdf_path, created_at, updated_at \
         FROM document_export WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(found.ok_or_else(|| AppError::not_found(format!("No export '{id}'")))?)
}

/// The minutes as a PDF: `html` is the print page the window made from the canvas (its sheets);
/// saved as "<yyyy-mm-dd> <title>.pdf" (or `file_name`), never over an existing file.
pub async fn export_pdf(hub: &WorkspaceHub, meeting_id: &str, html: &str, file_name: Option<&str>) -> Result<MinutesExport> {
    let pool = hub.pool(LIBRARY_SLUG)?;
    let meeting = super::get(&pool, meeting_id).await?;
    let day = DateTime::parse_from_rfc3339(&meeting.held_on)
        .with_context(|| format!("reading the meeting time {}", meeting.held_on))?
        .with_timezone(&Local)
        .format("%Y-%m-%d");
    let exports = library_dir(hub.root()).join("exports");
    std::fs::create_dir_all(&exports).with_context(|| format!("creating {}", exports.display()))?;
    let stem = file_name
        .map(file_stem)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| file_stem(&format!("{day} {}", meeting.title)));
    let out = reserve_path(&exports, &stem)?;
    let work = exports.join(".print").join(super::new_id());
    let saved: Result<String> = async {
        pdf::print(html, &work, &out).await?;
        let id = super::new_id();
        sqlx::query("INSERT INTO document_export (id, meeting_id, pdf_path) VALUES (?, ?, ?)")
            .bind(&id)
            .bind(meeting_id)
            .bind(out.display().to_string())
            .execute(&pool)
            .await?;
        Ok(id)
    }
    .await;
    match saved {
        Ok(id) => get(&pool, &id).await,
        Err(err) => {
            let _ = std::fs::remove_file(&out); // the reserved name
            Err(err)
        }
    }
}

/// The newest PDF of a meeting's minutes, if it's newer than the minutes' last change.
pub async fn fresh_pdf(hub: &WorkspaceHub, meeting_id: &str) -> Result<Option<PathBuf>> {
    let pool = hub.pool(LIBRARY_SLUG)?;
    let newest: Option<(String,)> = sqlx::query_as(
        "SELECT e.id FROM document_export e WHERE e.meeting_id = ?1 AND e.pdf_path IS NOT NULL \
         AND e.created_at >= coalesce((SELECT updated_at FROM minutes WHERE meeting_id = ?1), '') \
         ORDER BY e.created_at DESC LIMIT 1",
    )
    .bind(meeting_id)
    .fetch_optional(&pool)
    .await?;
    match newest {
        Some((id,)) => Ok(file_path(hub, &id, MinutesFile::Pdf).await.ok()),
        None => Ok(None),
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum MinutesFile {
    Docx,
    Pdf,
}

/// Where an export's file is: it must still exist and be a .docx/.pdf inside the library's
/// exports folder or an old workspace's (a stored path is never trusted to point anywhere else).
async fn file_path(hub: &WorkspaceHub, export_id: &str, file: MinutesFile) -> Result<PathBuf> {
    let export = get(&hub.pool(LIBRARY_SLUG)?, export_id).await?;
    let (stored, extension) = match file {
        MinutesFile::Docx => (export.docx_path, "docx"),
        MinutesFile::Pdf => (export.pdf_path, "pdf"),
    };
    let library = library_dir(hub.root());
    // The library's exports, or an old workspace's (they never moved, plan v6).
    let exports: Vec<PathBuf> = std::iter::once(library.clone())
        .chain(crate::kernel::upgrade::legacy_beside(&library))
        .filter_map(|folder| folder.join("exports").canonicalize().ok())
        .collect();
    stored
        .and_then(|p| PathBuf::from(p).canonicalize().ok())
        .filter(|p| p.is_file() && exports.iter().any(|dir| p.starts_with(dir)) && p.extension().is_some_and(|e| e == extension))
        .ok_or_else(|| AppError::not_found("The file was moved or deleted — export it again").into())
}

/// Moves an export's files to the Trash and removes it from the list.
pub async fn delete_export(hub: &WorkspaceHub, export_id: &str) -> Result<()> {
    for file in [MinutesFile::Docx, MinutesFile::Pdf] {
        // Files already gone (or never made) are fine; only existing exports-folder files move.
        if let Ok(path) = file_path(hub, export_id, file).await {
            super::review::to_trash(path).await?;
        }
    }
    let done = sqlx::query("DELETE FROM document_export WHERE id = ?")
        .bind(export_id)
        .execute(&hub.pool(LIBRARY_SLUG)?)
        .await?;
    if done.rows_affected() == 0 {
        bail!(AppError::not_found(format!("No export '{export_id}'")));
    }
    Ok(())
}

/// Opens an export's file in its default app, or shows it in Finder.
pub async fn open_file(hub: &WorkspaceHub, export_id: &str, file: MinutesFile, reveal: bool) -> Result<()> {
    let path = file_path(hub, export_id, file).await?;
    if reveal {
        tauri_plugin_opener::reveal_item_in_dir(path)?;
    } else {
        tauri_plugin_opener::open_path(path, None::<&str>)?;
    }
    Ok(())
}

/// A safe file name: no path separators, colons or control characters, no typed extension, at
/// most 200 bytes (macOS allows 255; room for " 12.pdf").
fn file_stem(name: &str) -> String {
    let name = name.trim();
    let name = [".docx", ".pdf"].iter().find_map(|ext| name.strip_suffix(ext)).unwrap_or(name);
    let mut cleaned = String::new();
    for c in name.chars() {
        let c = if c.is_control() || matches!(c, '/' | '\\' | ':') { '-' } else { c };
        if cleaned.len() + c.len_utf8() > 200 {
            break;
        }
        cleaned.push(c);
    }
    cleaned.trim().trim_start_matches('.').trim().to_owned()
}

/// Claims `<stem>.pdf`, or `<stem> 2.pdf`, … by creating it empty, so two exports at once can't
/// pick the same name; never overwrites a file the user may have kept.
fn reserve_path(dir: &Path, stem: &str) -> Result<PathBuf> {
    for n in 1.. {
        let name = if n == 1 { format!("{stem}.pdf") } else { format!("{stem} {n}.pdf") };
        let path = dir.join(name);
        if path.with_extension("docx").exists() {
            continue;
        }
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err).with_context(|| format!("creating {}", path.display())),
        }
    }
    unreachable!("names run out after usize::MAX tries")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::meetings::minutes_doc::day_seq;

    #[test]
    fn file_names_are_safe_and_unique() {
        assert_eq!(
            file_stem("2026-10-24 Q3 review: Acme/VIFC\n"),
            "2026-10-24 Q3 review- Acme-VIFC"
        );
        assert_eq!(file_stem("../../x"), "-..-x");
        assert_eq!(file_stem("Biên bản.docx "), "Biên bản");
        assert!(file_stem(&"ệ".repeat(300)).len() <= 200);
        let dir = std::env::temp_dir().join(format!("newdawn-exp-{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(reserve_path(&dir, "M").unwrap(), dir.join("M.pdf"));
        std::fs::write(dir.join("M 2.docx"), "").unwrap();
        assert_eq!(reserve_path(&dir, "M").unwrap(), dir.join("M 3.pdf"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn numbers_meetings_within_the_local_day() {
        let root = std::env::temp_dir().join(format!("newdawn-min-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = WorkspaceHub::open(root.clone()).await.unwrap();
            hub.create_workspace("Test", "test").await.unwrap();
            let pool = hub.pool("test").unwrap();
            // 23 Oct 23:30, 24 Oct 08:00 and 24 Oct 14:00 in Vietnam (UTC+7).
            for (id, at) in [
                ("a", "2026-10-23T16:30:00.000Z"),
                ("b", "2026-10-24T01:00:00.000Z"),
                ("c", "2026-10-24T07:00:00.000Z"),
            ] {
                sqlx::query("INSERT INTO meeting (id, title, held_on) VALUES (?, 'm', ?)")
                    .bind(id)
                    .bind(at)
                    .execute(&pool)
                    .await
                    .unwrap();
            }
            let local = |at: &str| {
                DateTime::parse_from_rfc3339(at)
                    .unwrap()
                    .with_timezone(&chrono::FixedOffset::east_opt(7 * 3600).unwrap())
            };
            let seq = |id: &'static str, at: &'static str| day_seq(&pool, id, at, local(at));
            assert_eq!(seq("a", "2026-10-23T16:30:00.000Z").await.unwrap(), 1);
            assert_eq!(seq("b", "2026-10-24T01:00:00.000Z").await.unwrap(), 1);
            assert_eq!(seq("c", "2026-10-24T07:00:00.000Z").await.unwrap(), 2);
            hub.close_all().await;
        });
        std::fs::remove_dir_all(root).unwrap();
    }
}
