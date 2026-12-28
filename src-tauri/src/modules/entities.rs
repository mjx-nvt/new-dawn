//! Entities (plan v6, D-097; D-103): what a meeting or a project is about — a name, a colour from the
//! entity palette, the meeting type a new meeting with it starts as, and its own brand (made with
//! it, empty until the owner fills it in: `kernel::brand::brands`). One entity can be the Default:
//! its brand styles meetings with no entity. A meeting has one entity or none. Entities replace
//! workspaces: they filter, they don't fence.

use std::path::Path;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;

use crate::error::AppError;
use crate::kernel::brand::brands::{self, BrandTokens};

/// The entity palette (`--entity-1` … `--entity-8` in tokens.css).
pub const COLORS: [&str; 8] = ["entity-1", "entity-2", "entity-3", "entity-4", "entity-5", "entity-6", "entity-7", "entity-8"];

#[derive(Debug, Clone, Serialize, Type, sqlx::FromRow)]
pub struct Entity {
    pub id: String,
    pub name: String,
    pub color: String,
    /// Its own brand.
    pub brand_id: String,
    pub meeting_type_id: Option<String>,
    pub archived: bool,
    /// Styles meetings with no entity and gives the owner's title outside a meeting; one at most.
    pub is_default: bool,
    /// Meetings with this entity.
    pub meetings: u32,
}

#[derive(Debug, Deserialize, Type)]
pub struct EntityInput {
    pub name: String,
    /// A palette token; the next unused one when empty.
    pub color: String,
    pub meeting_type_id: Option<String>,
}

#[derive(Debug, Deserialize, Type)]
pub struct EntityPatch {
    pub name: Option<String>,
    pub color: Option<String>,
    /// Some("") clears it.
    pub meeting_type_id: Option<String>,
    /// Archiving the Default leaves no Default.
    pub archived: Option<bool>,
    /// Some(true) makes it the Default (the old one stops being it).
    pub is_default: Option<bool>,
}

fn invalid(message: impl Into<String>) -> anyhow::Error {
    anyhow::anyhow!(AppError::invalid(message))
}

const SELECT: &str = "SELECT e.id, e.name, e.color, e.brand_id, e.meeting_type_id, e.archived, e.is_default, \
     (SELECT COUNT(*) FROM meeting m WHERE m.entity_id = e.id) AS meetings FROM entity e";

/// Every entity, active ones first (by name), archived ones after when asked for.
pub async fn list(pool: &SqlitePool, archived: bool) -> Result<Vec<Entity>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE ? OR e.archived = 0 ORDER BY e.archived, e.name COLLATE NOCASE"
    )))
    .bind(archived)
    .fetch_all(pool)
    .await?)
}

pub async fn get(pool: &SqlitePool, id: &str) -> Result<Entity> {
    let entity: Option<Entity> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} WHERE e.id = ?")))
        .bind(id)
        .fetch_optional(pool)
        .await?;
    entity.ok_or_else(|| anyhow::anyhow!(AppError::not_found("No such entity")))
}

fn clean_name(name: &str) -> Result<String> {
    let name = crate::modules::people::clean(name, 60);
    if name.is_empty() {
        bail!(invalid("Give the entity a name"));
    }
    Ok(name)
}

fn check_color(color: &str) -> Result<()> {
    if !COLORS.contains(&color) {
        bail!(invalid("Pick one of the entity colours"));
    }
    Ok(())
}

/// A friendly word for the one-name-per-active-entity rule.
fn named_twice(err: sqlx::Error, name: &str) -> anyhow::Error {
    match &err {
        sqlx::Error::Database(db) if db.message().contains("UNIQUE") => {
            invalid(format!("An entity named “{name}” exists already"))
        }
        _ => err.into(),
    }
}

