//! Tags (plan v6, D-097): what a meeting or a project is about — a name, a colour from the tag
//! palette, a brand (required: the minutes' brand), and the meeting type a new meeting with it
//! starts as. A meeting has one tag or none. Tags replace workspaces: they filter, they don't fence.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;

use crate::error::AppError;

/// The tag palette (`--tag-1` … `--tag-8` in tokens.css).
pub const COLORS: [&str; 8] = ["tag-1", "tag-2", "tag-3", "tag-4", "tag-5", "tag-6", "tag-7", "tag-8"];

#[derive(Debug, Clone, Serialize, Type, sqlx::FromRow)]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub color: String,
    pub brand_id: String,
    pub brand_name: String,
    pub meeting_type_id: Option<String>,
    pub archived: bool,
    /// Meetings with this tag.
    pub meetings: u32,
}

#[derive(Debug, Deserialize, Type)]
pub struct TagInput {
    pub name: String,
    /// A palette token; the next unused one when empty.
    pub color: String,
    /// The default brand when None.
    pub brand_id: Option<String>,
    pub meeting_type_id: Option<String>,
}

#[derive(Debug, Deserialize, Type)]
pub struct TagPatch {
    pub name: Option<String>,
    pub color: Option<String>,
    pub brand_id: Option<String>,
    /// Some("") clears it.
    pub meeting_type_id: Option<String>,
    pub archived: Option<bool>,
}

fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::anyhow!(AppError::invalid(message))
}

const SELECT: &str = "SELECT t.id, t.name, t.color, t.brand_id, b.name AS brand_name, t.meeting_type_id, \
     t.archived, (SELECT COUNT(*) FROM meeting m WHERE m.tag_id = t.id) AS meetings \
     FROM tag t JOIN brand b ON b.id = t.brand_id";

/// Every tag, active ones first (by name), archived ones after when asked for.
pub async fn list(pool: &SqlitePool, archived: bool) -> Result<Vec<Tag>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE ? OR t.archived = 0 ORDER BY t.archived, t.name COLLATE NOCASE"
    )))
    .bind(archived)
    .fetch_all(pool)
    .await?)
}

pub async fn get(pool: &SqlitePool, id: &str) -> Result<Tag> {
    let tag: Option<Tag> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} WHERE t.id = ?")))
        .bind(id)
        .fetch_optional(pool)
        .await?;
    tag.ok_or_else(|| anyhow::anyhow!(AppError::not_found("No such tag")))
}

fn clean_name(name: &str) -> Result<String> {
    let name = crate::modules::people::clean(name, 60);
    if name.is_empty() {
        bail!(invalid("Give the tag a name"));
    }
    Ok(name)
}

fn check_color(color: &str) -> Result<()> {
    if !COLORS.contains(&color) {
        bail!(invalid("Pick one of the tag colours"));
    }
    Ok(())
}

async fn default_brand(pool: &SqlitePool) -> Result<String> {
    let brand: Option<(String,)> = sqlx::query_as("SELECT id FROM brand ORDER BY is_default DESC, name LIMIT 1")
        .fetch_optional(pool)
        .await?;
    brand.map(|(id,)| id).ok_or_else(|| invalid("Make a brand first"))
}

/// A friendly word for the one-name-per-active-tag rule.
fn named_twice(err: sqlx::Error, name: &str) -> anyhow::Error {
    match &err {
        sqlx::Error::Database(db) if db.message().contains("UNIQUE") => {
            invalid(format!("A tag named “{name}” exists already"))
        }
        _ => err.into(),
    }
}

pub async fn create(pool: &SqlitePool, input: TagInput) -> Result<Tag> {
    let name = clean_name(&input.name)?;
    let color = if input.color.is_empty() {
        // The next colour not yet used, else the first.
        let used: Vec<(String,)> = sqlx::query_as("SELECT color FROM tag WHERE archived = 0").fetch_all(pool).await?;
        COLORS.iter().find(|c| !used.iter().any(|(u,)| u == *c)).unwrap_or(&COLORS[0]).to_string()
    } else {
        check_color(&input.color)?;
        input.color
    };
    let brand = match input.brand_id {
        Some(id) => id,
        None => default_brand(pool).await?,
    };
    let id = uuid::Uuid::now_v7().to_string();
    sqlx::query("INSERT INTO tag (id, name, color, brand_id, meeting_type_id) VALUES (?, ?, ?, ?, ?)")
        .bind(&id)
        .bind(&name)
        .bind(&color)
        .bind(&brand)
        .bind(input.meeting_type_id.filter(|t| !t.is_empty()))
        .execute(pool)
        .await
        .map_err(|e| named_twice(e, &name))?;
    get(pool, &id).await
}

pub async fn update(pool: &SqlitePool, id: &str, patch: TagPatch) -> Result<Tag> {
    let tag = get(pool, id).await?;
    let name = match patch.name {
        Some(name) => clean_name(&name)?,
        None => tag.name,
    };
    let color = patch.color.unwrap_or(tag.color);
    check_color(&color)?;
    let meeting_type = match patch.meeting_type_id {
        Some(t) if t.is_empty() => None,
        Some(t) => Some(t),
        None => tag.meeting_type_id,
    };
    sqlx::query(
        "UPDATE tag SET name = ?, color = ?, brand_id = ?, meeting_type_id = ?, archived = ?, \
         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
    )
    .bind(&name)
    .bind(&color)
    .bind(patch.brand_id.unwrap_or(tag.brand_id))
    .bind(meeting_type)
    .bind(patch.archived.unwrap_or(tag.archived))
    .bind(id)
    .execute(pool)
    .await
    .map_err(|e| named_twice(e, &name))?;
    crate::modules::people::refresh_tags(pool).await?;
    get(pool, id).await
}

