use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Duration;

use anyhow::{Context, Result};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};

use crate::error::AppError;
use crate::kernel::registry::{Registry, Workspace, WorkspacePatch};

const ONBOARDING_DONE: &str = "onboarding_done";

pub(crate) static WORKSPACE_MIGRATOR: Migrator = sqlx::migrate!("./migrations/workspace");

/// The only place a SQLite file is opened (rule 1): WAL, foreign keys, then migrations.
pub(crate) async fn open_pool(path: &Path, migrator: &Migrator) -> Result<SqlitePool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(4)
        .connect_with(options)
        .await
        .with_context(|| format!("opening {}", path.display()))?;
    migrator
        .run(&pool)
        .await
        .with_context(|| format!("migrating {}", path.display()))?;
    Ok(pool)
}

/// A consistent copy of an open database (works with WAL and concurrent readers).
pub(crate) async fn vacuum_into(pool: &SqlitePool, path: &Path) -> Result<()> {
    sqlx::query("VACUUM INTO ?")
        .bind(path.display().to_string())
        .execute(pool)
        .await
        .with_context(|| format!("copying a database to {}", path.display()))?;
    Ok(())
}

pub(crate) async fn checkpoint_and_close(pool: SqlitePool) {
    if let Err(err) = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&pool)
        .await
    {
        tracing::warn!("WAL checkpoint failed: {err}");
    }
    pool.close().await;
}

/// Copies a folder tree (files and sub-folders; nothing when `from` doesn't exist).
pub(crate) fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if entry.file_type()?.is_file() {
            std::fs::copy(entry.path(), &target)
                .with_context(|| format!("copying {}", entry.path().display()))?;
        }
    }
    Ok(())
}

/// The slug every caller passes and gets until the slug leaves the code (0.13.2): it names the
/// library, the only place data lives (plan v6, D-101). Whatever slug a caller passes, it means this.
pub const LIBRARY_SLUG: &str = "library";

/// Owns the registry (app settings) and the library's pool (plan v6): all data access goes through
/// here. Its workspace API is a shim for this release: every slug is the library, `workspace()` is
/// the library as a workspace (its folder `<data>/library`), and the list holds only it.
pub struct WorkspaceHub {
    registry: Registry,
    root: PathBuf,
    library: RwLock<Option<SqlitePool>>,
    /// What content called the workspace until tags and brands say it (0.13.0 H): the default
    /// brand's organisation, else "New Dawn".
    name: RwLock<String>,
    opening: tokio::sync::Mutex<()>,
}

impl WorkspaceHub {
    /// `root` is the app data dir: `~/Library/Application Support/co.majorisdigital.newdawn/`.
    pub async fn open(root: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&root).with_context(|| format!("creating {}", root.display()))?;
        Ok(Self {
            registry: Registry::open(&root).await?,
            root,
            library: RwLock::default(),
            name: RwLock::new("New Dawn".into()),
            opening: tokio::sync::Mutex::new(()),
        })
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Opens the library (making it on a new Mac). False when the upgrade has to make it first:
    /// then nothing opens and every data call says so.
    pub async fn open_library(&self) -> Result<bool> {
        if crate::kernel::upgrade::status(&self.root, &self.registry).await?.needed {
            return Ok(false);
        }
        let _opening = self.opening.lock().await;
        let open = self.library.read().expect("hub lock poisoned").is_some();
        if open {
            return Ok(true);
        }
        let path = crate::kernel::upgrade::library_db(&self.root);
        let fresh = !path.exists();
        let pool = open_pool(&path, &WORKSPACE_MIGRATOR).await?;
        let folder = crate::kernel::upgrade::library_dir(&self.root);
        for dir in ["recordings", "exports", "files"] {
            std::fs::create_dir_all(folder.join(dir))
                .with_context(|| format!("creating {}", folder.join(dir).display()))?;
        }
        if fresh {
            sqlx::query("INSERT OR IGNORE INTO brand (id, name, is_default) VALUES (?, 'Default', 1)")
                .bind(uuid::Uuid::now_v7().to_string())
                .execute(&pool)
                .await?;
        }
        // The record engine's metadata and backfills (D-060); a failure is logged, the library
        // still opens (its CRM pages say what is wrong).
        let owner = self.registry.setting("owner_name").await?.unwrap_or_default();
        if let Err(err) = crate::kernel::records::prepare(&pool, &owner).await {
            tracing::error!("record engine of the library: {err:#}");
        }
        // The old brand pack becomes the first brand's look (plan v6, D-098), once.
        let title = self.registry.setting(crate::kernel::upgrade::OWNER_TITLE).await?.unwrap_or_default();
        if let Err(err) = crate::kernel::brand::brands::adopt_pack(&pool, &folder, &title).await {
            tracing::warn!("couldn't carry the brand pack over: {err:#}");
        }
        let organisation: Option<(String,)> = sqlx::query_as(
            "SELECT organisation FROM brand WHERE is_default = 1 AND organisation <> ''",
        )
        .fetch_optional(&pool)
        .await?;
        if let Some((organisation,)) = organisation {
            *self.name.write().expect("hub lock poisoned") = organisation;
        }
        *self.library.write().expect("hub lock poisoned") = Some(pool);
        Ok(true)
    }