pub async fn create(pool: &SqlitePool, input: EntityInput) -> Result<Entity> {
    let name = clean_name(&input.name)?;
    let color = if input.color.is_empty() {
        // The next colour not yet used, else the first.
        let used: Vec<(String,)> = sqlx::query_as("SELECT color FROM entity WHERE archived = 0").fetch_all(pool).await?;
        COLORS.iter().find(|c| !used.iter().any(|(u,)| u == *c)).unwrap_or(&COLORS[0]).to_string()
    } else {
        check_color(&input.color)?;
        input.color
    };
    let (id, brand) = (uuid::Uuid::now_v7().to_string(), uuid::Uuid::now_v7().to_string());
    let mut tx = pool.begin().await?;
    // Its own brand, plain until filled in (D-103).
    sqlx::query("INSERT INTO brand (id, name, tokens_json) VALUES (?, ?, ?)")
        .bind(&brand)
        .bind(&name)
        .bind(serde_json::to_string(&BrandTokens::default())?)
        .execute(&mut *tx)
        .await?;
    // The first entity (or the first since the Default was archived) is the Default.
    sqlx::query(
        "INSERT INTO entity (id, name, color, brand_id, meeting_type_id, is_default) \
         VALUES (?, ?, ?, ?, ?, NOT EXISTS (SELECT 1 FROM entity WHERE is_default = 1))",
    )
    .bind(&id)
    .bind(&name)
    .bind(&color)
    .bind(&brand)
    .bind(input.meeting_type_id.filter(|t| !t.is_empty()))
    .execute(&mut *tx)
    .await
    .map_err(|e| named_twice(e, &name))?;
    tx.commit().await?;
    get(pool, &id).await
}

pub async fn update(pool: &SqlitePool, id: &str, patch: EntityPatch) -> Result<Entity> {
    let entity = get(pool, id).await?;
    let name = match patch.name {
        Some(name) => clean_name(&name)?,
        None => entity.name,
    };
    let color = patch.color.unwrap_or(entity.color);
    check_color(&color)?;
    let meeting_type = match patch.meeting_type_id {
        Some(t) if t.is_empty() => None,
        Some(t) => Some(t),
        None => entity.meeting_type_id,
    };
    let archived = patch.archived.unwrap_or(entity.archived);
    let is_default = !archived && patch.is_default.unwrap_or(entity.is_default);
    let mut tx = pool.begin().await?;
    if is_default && !entity.is_default {
        // The old Default first: the one-default index is checked row by row.
        sqlx::query("UPDATE entity SET is_default = 0 WHERE is_default = 1").execute(&mut *tx).await?;
    }
    sqlx::query(
        "UPDATE entity SET name = ?, color = ?, meeting_type_id = ?, archived = ?, is_default = ?, \
         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
    )
    .bind(&name)
    .bind(&color)
    .bind(meeting_type)
    .bind(archived)
    .bind(is_default)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(|e| named_twice(e, &name))?;
    // Its brand goes by its name.
    sqlx::query("UPDATE brand SET name = ? WHERE id = ?").bind(&name).bind(&entity.brand_id).execute(&mut *tx).await?;
    tx.commit().await?;
    crate::modules::people::refresh_entities(pool).await?;
    get(pool, id).await
}

