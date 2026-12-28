//! From workspaces to one library (plan v6, D-100, 0.13.0). The owner starts it; nothing of the old
//! data is changed, moved or deleted: a safety copy is made first, then the library is a new file —
//! a copy of the library the owner worked in (`VACUUM INTO` through a read-only connection, so the
//! old database is never migrated and 0.12.x still opens it), migrated forward, given that
//! workspace's entity and brand, and checked before it replaces nothing.
//!
//! Every path is built from the data folder it is given, never from the folders the registry
//! stored: a rehearsal on a copy of someone's data must not reach their live files. Old files keep
//! their absolute paths (recordings, exports, attachments are only checked to exist).
//!
//! One workspace becomes the library; any others stay untouched in their folders and are listed in
//! the report as not imported (the owner's data has one; merging several is built if ever needed).

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use chrono::{Local, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection};
use sqlx::{Connection, SqlitePool};

use crate::error::AppError;
use crate::kernel::hub::{self, LIBRARY_MIGRATOR};
use crate::kernel::registry::{Registry, Workspace};

pub const LIBRARY_DB: &str = "library.db";
pub const LIBRARY_DIR: &str = "library";
/// Registry setting: when the library was made (also: an upgrade never runs twice).
pub const UPGRADED_AT: &str = "library_upgraded_at";
/// Registry setting: the owner's title, app-wide until brands carry it (0.13.1).
pub const OWNER_TITLE: &str = "owner_title";
pub const REPORT: &str = "upgrade-report.json";
const CURRENT_WORKSPACE: &str = "current_workspace";
const SAFETY: &str = "backup-before-library";

pub fn library_db(root: &Path) -> PathBuf {
    root.join(LIBRARY_DB)
}

pub fn library_dir(root: &Path) -> PathBuf {
    root.join(LIBRARY_DIR)
}

/// The old workspaces' folders beside the library's folder (`<data>/workspaces/*`): the library's
/// rows still point at their files (recordings, exports, attachments), which never moved.
pub fn legacy_beside(library: &Path) -> Vec<PathBuf> {
    library
        .parent()
        .and_then(|root| std::fs::read_dir(root.join("workspaces")).ok())
        .map(|dir| dir.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect())
        .unwrap_or_default()
}