    pub fn pool(&self, _slug: &str) -> Result<SqlitePool> {
        Ok(self
            .library
            .read()
            .expect("hub lock poisoned")
            .clone()
            .ok_or_else(|| AppError::not_found("New Dawn's library isn't open yet — the upgrade makes it first"))?)
    }

    /// App-wide setting from `registry.db`.
    pub async fn app_setting(&self, key: &str) -> Result<Option<String>> {
        self.registry.setting(key).await
    }

    pub async fn set_app_setting(&self, key: &str, value: &str) -> Result<()> {
        self.registry.set_setting(key, value).await
    }

    /// The first-run setup was finished or skipped.
    pub async fn onboarding_done(&self) -> Result<bool> {
        Ok(self.registry.setting(ONBOARDING_DONE).await?.as_deref() == Some("1"))
    }

    pub async fn set_onboarding_done(&self, done: bool) -> Result<()> {
        self.registry
            .set_setting(ONBOARDING_DONE, if done { "1" } else { "0" })
            .await
    }

    /// The library, as the workspace every caller used to get.
    pub async fn workspace(&self, _slug: &str) -> Result<Workspace> {
        // Read before any await: a lock guard can't cross one.
        let name = self.name.read().expect("hub lock poisoned").clone();
        Ok(Workspace {
            id: LIBRARY_SLUG.into(),
            slug: LIBRARY_SLUG.into(),
            name,
            folder_path: crate::kernel::upgrade::library_dir(&self.root).display().to_string(),
            archived: false,
            last_opened_at: None,
            created_at: String::new(),
            updated_at: String::new(),
            owner_title: self
                .registry
                .setting(crate::kernel::upgrade::OWNER_TITLE)
                .await?
                .unwrap_or_default(),
        })
    }

    /// The library, whatever pool is given (Plane's webhooks, D-084).
    pub async fn workspace_of(&self, _pool: &SqlitePool) -> Result<Option<Workspace>> {
        Ok(Some(self.workspace(LIBRARY_SLUG).await?))
    }

    /// The library alone once it is open; nothing before (so the background jobs wait for it).
    pub async fn list(&self) -> Result<Vec<Workspace>> {
        let open = self.library.read().expect("hub lock poisoned").is_some();
        if !open {
            return Ok(Vec::new());
        }
        Ok(vec![self.workspace(LIBRARY_SLUG).await?])
    }

    pub async fn current_workspace(&self) -> Result<Option<Workspace>> {
        Ok(self.list().await?.into_iter().next())
    }

    pub async fn set_current_workspace(&self, _slug: &str) -> Result<Workspace> {
        self.workspace(LIBRARY_SLUG).await
    }

    /// The library (made if it isn't there yet) — what "a new workspace" means now.
    pub async fn create_workspace(&self, _name: &str, _slug: &str) -> Result<Workspace> {
        if !self.open_library().await? {
            anyhow::bail!(AppError::invalid("New Dawn's library is made by the upgrade first"));
        }
        self.workspace(LIBRARY_SLUG).await
    }

    /// Only the owner's title still applies (app-wide until brands carry it, 0.13.1).
    pub async fn update_workspace(&self, _slug: &str, patch: WorkspacePatch) -> Result<Workspace> {
        if let Some(title) = patch.owner_title {
            self.registry
                .set_setting(crate::kernel::upgrade::OWNER_TITLE, title.trim())
                .await?;
        }
        self.workspace(LIBRARY_SLUG).await
    }

    pub async fn delete_workspace(&self, _slug: &str) -> Result<()> {
        anyhow::bail!(AppError::invalid("Workspaces are gone: everything is in one library now"))
    }