/// `from`'s meetings, projects, tasks and people's origins become `into`'s; `from` is archived.
pub async fn merge(pool: &SqlitePool, from: &str, into: &str) -> Result<Entity> {
    if from == into {
        bail!(invalid("Pick another entity to merge into"));
    }
    let gone = get(pool, from).await?;
    if get(pool, into).await?.archived {
        bail!(invalid("Unarchive that entity first, or merge into another"));
    }
    let mut tx = pool.begin().await?;
    if gone.is_default {
        // The Default passes to what it merged into.
        sqlx::query("UPDATE entity SET is_default = 0 WHERE id = ?").bind(from).execute(&mut *tx).await?;
        sqlx::query("UPDATE entity SET is_default = 1 WHERE id = ?").bind(into).execute(&mut *tx).await?;
    }
    for table in ["meeting", "project", "task"] {
        sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE {table} SET entity_id = ?1 WHERE entity_id = ?2")))
            .bind(into)
            .bind(from)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE OR IGNORE person_origin SET entity_id = ?1 WHERE entity_id = ?2")
        .bind(into)
        .bind(from)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM person_origin WHERE entity_id = ?").bind(from).execute(&mut *tx).await?;
    // Saved views' Entity filters name the merged one: they name the kept one, once.
    sqlx::query(
        "UPDATE pm_view SET rules_json = (SELECT json_group_array(json(CASE WHEN json_extract(r.value, '$.field') = 'entity' \
             THEN json_set(r.value, '$.values', json((SELECT json_group_array(DISTINCT CASE WHEN v.value = ?2 THEN ?1 ELSE v.value END) FROM json_each(r.value, '$.values') AS v))) \
             ELSE r.value END)) FROM json_each(pm_view.rules_json) AS r) \
         WHERE EXISTS (SELECT 1 FROM json_each(pm_view.rules_json) AS r, json_each(r.value, '$.values') AS v WHERE json_extract(r.value, '$.field') = 'entity' AND v.value = ?2)",
    )
    .bind(into)
    .bind(from)
    .execute(&mut *tx)
    .await?;
    // Calendar accounts that allow the merged one allow the kept one (D-104).
    sqlx::query(
        "UPDATE calendar_account SET entity_ids = (SELECT json_group_array(DISTINCT CASE WHEN value = ?2 THEN ?1 ELSE value END) FROM json_each(calendar_account.entity_ids)), \
         updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') \
         WHERE EXISTS (SELECT 1 FROM json_each(calendar_account.entity_ids) WHERE value = ?2)",
    )
    .bind(into)
    .bind(from)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE entity SET archived = 1, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(from)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    crate::modules::people::refresh_entities(pool).await?;
    get(pool, into).await
}

/// A meeting's entity (None: no entity).
pub async fn set_meeting(pool: &SqlitePool, meeting_id: &str, entity_id: Option<&str>) -> Result<()> {
    if let Some(entity) = entity_id {
        get(pool, entity).await?;
    }
    let done = sqlx::query(
        "UPDATE meeting SET entity_id = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?",
    )
    .bind(entity_id)
    .bind(meeting_id)
    .execute(pool)
    .await?;
    if done.rows_affected() == 0 {
        bail!(AppError::not_found("No such meeting"));
    }
    crate::modules::people::refresh_entities(pool).await
}

/// A project's entity (its PM side too: a PM project is its project).
pub async fn set_project(pool: &SqlitePool, project_id: &str, entity_id: Option<&str>) -> Result<()> {
    if let Some(entity) = entity_id {
        get(pool, entity).await?;
    }
    let done = sqlx::query("UPDATE project SET entity_id = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(entity_id)
        .bind(project_id)
        .execute(pool)
        .await?;
    if done.rows_affected() == 0 {
        bail!(AppError::not_found("No such project"));
    }
    Ok(())
}

/// `to` takes `from`'s brand: its look, organisation and files ("Copy brand from…").
pub async fn copy_brand(pool: &SqlitePool, library: &Path, from: &str, to: &str) -> Result<Entity> {
    let (source, target) = (get(pool, from).await?, get(pool, to).await?);
    if from == to {
        bail!(invalid("Pick another entity to copy from"));
    }
    brands::copy_look(pool, library, &source.brand_id, &target.brand_id).await?;
    get(pool, to).await
}

/// Once, at open (D-103): every entity owns its own brand. A brand several entities share is
/// copied (files too) for all but the oldest; a brand no entity uses becomes an entity of its own,
/// unless it was never filled in (a new library's empty "Default"), which goes. Runs every open;
/// does nothing once sorted.
pub async fn own_brands(pool: &SqlitePool, library: &Path) -> Result<()> {
    let shared: Vec<(String, String)> = sqlx::query_as(
        "SELECT e.id, e.brand_id FROM entity e WHERE EXISTS \
         (SELECT 1 FROM entity o WHERE o.brand_id = e.brand_id AND (o.created_at, o.id) < (e.created_at, e.id)) \
         ORDER BY e.created_at, e.id",
    )
    .fetch_all(pool)
    .await?;
    for (entity, brand) in shared {
        // The files first, then both rows at once: a failed copy leaves no brand without its entity.
        let copy = uuid::Uuid::now_v7().to_string();
        let (dir, target) = (brands::folder(library, &brand), brands::folder(library, &copy));
        if dir.is_dir()
            && let Err(err) = crate::kernel::hub::copy_dir(&dir, &target)
        {
            let _ = std::fs::remove_dir_all(&target);
            return Err(err);
        }
        let mut tx = pool.begin().await?;
        sqlx::query(
            "INSERT INTO brand (id, name, organisation, tokens_json) \
             SELECT ?, (SELECT name FROM entity WHERE id = ?), organisation, tokens_json FROM brand WHERE id = ?",
        )
        .bind(&copy)
        .bind(&entity)
        .bind(&brand)
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE entity SET brand_id = ? WHERE id = ?").bind(&copy).bind(&entity).execute(&mut *tx).await?;
        tx.commit().await?;
    }
    let unused: Vec<(String, String, String, String, bool)> = sqlx::query_as(
        "SELECT id, name, organisation, tokens_json, is_default FROM brand b \
         WHERE NOT EXISTS (SELECT 1 FROM entity e WHERE e.brand_id = b.id) ORDER BY is_default DESC, created_at",
    )
    .fetch_all(pool)
    .await?;
    for (brand, name, organisation, tokens, was_default) in unused {
        let look: BrandTokens = serde_json::from_str(&tokens).unwrap_or_default();
        let dir = brands::folder(library, &brand);
        let files = std::fs::read_dir(&dir).map(|d| d.count() > 0).unwrap_or(false);
        let plain = BrandTokens { signature_title: String::new(), ..look.clone() } == BrandTokens::default();
        // Only a title in it (0.13.0's empty "Default"): the title goes to the Default entity's
        // brand when that has none; with no Default entity to take it, the brand is kept.
        let default_brand: Option<(String,)> = sqlx::query_as("SELECT brand_id FROM entity WHERE is_default = 1").fetch_optional(pool).await?;
        if plain && !files && (organisation.is_empty() || organisation == name) && (look.signature_title.is_empty() || default_brand.is_some()) {
            if let (Some((to,)), false) = (&default_brand, look.signature_title.is_empty()) {
                sqlx::query("UPDATE brand SET tokens_json = json_set(tokens_json, '$.signature_title', ?) WHERE id = ? AND coalesce(json_extract(tokens_json, '$.signature_title'), '') = ''")
                    .bind(&look.signature_title)
                    .bind(to)
                    .execute(pool)
                    .await?;
            }
            // Nothing else in it to keep (minutes that named it fall back to their meeting's).
            sqlx::query("DELETE FROM brand WHERE id = ?").bind(&brand).execute(pool).await?;
            continue;
        }
        // Named as it prints; a free name if an active entity has it already.
        let base = if organisation.trim().is_empty() { name } else { organisation };
        // As the unique index compares names (NOCASE).
        let mut entity_name = base.clone();
        for n in 2.. {
            let taken: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM entity WHERE archived = 0 AND name = ? COLLATE NOCASE").bind(&entity_name).fetch_optional(pool).await?;
            if taken.is_none() {
                break;
            }
            entity_name = format!("{base} {n}");
        }
        let used: Vec<(String,)> = sqlx::query_as("SELECT color FROM entity WHERE archived = 0").fetch_all(pool).await?;
        let color = COLORS.iter().find(|c| !used.iter().any(|(u,)| u == *c)).unwrap_or(&COLORS[0]);
        sqlx::query(
            "INSERT INTO entity (id, name, color, brand_id, is_default) \
             VALUES (?, ?, ?, ?, ? AND NOT EXISTS (SELECT 1 FROM entity WHERE is_default = 1))",
        )
        .bind(uuid::Uuid::now_v7().to_string())
        .bind(&entity_name)
        .bind(color)
        .bind(&brand)
        .bind(was_default)
        .execute(pool)
        .await?;
        sqlx::query("UPDATE brand SET name = ? WHERE id = ?").bind(&entity_name).bind(&brand).execute(pool).await?;
    }
    Ok(())
}

/// The name a meeting goes by in a subject line: its entity's, else the Default entity's organisation.
pub async fn label(pool: &SqlitePool, meeting_id: &str) -> Result<String> {
    let (label,): (String,) = sqlx::query_as(
        "SELECT coalesce((SELECT e.name FROM meeting m JOIN entity e ON e.id = m.entity_id WHERE m.id = ?), \
         (SELECT coalesce(nullif(b.organisation, ''), b.name) FROM entity e JOIN brand b ON b.id = e.brand_id \
          WHERE e.is_default = 1), '')",
    )
    .bind(meeting_id)
    .fetch_one(pool)
    .await?;
    Ok(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::hub::Hub;

    fn input(name: &str) -> EntityInput {
        EntityInput { name: name.into(), color: String::new(), meeting_type_id: None }
    }

    fn patch() -> EntityPatch {
        EntityPatch { name: None, color: None, meeting_type_id: None, archived: None, is_default: None }
    }

    #[test]
    fn entities_name_colour_default_and_merge() {
        let root = std::env::temp_dir().join(format!("newdawn-entities-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = Hub::open(root.clone()).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            let contoso = create(&pool, input("Contoso")).await.unwrap();
            let fabrikam = create(&pool, input(" Fabrikam ")).await.unwrap();
            assert_eq!((contoso.color.as_str(), fabrikam.color.as_str()), ("entity-1", "entity-2"), "the next free colour");
            assert_eq!(fabrikam.name, "Fabrikam");
            assert!(contoso.is_default && !fabrikam.is_default, "the first is the Default");
            assert_ne!(contoso.brand_id, fabrikam.brand_id, "each its own brand");
            assert!(create(&pool, input("contoso")).await.is_err(), "one name per active entity");

            sqlx::query("INSERT INTO meeting (id, title, held_on) VALUES ('m1', 'Weekly', '2026-12-01T00:00:00Z')")
                .execute(&pool)
                .await
                .unwrap();
            set_meeting(&pool, "m1", Some(&fabrikam.id)).await.unwrap();
            assert_eq!(get(&pool, &fabrikam.id).await.unwrap().meetings, 1);
            assert!(set_meeting(&pool, "nope", Some(&fabrikam.id)).await.is_err());
            assert!(set_project(&pool, "nope", Some(&fabrikam.id)).await.is_err());

            // The Default moves; renaming renames its brand.
            let made = update(&pool, &fabrikam.id, EntityPatch { is_default: Some(true), ..patch() }).await.unwrap();
            assert!(made.is_default && !get(&pool, &contoso.id).await.unwrap().is_default);
            update(&pool, &fabrikam.id, EntityPatch { name: Some("Fabrikam Hub".into()), ..patch() }).await.unwrap();
            let (brand,): (String,) = sqlx::query_as("SELECT name FROM brand WHERE id = ?").bind(&fabrikam.brand_id).fetch_one(&pool).await.unwrap();
            assert_eq!(brand, "Fabrikam Hub");

            // Merging the Default passes it on, and archives the merged one; a saved view's Entity
            // filter names the kept one, once.
            use crate::modules::pm::{display::PmDisplay, filters::PmRule, views};
            let rule = |values: &[&str]| vec![PmRule { field: "entity".into(), op: "in".into(), values: values.iter().map(|v| v.to_string()).collect() }];
            let view = views::PmViewInput { project_id: None, name: "Theirs".into(), description: String::new(), rules: rule(&[&fabrikam.id, &contoso.id]), display: PmDisplay::default(), is_private: false };
            let view = views::create(&pool, view).await.unwrap();
            let into = merge(&pool, &fabrikam.id, &contoso.id).await.unwrap();
            assert_eq!(views::get(&pool, &view.id).await.unwrap().rules, rule(&[&contoso.id]));
            assert_eq!(into.meetings, 1, "the meeting moved");
            assert!(into.is_default, "the Default passed on");
            let gone = get(&pool, &fabrikam.id).await.unwrap();
            assert!(gone.archived && !gone.is_default);
            assert_eq!(list(&pool, false).await.unwrap().len(), 1);
            assert_eq!(list(&pool, true).await.unwrap().len(), 2);
            // Archiving the Default leaves none; the next one made becomes it.
            assert!(!update(&pool, &contoso.id, EntityPatch { archived: Some(true), ..patch() }).await.unwrap().is_default);
            assert!(create(&pool, input("Majoris")).await.unwrap().is_default);

            let renamed = update(&pool, &contoso.id, EntityPatch { archived: Some(false), color: Some("entity-5".into()), ..patch() }).await.unwrap();
            assert_eq!(renamed.color, "entity-5");
            assert!(update(&pool, &contoso.id, EntityPatch { color: Some("red".into()), ..patch() }).await.is_err());
            hub.close_all().await;
        });
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn every_entity_comes_to_own_its_brand() {
        let root = std::env::temp_dir().join(format!("newdawn-own-brands-{}", uuid::Uuid::now_v7()));
        tauri::async_runtime::block_on(async {
            let hub = Hub::open(root.clone()).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let pool = hub.pool().unwrap();
            let library = root.join("library");
            let look = |org: &str| serde_json::to_string(&BrandTokens { primary: "#0132AD".into(), reference_prefix: org.into(), ..BrandTokens::default() }).unwrap();
            // As 0.13.0 left a library: a default brand two entities share (with a logo), a filled-in
            // brand nobody uses, and an empty one nobody uses.
            for (id, name, org, tokens, default) in [
                ("b-shared", "Fabrikam", "Fabrikam", look("FB"), 1),
                ("b-unused", "Majoris brand", "Majoris", look("MJ"), 0),
                ("b-empty", "Default", "", serde_json::to_string(&BrandTokens { signature_title: "GM".into(), ..BrandTokens::default() }).unwrap(), 0),
            ] {
                sqlx::query("INSERT INTO brand (id, name, organisation, tokens_json, is_default) VALUES (?, ?, ?, ?, ?)")
                    .bind(id).bind(name).bind(org).bind(tokens).bind(default)
                    .execute(&pool).await.unwrap();
            }
            std::fs::create_dir_all(brands::folder(&library, "b-shared")).unwrap();
            std::fs::write(brands::folder(&library, "b-shared").join("logo-1.png"), b"png").unwrap();
            for (id, name, at) in [("e1", "Fabrikam", "2026-12-01T00:00:00Z"), ("e2", "Contoso", "2026-12-02T00:00:00Z")] {
                sqlx::query("INSERT INTO entity (id, name, color, brand_id, created_at) VALUES (?, ?, 'entity-1', 'b-shared', ?)")
                    .bind(id).bind(name).bind(at).execute(&pool).await.unwrap();
            }
            sqlx::query("UPDATE entity SET is_default = 1 WHERE id = 'e1'").execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO meeting (id, title, held_on) VALUES ('m1', 'Weekly', '2026-12-01T00:00:00Z')").execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO minutes (meeting_id, brand_id, doc_json) VALUES ('m1', 'b-empty', '{}')").execute(&pool).await.unwrap();

            own_brands(&pool, &library).await.unwrap();
            let (e1, e2) = (get(&pool, "e1").await.unwrap(), get(&pool, "e2").await.unwrap());
            assert_eq!(e1.brand_id, "b-shared", "the oldest keeps it");
            assert_ne!(e2.brand_id, "b-shared", "the other gets a copy");
            let copy = brands::get(&pool, &library, &e2.brand_id).await.unwrap();
            assert_eq!((copy.name.as_str(), copy.organisation.as_str(), copy.tokens.reference_prefix.as_str()), ("Contoso", "Fabrikam", "FB"));
            assert!(brands::folder(&library, &e2.brand_id).join("logo-1.png").is_file(), "with its files");
            let all = list(&pool, true).await.unwrap();
            let majoris = all.iter().find(|e| e.brand_id == "b-unused").expect("the unused brand became an entity");
            assert_eq!(majoris.name, "Majoris", "named as it prints");
            assert!(!majoris.is_default && e1.is_default);
            assert!(brands::get(&pool, &library, "b-empty").await.is_err(), "the empty one went");
            assert_eq!(brands::get(&pool, &library, "b-shared").await.unwrap().tokens.signature_title, "GM", "its title went to the Default's");
            let (minutes_brand,): (Option<String>,) = sqlx::query_as("SELECT brand_id FROM minutes WHERE meeting_id = 'm1'").fetch_one(&pool).await.unwrap();
            assert_eq!(minutes_brand, None, "its minutes fall back to the meeting's");

            own_brands(&pool, &library).await.unwrap();
            assert_eq!(list(&pool, true).await.unwrap().len(), 3, "the second run changes nothing");
            let (brands_left,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM brand").fetch_one(&pool).await.unwrap();
            assert_eq!(brands_left, 3);
            hub.close_all().await;
        });
        let _ = std::fs::remove_dir_all(root);
    }
}