/// A workspace's folder under this data folder (never the registry's stored path).
fn workspace_dir(root: &Path, slug: &str) -> PathBuf {
    root.join("workspaces").join(slug)
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct FoundWorkspace {
    pub slug: String,
    pub name: String,
    pub archived: bool,
    pub meetings: u32,
    pub people: u32,
    /// The one that becomes the library.
    pub base: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct UpgradeStatus {
    pub needed: bool,
    pub workspaces: Vec<FoundWorkspace>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct TableRows {
    pub table: String,
    pub rows: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct UpgradeReport {
    pub at: String,
    /// The workspace that became the library, and the entity and brand it became.
    pub workspace: String,
    pub entity: String,
    pub brand: String,
    /// Every table's rows, the same in the library as in the workspace.
    pub tables: Vec<TableRows>,
    pub meeting_people: u32,
    pub people_with_origin: u32,
    /// Other workspaces, left as they are.
    pub not_imported: Vec<String>,
    /// Files the data points at that aren't there (expected in a rehearsal without recordings).
    pub missing_files: Vec<String>,
    /// Checks that found something worth a look but didn't stop the upgrade.
    pub warnings: Vec<String>,
    pub safety_copy: String,
    pub seconds: f64,
}

/// Whether the library still has to be made: workspaces exist and the library doesn't.
pub async fn status(root: &Path, registry: &Registry) -> Result<UpgradeStatus> {
    let workspaces = registry.list().await?;
    // Nothing to import without the library database on disk: a new library is made instead.
    let any = workspaces.iter().any(|w| workspace_dir(root, &w.slug).join("workspace.db").is_file());
    if library_db(root).exists() || !any {
        return Ok(UpgradeStatus { needed: false, workspaces: Vec::new() });
    }
    let base = pick_base(root, registry, &workspaces).await?;
    let mut found = Vec::with_capacity(workspaces.len());
    for w in &workspaces {
        let (meetings, people) = counts(&workspace_dir(root, &w.slug).join("workspace.db"))
            .await
            .unwrap_or((0, 0));
        found.push(FoundWorkspace {
            slug: w.slug.clone(),
            name: w.name.clone(),
            archived: w.archived,
            meetings,
            people,
            base: w.slug == base.slug,
        });
    }
    Ok(UpgradeStatus { needed: true, workspaces: found })
}

/// Makes the library. `progress` hears each step's name as it starts. On any failure the
/// half-made library is removed and everything else is as it was: the next launch offers it again.
pub async fn run(root: &Path, registry: &Registry, progress: impl Fn(&str)) -> Result<UpgradeReport> {
    let started = Instant::now();
    if library_db(root).exists() {
        bail!(AppError::invalid("New Dawn's library exists already"));
    }
    let workspaces = registry.list().await?;
    let base = pick_base(root, registry, &workspaces).await?;
    enough_room(space_needed(root, &workspaces), free_space(root)?)?;
    progress("safety");
    let safety = safety_copy(root, registry, &workspaces).await?;
    let partial = root.join(format!("{LIBRARY_DB}.partial"));
    remove_db(&partial);
    let built = build(root, &base, &workspaces, &partial, &safety, &progress).await;
    let mut report = match built {
        Ok(report) => report,
        Err(err) => {
            remove_db(&partial);
            return Err(err);
        }
    };
    std::fs::rename(&partial, library_db(root)).context("keeping the library")?;
    // The library is kept from here on: noting it can't fail the upgrade (a retry would refuse).
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    if let Err(err) = registry.set_setting(UPGRADED_AT, &now).await {
        tracing::warn!("couldn't note when the library was made: {err:#}");
    }
    // The workspace's title for the owner, app-wide where no brand gives one.
    if !base.owner_title.is_empty()
        && registry.setting(OWNER_TITLE).await.ok().flatten().unwrap_or_default().is_empty()
        && let Err(err) = registry.set_setting(OWNER_TITLE, &base.owner_title).await
    {
        tracing::warn!("couldn't keep the owner's title: {err:#}");
    }
    report.at = now;
    report.seconds = started.elapsed().as_secs_f64();
    let json = serde_json::to_vec_pretty(&report)?;
    if let Err(err) = std::fs::write(library_dir(root).join(REPORT), json) {
        tracing::warn!("couldn't keep the upgrade report: {err:#}");
    }
    tracing::info!(
        "library made from {} in {:.1} s ({} tables, {} people in meetings)",
        report.workspace,
        report.seconds,
        report.tables.len(),
        report.meeting_people
    );
    progress("done");
    Ok(report)
}

/// The report of the upgrade that made this library, if it was made by one.
pub fn report(root: &Path) -> Option<UpgradeReport> {
    serde_json::from_slice(&std::fs::read(library_dir(root).join(REPORT)).ok()?).ok()
}

async fn build(
    root: &Path,
    base: &Workspace,
    workspaces: &[Workspace],
    partial: &Path,
    safety: &Path,
    progress: &impl Fn(&str),
) -> Result<UpgradeReport> {
    progress("library");
    let source = workspace_dir(root, &base.slug).join("workspace.db");
    let (before, fk_before) = {
        let mut old = read_only(&source).await?;
        let before = table_rows(&mut old).await?;
        let fk_before = fk_problems(&mut old).await?;
        copy_into(&mut old, partial).await?;
        old.close().await.ok();
        (before, fk_before)
    };
    // Only the copy is migrated forward (0045+).
    let pool = hub::open_pool(partial, &LIBRARY_MIGRATOR).await?;
    let filled = fill(&pool, root, base, progress).await;
    let checked = match filled {
        Ok(filled) => {
            progress("checks");
            check(&pool, &before, fk_before).await.map(|(tables, warnings)| (filled, tables, warnings))
        }
        Err(err) => Err(err),
    };
    let missing = match &checked {
        Ok(_) => missing_files(&pool).await.unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    hub::checkpoint_and_close(pool).await;
    let ((entity, brand, meeting_people, people_with_origin), tables, warnings) = checked?;
    Ok(UpgradeReport {
        at: String::new(),
        workspace: base.name.clone(),
        entity,
        brand,
        tables,
        meeting_people,
        people_with_origin,
        not_imported: workspaces.iter().filter(|w| w.slug != base.slug).map(|w| w.name.clone()).collect(),
        missing_files: missing,
        warnings,
        safety_copy: safety.display().to_string(),
        seconds: 0.0,
    })
}

/// The workspace's entity and brand, its meetings and projects marked with it, who is in which meeting; the brand folder
/// carried over. Returns (entity, brand, meeting people, people with an origin).
async fn fill(
    pool: &SqlitePool,
    root: &Path,
    base: &Workspace,
    progress: &impl Fn(&str),
) -> Result<(String, String, u32, u32)> {
    progress("entities");
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let brand_id = uuid::Uuid::now_v7().to_string();
    let entity_id = uuid::Uuid::now_v7().to_string();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO brand (id, name, organisation, is_default, tokens_json, created_at, updated_at) \
         VALUES (?, ?, ?, 1, '{}', ?, ?)",
    )
    .bind(&brand_id)
    .bind(&base.name)
    .bind(&base.name)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO entity (id, name, color, brand_id, is_default, created_at, updated_at) VALUES (?, ?, 'entity-1', ?, 1, ?, ?)",
    )
    .bind(&entity_id)
    .bind(&base.name)
    .bind(&brand_id)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;
    for table in ["meeting", "project", "task"] {
        sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE {table} SET entity_id = ? WHERE entity_id IS NULL")))
            .bind(&entity_id)
            .execute(&mut *tx)
            .await?;
    }
    let origins = sqlx::query(
        "INSERT OR IGNORE INTO person_origin (person_id, entity_id, created_at) SELECT id, ?, ? FROM person",
    )
    .bind(&entity_id)
    .bind(&now)
    .execute(&mut *tx)
    .await?
    .rows_affected() as u32;
    tx.commit().await?;

    progress("people");
    let meeting_people = crate::modules::meeting_people::refresh_all(pool).await?;

    // The library's folders; the brand folder (pack, logos, minutes templates, agent guides) is a
    // copy, so the old one stays as it was.
    let library = library_dir(root);
    for dir in ["recordings", "exports", "files"] {
        std::fs::create_dir_all(library.join(dir))
            .with_context(|| format!("creating {}", library.join(dir).display()))?;
    }
    // Copied over whatever an interrupted try left (files are overwritten, nothing is removed).
    hub::copy_dir(&workspace_dir(root, &base.slug).join("brand"), &library.join("brand"))?;
    Ok((base.name.clone(), base.name.clone(), meeting_people, origins))
}

/// Integrity, foreign keys no worse than before, and every table holding what the workspace held.
async fn check(pool: &SqlitePool, before: &[TableRows], fk_before: u32) -> Result<(Vec<TableRows>, Vec<String>)> {
    let (integrity,): (String,) = sqlx::query_as("PRAGMA integrity_check").fetch_one(pool).await?;
    if integrity != "ok" {
        bail!("the library failed its integrity check: {integrity}");
    }
    let mut conn = pool.acquire().await?;
    let fk_after = fk_problems(&mut conn).await?;
    if fk_after > fk_before {
        bail!("the library has {fk_after} broken references (the workspace had {fk_before})");
    }
    let after = table_rows(&mut conn).await?;
    // The upgrade's own tables (the library made by a newer build has them, empty).
    const FILLED: [&str; 4] = ["brand", "entity", "meeting_person", "person_origin"];
    for old in before.iter().filter(|t| !FILLED.contains(&t.table.as_str())) {
        let rows = after.iter().find(|t| t.table == old.table).map(|t| t.rows);
        if rows != Some(old.rows) {
            bail!(
                "table {} has {} rows in the library, {} in the workspace",
                old.table,
                rows.map_or("no".into(), |r| r.to_string()),
                old.rows
            );
        }
    }
    let mut warnings = Vec::new();
    if fk_before > 0 {
        warnings.push(format!("{fk_before} broken references were already in the workspace"));
    }
    // The search indexes agree with what they index (they were copied, not rebuilt).
    for fts in ["transcript_fts", "summary_fts"] {
        let check = format!("INSERT INTO {fts} ({fts}) VALUES ('integrity-check')");
        if let Err(err) = sqlx::query(sqlx::AssertSqlSafe(check)).execute(&mut *conn).await {
            warnings.push(format!("the {fts} search index needs a rebuild: {err}"));
        }
    }
    Ok((after, warnings))
}

/// The files the data points at that aren't there.
async fn missing_files(pool: &SqlitePool) -> Result<Vec<String>> {
    let paths: Vec<(String,)> = sqlx::query_as(
        "SELECT audio_path FROM meeting WHERE coalesce(audio_path, '') <> '' \
         UNION ALL SELECT docx_path FROM document_export WHERE coalesce(docx_path, '') <> '' \
         UNION ALL SELECT pdf_path FROM document_export WHERE coalesce(pdf_path, '') <> '' \
         UNION ALL SELECT full_path FROM attachment WHERE full_path <> ''",
    )
    .fetch_all(pool)
    .await?;
    Ok(paths.into_iter().map(|(p,)| p).filter(|p| !Path::new(p).exists()).collect())
}

/// The workspace the owner worked in: the current one if active, else the active one with the
/// most meetings — or, when every one is archived, the archived one with the most.
async fn pick_base(root: &Path, registry: &Registry, workspaces: &[Workspace]) -> Result<Workspace> {
    let current = registry.setting(CURRENT_WORKSPACE).await?;
    let on_disk: Vec<&Workspace> =
        workspaces.iter().filter(|w| workspace_dir(root, &w.slug).join("workspace.db").is_file()).collect();
    let mut active: Vec<&Workspace> = on_disk.iter().copied().filter(|w| !w.archived).collect();
    if active.is_empty() {
        active = on_disk;
    }
    if let Some(w) = active.iter().find(|w| Some(&w.slug) == current.as_ref()) {
        return Ok((*w).clone());
    }
    let mut best: Option<(u32, &Workspace)> = None;
    for w in active {
        let meetings = counts(&workspace_dir(root, &w.slug).join("workspace.db")).await.map_or(0, |c| c.0);
        if best.is_none_or(|(most, _)| meetings > most) {
            best = Some((meetings, w));
        }
    }
    match best {
        Some((_, w)) => Ok(w.clone()),
        None => bail!(AppError::invalid("No workspace database was found to make the library from")),
    }
}

/// What the upgrade writes in the data folder: the safety copy and the library, each about the
/// databases' size, and the copied brand folders — the databases three times (for the room
/// SQLite needs while copying) and the brand folders twice.
fn space_needed(root: &Path, workspaces: &[Workspace]) -> u64 {
    let size = |p: PathBuf| std::fs::metadata(p).map_or(0, |m| m.len());
    let (mut dbs, mut brands) = (size(root.join("registry.db")), 0);
    for w in workspaces {
        let folder = workspace_dir(root, &w.slug);
        dbs += size(folder.join("workspace.db")) + size(folder.join("workspace.db-wal"));
        brands += crate::kernel::storage::dir_size(&folder.join("brand"));
    }
    dbs * 3 + brands * 2
}

/// The free space on the data folder's volume.
fn free_space(root: &Path) -> Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(root.as_os_str().as_bytes())?;
    // SAFETY: statvfs fills the zeroed struct it is given; the path is NUL-terminated.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
        return Err(std::io::Error::last_os_error()).context("reading the free space");
    }
    Ok(u64::from(stat.f_bavail) * stat.f_frsize)
}

/// Nothing starts when the volume is short of room: the owner frees some and tries again.
fn enough_room(needed: u64, free: u64) -> Result<()> {
    const MB: u64 = 1_000_000;
    if free < needed {
        bail!(AppError::invalid(format!("Not enough free space: the upgrade needs about {} MB; {} MB are free.", needed.div_ceil(MB), free / MB)));
    }
    Ok(())
}

/// The copy first: the registry, each workspace's database and brand folder — in the data folder,
/// and in the backup folder too when one is set.
async fn safety_copy(root: &Path, registry: &Registry, workspaces: &[Workspace]) -> Result<PathBuf> {
    let stamp = Local::now().format("%Y-%m-%d %H.%M.%S").to_string();
    // A retry within the same second gets a folder of its own (a copy never overwrites a copy).
    let mut dir = root.join(SAFETY).join(&stamp);
    for n in 2.. {
        if !dir.exists() {
            break;
        }
        dir = root.join(SAFETY).join(format!("{stamp} ({n})"));
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    registry.vacuum_into(&dir.join("registry.db")).await?;
    for w in workspaces {
        let folder = workspace_dir(root, &w.slug);
        let db = folder.join("workspace.db");
        if !db.is_file() {
            continue;
        }
        let target = dir.join("workspaces").join(&w.slug);
        std::fs::create_dir_all(&target).with_context(|| format!("creating {}", target.display()))?;
        let mut old = read_only(&db).await?;
        copy_into(&mut old, &target.join("workspace.db")).await?;
        old.close().await.ok();
        hub::copy_dir(&folder.join("brand"), &target.join("brand"))?;
    }
    if let Some(backups) = registry.setting("backup_folder").await?.filter(|f| Path::new(f).is_dir()) {
        let again = Path::new(&backups).join(format!("New Dawn before the library {stamp}"));
        if let Err(err) = hub::copy_dir(&dir, &again) {
            tracing::warn!("couldn't put the safety copy in the backup folder too: {err:#}");
        }
    }
    Ok(dir)
}

async fn read_only(path: &Path) -> Result<SqliteConnection> {
    let options = SqliteConnectOptions::new().filename(path).read_only(true);
    SqliteConnection::connect_with(&options)
        .await
        .with_context(|| format!("opening {} to read", path.display()))
}

async fn copy_into(conn: &mut SqliteConnection, path: &Path) -> Result<()> {
    sqlx::query("VACUUM INTO ?")
        .bind(path.display().to_string())
        .execute(&mut *conn)
        .await
        .with_context(|| format!("copying a database to {}", path.display()))?;
    Ok(())
}

/// (meetings, people) in a workspace's database.
async fn counts(db: &Path) -> Result<(u32, u32)> {
    let mut conn = read_only(db).await?;
    let (meetings,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM meeting").fetch_one(&mut conn).await?;
    let (people,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM person WHERE deleted_at IS NULL")
        .fetch_one(&mut conn)
        .await?;
    conn.close().await.ok();
    Ok((meetings as u32, people as u32))
}

/// Every table's rows (sqlx's own bookkeeping aside).
async fn table_rows(conn: &mut SqliteConnection) -> Result<Vec<TableRows>> {
    let names: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' \
         AND name <> '_sqlx_migrations' ORDER BY name",
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(names.len());
    for (name,) in names {
        let (rows,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM \"{name}\"")))
            .fetch_one(&mut *conn)
            .await?;
        out.push(TableRows { table: name, rows: rows as u32 });
    }
    Ok(out)
}

async fn fk_problems(conn: &mut SqliteConnection) -> Result<u32> {
    Ok(sqlx::query("PRAGMA foreign_key_check").fetch_all(&mut *conn).await?.len() as u32)
}

/// A database file and its WAL companions, gone.
fn remove_db(path: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::meetings::summarise::{Attendee, SummaryDoc};
    use crate::modules::meetings::{self, MeetingStatus, NewMeeting};
    use crate::modules::people::{self, PersonInput};

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!("newdawn-upgrade-{}", uuid::Uuid::now_v7()))
    }

    /// A workspace as 0.12.x left it: a meeting with Mai attending and Minh involved, a person
    /// nobody's meeting names, the owner's title.
    async fn workspace(root: &Path) {
        let registry = Registry::open(root).await.unwrap();
        registry.create("Fabrikam", "fabrikam").await.unwrap();
        registry.set_title("fabrikam", "Growth Manager").await.unwrap();
        let pool = hub::open_pool(&workspace_dir(root, "fabrikam").join("workspace.db"), &LIBRARY_MIGRATOR)
            .await
            .unwrap();
        crate::kernel::records::prepare(&pool, "Khoa Pham").await.unwrap();
        for name in ["Mai Vo", "Minh Le", "Quiet Person"] {
            people::save(
                &pool,
                PersonInput { id: None, name: name.into(), title: String::new(), organisation: String::new(), aliases: Vec::new() },
            )
            .await
            .unwrap();
        }
        meetings::create(
            &pool,
            NewMeeting {
                id: "m1",
                meeting_type_id: None,
                title: "Weekly",
                held_at_unix: 1_793_160_000,
                language: crate::kernel::ai::whisper::Language::En,
                audio_path: "/nowhere/audio.wav",
                status: MeetingStatus::Recorded,
            },
        )
        .await
        .unwrap();
        let doc = SummaryDoc {
            attendees: vec![
                Attendee { name: "Mai Vo".into(), attending: true, ..Attendee::default() },
                Attendee { name: "Minh Le".into(), attending: false, ..Attendee::default() },
            ],
            ..SummaryDoc::default()
        };
        meetings::save_summary(&pool, "m1", &serde_json::to_string(&doc).unwrap(), "", "", None, false, None)
            .await
            .unwrap();
        hub::checkpoint_and_close(pool).await;
        registry.close().await;
    }

    #[test]
    fn a_workspace_becomes_the_library() {
        let root = temp_root();
        tauri::async_runtime::block_on(async {
            workspace(&root).await;
            let registry = Registry::open(&root).await.unwrap();
            let found = status(&root, &registry).await.unwrap();
            assert!(found.needed);
            assert_eq!(found.workspaces.len(), 1);
            assert!(found.workspaces[0].base && found.workspaces[0].meetings == 1);

            let steps = std::sync::Mutex::new(Vec::new());
            let report = run(&root, &registry, |s| steps.lock().unwrap().push(s.to_owned())).await.unwrap();
            assert_eq!(
                *steps.lock().unwrap(),
                ["safety", "library", "entities", "people", "checks", "done"]
            );
            assert_eq!((report.entity.as_str(), report.brand.as_str()), ("Fabrikam", "Fabrikam"));
            assert_eq!(report.meeting_people, 2, "Mai attending, Minh involved");
            assert_eq!(report.people_with_origin, 3);
            assert_eq!(report.missing_files, ["/nowhere/audio.wav"]);
            assert!(report.not_imported.is_empty());
            assert!(Path::new(&report.safety_copy).join("workspaces/fabrikam/workspace.db").is_file());
            assert!(library_dir(&root).join(REPORT).is_file());
            assert_eq!(registry.setting(OWNER_TITLE).await.unwrap().as_deref(), Some("Growth Manager"));
            assert!(registry.setting(UPGRADED_AT).await.unwrap().is_some());

            let pool = hub::open_pool(&library_db(&root), &LIBRARY_MIGRATOR).await.unwrap();
            let (entity, brand_default): (String, i64) = sqlx::query_as(
                "SELECT t.name, t.is_default FROM meeting m JOIN entity t ON t.id = m.entity_id",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!((entity.as_str(), brand_default), ("Fabrikam", 1));
            let roles: Vec<(String, String)> = sqlx::query_as(
                "SELECT p.name, mp.role FROM meeting_person mp JOIN person p ON p.id = mp.person_id ORDER BY p.name",
            )
            .fetch_all(&pool)
            .await
            .unwrap();
            assert_eq!(
                roles,
                [("Mai Vo".to_owned(), "attendee".to_owned()), ("Minh Le".to_owned(), "involved".to_owned())]
            );
            pool.close().await;

            // The old workspace is still there, and it never runs twice.
            assert!(workspace_dir(&root, "fabrikam").join("workspace.db").is_file());
            assert!(!status(&root, &registry).await.unwrap().needed);
            assert!(run(&root, &registry, |_| {}).await.is_err());
        });
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_workspace_without_its_database_needs_no_upgrade() {
        let root = temp_root();
        tauri::async_runtime::block_on(async {
            workspace(&root).await;
            std::fs::remove_dir_all(workspace_dir(&root, "fabrikam")).unwrap();
            let registry = Registry::open(&root).await.unwrap();
            assert!(!status(&root, &registry).await.unwrap().needed, "a new library is made instead");
        });
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_room_the_upgrade_needs_and_a_short_volume() {
        let root = temp_root();
        tauri::async_runtime::block_on(async {
            workspace(&root).await;
            let registry = Registry::open(&root).await.unwrap();
            let needed = space_needed(&root, &registry.list().await.unwrap());
            let db = std::fs::metadata(workspace_dir(&root, "fabrikam").join("workspace.db")).unwrap().len();
            assert!(needed >= db * 3, "{needed} for a {db}-byte database");
            let err = enough_room(250_400_000, 120_900_000).unwrap_err();
            assert_eq!(err.downcast_ref::<AppError>().unwrap().message, "Not enough free space: the upgrade needs about 251 MB; 120 MB are free.");
            assert!(enough_room(needed, needed).is_ok());
            assert!(free_space(&root).unwrap() > 0);
        });
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_failed_upgrade_leaves_everything_as_it_was() {
        let root = temp_root();
        tauri::async_runtime::block_on(async {
            workspace(&root).await;
            // The library's folder can't be made: a file is in its way.
            std::fs::write(library_dir(&root), b"in the way").unwrap();
            let registry = Registry::open(&root).await.unwrap();
            assert!(run(&root, &registry, |_| {}).await.is_err());
            assert!(!library_db(&root).exists());
            assert!(!root.join(format!("{LIBRARY_DB}.partial")).exists());
            assert!(registry.setting(UPGRADED_AT).await.unwrap().is_none());
            std::fs::remove_file(library_dir(&root)).unwrap();
            if let Err(err) = run(&root, &registry, |_| {}).await {
                panic!("the next try works: {err:#}");
            }
        });
        let _ = std::fs::remove_dir_all(root);
    }

    /// The rehearsal on a copy of real data (`eval/rehearsal/<backup>` in the development data):
    /// `cargo test upgrade_rehearsal -- --ignored --nocapture`. The copy is copied again to a
    /// temporary folder first; the old database must come out unmigrated.
    #[test]
    #[ignore]
    fn upgrade_rehearsal() {
        let source = std::env::var("NEWDAWN_REHEARSAL").map(PathBuf::from).unwrap_or_else(|_| {
            let eval = PathBuf::from(std::env::var("HOME").unwrap())
                .join("Library/Application Support/co.majorisdigital.newdawn.dev/eval/rehearsal");
            let mut backups: Vec<PathBuf> =
                std::fs::read_dir(&eval).unwrap().filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_dir()).collect();
            backups.sort();
            backups.pop().expect("a backup in eval/rehearsal")
        });
        let root = temp_root();
        hub::copy_dir(&source, &root).unwrap();
        tauri::async_runtime::block_on(async {
            let registry = Registry::open(&root).await.unwrap();
            // The copy's registry names the owner's real backup folder: a rehearsal writes nothing there.
            registry.set_setting("backup_folder", "").await.unwrap();
            let found = status(&root, &registry).await.unwrap();
            eprintln!("STATUS {}", serde_json::to_string(&found.workspaces).unwrap());
            let report = run(&root, &registry, |s| eprintln!("STEP {s}")).await.unwrap();
            eprintln!("REPORT {}", serde_json::to_string_pretty(&report).unwrap());
            for w in &found.workspaces {
                let mut old = read_only(&workspace_dir(&root, &w.slug).join("workspace.db")).await.unwrap();
                let (version,): (i64,) =
                    sqlx::query_as("SELECT max(version) FROM _sqlx_migrations").fetch_one(&mut old).await.unwrap();
                eprintln!("{} still at migration {version}", w.slug);
                assert!(version < 45, "the old database was not migrated");
            }
        });
        let _ = std::fs::remove_dir_all(root);
    }
}