    /// Copies `registry.db` and the library (`library.db`, its `brand/` folder — the old pack and
    /// the agent guides — and `brands/`, each brand's logos and fonts) into `dir`. Before the
    /// upgrade has made the library, every old workspace's database and brand folder instead.
    pub async fn snapshot_into(&self, dir: &Path) -> Result<()> {
        self.registry.vacuum_into(&dir.join("registry.db")).await?;
        let library = self.library.read().expect("hub lock poisoned").clone();
        if let Some(pool) = library {
            vacuum_into(&pool, &dir.join(crate::kernel::upgrade::LIBRARY_DB)).await?;
            let library = crate::kernel::upgrade::library_dir(&self.root);
            for folder in ["brand", "brands"] {
                copy_dir(&library.join(folder), &dir.join(crate::kernel::upgrade::LIBRARY_DIR).join(folder))?;
            }
            return Ok(());
        }
        for workspace in self.registry.list().await? {
            let folder = self.root.join("workspaces").join(&workspace.slug);
            let target = dir.join("workspaces").join(&workspace.slug);
            std::fs::create_dir_all(&target)
                .with_context(|| format!("creating {}", target.display()))?;
            for file in ["workspace.db", "workspace.db-wal"] {
                let source = folder.join(file);
                if source.is_file() {
                    std::fs::copy(&source, target.join(file))
                        .with_context(|| format!("copying {}", source.display()))?;
                }
            }
            copy_dir(&folder.join("brand"), &target.join("brand"))?;
        }
        Ok(())
    }

    /// Checkpoints and closes the library, then the registry. Called on app exit.
    pub async fn close_all(&self) {
        let library = self.library.write().expect("hub lock poisoned").take();
        if let Some(pool) = library {
            checkpoint_and_close(pool).await;
        }
        self.registry.close().await;
    }
}

#[cfg(test)]
mod tests {
    use super::{LIBRARY_SLUG, WorkspaceHub};
    use crate::kernel::registry::WorkspacePatch;

    fn temp_root() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("newdawn-hub-test-{}", uuid::Uuid::now_v7()))
    }

    /// A new Mac: the library is made (tables, folders, a default brand), and after a restart it
    /// opens again as the only "workspace".
    #[test]
    fn library_survives_restart() {
        let root = temp_root();
        tauri::async_runtime::block_on(async {
            let hub = WorkspaceHub::open(root.clone()).await.unwrap();
            assert!(hub.current_workspace().await.unwrap().is_none(), "nothing before it opens");
            assert!(hub.open_library().await.unwrap());
            assert!(root.join("library.db").exists());
            for dir in ["recordings", "exports", "files"] {
                assert!(root.join("library").join(dir).is_dir(), "{dir}");
            }
            hub.close_all().await;

            let hub = WorkspaceHub::open(root.clone()).await.unwrap();
            assert!(hub.open_library().await.unwrap());
            let listed = hub.list().await.unwrap();
            assert_eq!(listed.len(), 1);
            assert_eq!(listed[0].slug, LIBRARY_SLUG);
            let pool = hub.pool("whatever").unwrap();
            let (tables,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN \
                 ('meeting', 'transcript_segment', 'summary', 'transcript_fts', 'tag', 'brand', 'meeting_person')",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(tables, 7);
            let (brands,): (i64,) = sqlx::query_as("SELECT count(*) FROM brand WHERE is_default = 1")
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(brands, 1, "one default brand, made once");
            hub.close_all().await;
        });
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Every slug is the library; the title is app-wide; nothing can be deleted as a workspace.
    #[test]
    fn every_slug_is_the_library() {
        let root = temp_root();
        tauri::async_runtime::block_on(async {
            let hub = WorkspaceHub::open(root.clone()).await.unwrap();
            let made = hub.create_workspace("VIFC", "vifc").await.unwrap();
            assert_eq!(made.slug, LIBRARY_SLUG);
            assert_eq!(made.folder_path, root.join("library").display().to_string());
            assert_eq!(hub.workspace("acme").await.unwrap().slug, LIBRARY_SLUG);
            hub.update_workspace(
                "acme",
                WorkspacePatch { name: None, archived: None, owner_title: Some("Director".into()) },
            )
            .await
            .unwrap();
            assert_eq!(hub.workspace("vifc").await.unwrap().owner_title, "Director");
            assert!(hub.delete_workspace("vifc").await.is_err());
            hub.close_all().await;
        });
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A Mac with workspaces and no library: nothing opens until the upgrade has run.
    #[test]
    fn nothing_opens_before_the_upgrade() {
        let root = temp_root();
        tauri::async_runtime::block_on(async {
            let registry = crate::kernel::registry::Registry::open(&root).await.unwrap();
            registry.create("SMIFC", "smifc").await.unwrap();
            let db = root.join("workspaces/smifc/workspace.db");
            super::open_pool(&db, &super::WORKSPACE_MIGRATOR).await.unwrap().close().await;
            registry.close().await;

            let hub = WorkspaceHub::open(root.clone()).await.unwrap();
            assert!(!hub.open_library().await.unwrap());
            assert!(hub.pool(LIBRARY_SLUG).is_err());
            assert!(hub.list().await.unwrap().is_empty());
            hub.close_all().await;
        });
        std::fs::remove_dir_all(&root).unwrap();
    }
}
