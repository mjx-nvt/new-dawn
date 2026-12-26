use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use specta::Type;
use sqlx::SqlitePool;
use sqlx::migrate::Migrator;

use crate::kernel::hub::{checkpoint_and_close, open_pool, vacuum_into};

static REGISTRY_MIGRATOR: Migrator = sqlx::migrate!("./migrations/registry");

/// Sub-folders every workspace got next to its workspace.db (0.12.x; tests make old data with it).
#[cfg(test)]
const WORKSPACE_DIRS: [&str; 4] = ["brand", "recordings", "exports", "files"];

#[derive(Debug, Clone, Serialize, Type, sqlx::FromRow)]
pub struct Workspace {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub folder_path: String,
    pub archived: bool,
    pub last_opened_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// The owner's job title in this workspace ("" = not set); the name is app-wide (D-039).
    pub owner_title: String,
}

#[derive(Debug, Deserialize, Type)]
// ponytail: `name` and `archived` are sent by the Workspaces pane that 0.13.0's J removes.
#[allow(dead_code)]
pub struct WorkspacePatch {
    pub name: Option<String>,
    pub archived: Option<bool>,
    /// "" clears it.
    pub owner_title: Option<String>,
}

/// `registry.db`: the workspace list and app-wide settings.
pub struct Registry {
    pool: SqlitePool,
    #[cfg_attr(not(test), allow(dead_code))] // old workspaces are only made by tests now
    root: PathBuf,
}

impl Registry {
    pub async fn open(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root)?;
        let pool = open_pool(&root.join("registry.db"), &REGISTRY_MIGRATOR).await?;
        Ok(Self {
            pool,
            root: root.to_owned(),
        })
    }

    pub async fn vacuum_into(&self, path: &Path) -> Result<()> {
        vacuum_into(&self.pool, path).await
    }

    pub async fn list(&self) -> Result<Vec<Workspace>> {
        Ok(
            sqlx::query_as("SELECT * FROM workspace ORDER BY name COLLATE NOCASE")
                .fetch_all(&self.pool)
                .await?,
        )
    }

    /// Validates, creates `workspaces/<slug>/{brand,recordings,exports}` and inserts the row.
    /// The hub then opens (and so creates and migrates) `workspace.db`.
    /// A workspace as 0.12.x made one (folders and row): the upgrade's tests build their old data
    /// with it.
    #[cfg(test)]
    pub async fn create(&self, name: &str, slug: &str) -> Result<Workspace> {
        let folder = self.root.join("workspaces").join(slug);
        for dir in WORKSPACE_DIRS {
            std::fs::create_dir_all(folder.join(dir))?;
        }
        sqlx::query("INSERT INTO workspace (id, slug, name, folder_path) VALUES (?, ?, ?, ?)")
            .bind(uuid::Uuid::now_v7().to_string())
            .bind(slug)
            .bind(name)
            .bind(folder.to_string_lossy())
            .execute(&self.pool)
            .await?;
        Ok(self.list().await?.into_iter().find(|w| w.slug == slug).expect("just made"))
    }

    /// The owner's title in an old workspace (tests make old data with it).
    #[cfg(test)]
    pub async fn set_title(&self, slug: &str, title: &str) -> Result<()> {
        sqlx::query("UPDATE workspace SET owner_title = ? WHERE slug = ?")
            .bind(title)
            .bind(slug)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn setting(&self, key: &str) -> Result<Option<String>> {
        let row: Option<(String,)> = sqlx::query_as("SELECT value FROM setting WHERE key = ?")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|(value,)| value))
    }

    pub async fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO setting (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET \
             value = excluded.value, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
        )
        .bind(key)
        .bind(value)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn close(&self) {
        checkpoint_and_close(self.pool.clone()).await;
    }
}