/// `from`'s meetings, projects, tasks and people's origins become `into`'s; `from` is archived.
pub async fn merge(pool: &SqlitePool, from: &str, into: &str) -> Result<Tag> {
    if from == into {
        bail!(invalid("Pick another tag to merge into"));
    }
    get(pool, from).await?;
    get(pool, into).await?;
    let mut tx = pool.begin().await?;
    for table in ["meeting", "project", "task"] {
        sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE {table} SET tag_id = ?1 WHERE tag_id = ?2")))
            .bind(into)
            .bind(from)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE OR IGNORE person_origin SET tag_id = ?1 WHERE tag_id = ?2")
        .bind(into)
        .bind(from)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM person_origin WHERE tag_id = ?").bind(from).execute(&mut *tx).await?;
    sqlx::query("UPDATE tag SET archived = 1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(from)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    crate::modules::people::refresh_tags(pool).await?;
    get(pool, into).await
}

/// A meeting's tag (None: no tag).
pub async fn set_meeting(pool: &SqlitePool, meeting_id: &str, tag_id: Option<&str>) -> Result<()> {
    if let Some(tag) = tag_id {
        get(pool, tag).await?;
    }
    let done = sqlx::query(
        "UPDATE meeting SET tag_id = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
    )
    .bind(tag_id)
    .bind(meeting_id)
    .execute(pool)
    .await?;
    if done.rows_affected() == 0 {
        bail!(AppError::not_found("No such meeting"));
    }
    crate::modules::people::refresh_tags(pool).await
}

/// A project's tag (its PM side too: a PM project is its project).
pub async fn set_project(pool: &SqlitePool, project_id: &str, tag_id: Option<&str>) -> Result<()> {
    if let Some(tag) = tag_id {
        get(pool, tag).await?;
    }
    sqlx::query("UPDATE project SET tag_id = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(tag_id)
        .bind(project_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// The name a meeting goes by in a subject line: its tag's, else the default brand's organisation.
pub async fn label(pool: &SqlitePool, meeting_id: &str) -> Result<String> {
    let (label,): (String,) = sqlx::query_as(
        "SELECT coalesce((SELECT t.name FROM meeting m JOIN tag t ON t.id = m.tag_id WHERE m.id = ?), \
         (SELECT coalesce(nullif(organisation, ''), name) FROM brand ORDER BY is_default DESC, name LIMIT 1), '')",
    )
    .bind(meeting_id)
    .fetch_one(pool)
    .await?;
    Ok(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::hub::WorkspaceHub;

    #[test]
    fn tags_name_colour_brand_and_merge() {
        let root = std::env::temp_dir().join(format!("newdawn-tags-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = WorkspaceHub::open(root.clone()).await.unwrap();
            hub.create_workspace("", "").await.unwrap();
            let pool = hub.pool("").unwrap();
            let input = |name: &str| TagInput { name: name.into(), color: String::new(), brand_id: None, meeting_type_id: None };
            let vifc = create(&pool, input("VIFC")).await.unwrap();
            let smifc = create(&pool, input(" SMIFC ")).await.unwrap();
            assert_eq!((vifc.color.as_str(), smifc.color.as_str()), ("tag-1", "tag-2"), "the next free colour");
            assert_eq!(smifc.name, "SMIFC");
            assert_eq!(vifc.brand_name, "Default", "the default brand");
            assert!(create(&pool, input("vifc")).await.is_err(), "one name per active tag");

            sqlx::query("INSERT INTO meeting (id, title, held_on) VALUES ('m1', 'Weekly', '2026-12-01T00:00:00Z')")
                .execute(&pool)
                .await
                .unwrap();
            set_meeting(&pool, "m1", Some(&smifc.id)).await.unwrap();
            assert_eq!(get(&pool, &smifc.id).await.unwrap().meetings, 1);
            assert!(set_meeting(&pool, "nope", Some(&smifc.id)).await.is_err());

            let into = merge(&pool, &smifc.id, &vifc.id).await.unwrap();
            assert_eq!(into.meetings, 1, "the meeting moved");
            assert!(get(&pool, &smifc.id).await.unwrap().archived, "the merged tag is archived");
            assert_eq!(list(&pool, false).await.unwrap().len(), 1);
            assert_eq!(list(&pool, true).await.unwrap().len(), 2);

            let renamed = update(
                &pool,
                &vifc.id,
                TagPatch { name: Some("VIFC Hub".into()), color: Some("tag-5".into()), brand_id: None, meeting_type_id: None, archived: None },
            )
            .await
            .unwrap();
            assert_eq!((renamed.name.as_str(), renamed.color.as_str()), ("VIFC Hub", "tag-5"));
            assert!(
                update(&pool, &vifc.id, TagPatch { name: None, color: Some("red".into()), brand_id: None, meeting_type_id: None, archived: None })
                    .await
                    .is_err()
            );
            hub.close_all().await;
        });
        let _ = std::fs::remove_dir_all(root);
    }
}
