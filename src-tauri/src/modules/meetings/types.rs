//! Meeting types (D-028): a name, the language its meetings are in, and the one new meetings start
//! with. Their Word templates went with DOCX (D-099): the minutes are a document in a brand now. A
//! library without types gets "Weekly meeting" on first use.

use anyhow::{Result, bail};
use serde::Serialize;
use specta::Type;
use sqlx::SqlitePool;

use crate::error::AppError;
use super::templates::{self, Template};
use crate::kernel::ai::whisper::Language;

const FIRST_TYPE: &str = "Weekly meeting";

#[derive(Debug, Clone, Serialize, Type)]
pub struct MeetingTypeView {
    pub id: String,
    pub name: String,
    pub language: Language,
    pub is_default: bool,
    /// What its summary and minutes hold (0.13.4, D-106).
    pub template: Template,
}

/// A library without types gets "Weekly meeting" (the default).
async fn ensure(pool: &SqlitePool) -> Result<()> {
    sqlx::query(
        "INSERT INTO meeting_type (id, name, language, is_default) \
         SELECT ?, ?, 'auto', 1 WHERE NOT EXISTS (SELECT 1 FROM meeting_type)",
    )
    .bind(super::new_id())
    .bind(FIRST_TYPE)
    .execute(pool)
    .await?;
    Ok(())
}

/// The types for pickers (default first).
pub async fn summaries(pool: &SqlitePool) -> Result<Vec<super::MeetingTypeSummary>> {
    ensure(pool).await?;
    super::meeting_types(pool).await
}

/// The types (default first).
pub async fn list(pool: &SqlitePool) -> Result<Vec<MeetingTypeView>> {
    ensure(pool).await?;
    let rows: Vec<(String, String, Language, bool, String)> =
        sqlx::query_as("SELECT id, name, language, is_default, summary_structure_json FROM meeting_type ORDER BY is_default DESC, name COLLATE NOCASE")
            .fetch_all(pool)
            .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, language, is_default, json)| MeetingTypeView { id, name, language, is_default, template: templates::parse(&json) })
        .collect())
}

fn clean_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        bail!(AppError::invalid("A meeting type needs a name of 1–100 characters"));
    }
    Ok(name)
}

async fn exists(pool: &SqlitePool, id: &str) -> Result<bool> {
    let (is_default,): (bool,) = sqlx::query_as("SELECT is_default FROM meeting_type WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::not_found("No such meeting type"))?;
    Ok(is_default)
}

/// A new type; the first one is the default.
pub async fn create(pool: &SqlitePool, name: &str, language: Language) -> Result<Vec<MeetingTypeView>> {
    let name = clean_name(name)?;
    sqlx::query(
        "INSERT INTO meeting_type (id, name, language, is_default) \
         VALUES (?, ?, ?, NOT EXISTS (SELECT 1 FROM meeting_type))",
    )
    .bind(super::new_id())
    .bind(name)
    .bind(language)
    .execute(pool)
    .await?;
    list(pool).await
}

pub async fn update(pool: &SqlitePool, id: &str, name: &str, language: Language) -> Result<Vec<MeetingTypeView>> {
    let name = clean_name(name)?;
    exists(pool, id).await?;
    sqlx::query("UPDATE meeting_type SET name = ?, language = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(name)
        .bind(language)
        .bind(id)
        .execute(pool)
        .await?;
    list(pool).await
}

/// New meetings start with this type.
pub async fn set_default(pool: &SqlitePool, id: &str) -> Result<Vec<MeetingTypeView>> {
    exists(pool, id).await?;
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE meeting_type SET is_default = 0 WHERE is_default = 1").execute(&mut *tx).await?;
    sqlx::query("UPDATE meeting_type SET is_default = 1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    list(pool).await
}

/// Its meetings keep everything but lose the type; deleting the default makes the first remaining
/// type the default. The last type stays.
pub async fn delete(pool: &SqlitePool, id: &str) -> Result<Vec<MeetingTypeView>> {
    let was_default = exists(pool, id).await?;
    let (count,): (i64,) = sqlx::query_as("SELECT count(*) FROM meeting_type").fetch_one(pool).await?;
    if count <= 1 {
        bail!(AppError::invalid("Keep at least one meeting type — rename this one instead"));
    }
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM meeting_type WHERE id = ?").bind(id).execute(&mut *tx).await?;
    if was_default {
        sqlx::query("UPDATE meeting_type SET is_default = 1 WHERE id = (SELECT id FROM meeting_type ORDER BY name COLLATE NOCASE LIMIT 1)")
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    list(pool).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::hub::Hub;

    #[test]
    fn types_have_one_default_and_never_none() {
        let root = std::env::temp_dir().join(format!("newdawn-types-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = Hub::open(root.clone()).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            sqlx::query("DELETE FROM meeting_type").execute(&pool).await.unwrap();
            let first = list(&pool).await.unwrap();
            assert_eq!((first.len(), first[0].name.as_str(), first[0].is_default), (1, FIRST_TYPE, true));
            let two = create(&pool, " Board ", Language::Vi).await.unwrap();
            let board = two.iter().find(|t| t.name == "Board").unwrap().clone();
            assert!(!board.is_default);
            let now = set_default(&pool, &board.id).await.unwrap();
            assert_eq!(now.iter().filter(|t| t.is_default).count(), 1);
            assert!(now[0].is_default && now[0].id == board.id, "the default first");
            let left = delete(&pool, &board.id).await.unwrap();
            assert!(left.len() == 1 && left[0].is_default, "the default moves on");
            assert!(delete(&pool, &left[0].id).await.is_err(), "the last one stays");
            assert!(create(&pool, "  ", Language::En).await.is_err());
        });
        std::fs::remove_dir_all(root).ok();
    }
}
