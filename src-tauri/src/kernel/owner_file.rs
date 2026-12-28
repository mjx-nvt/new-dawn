//! A small JSON map of secrets the owner pasted (calendar links D-104, AI keys D-107): a file
//! beside the library, owner-only (0600), written whole through a temporary file, never a database,
//! backup or log.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};

/// The map; none when the file isn't there. A damaged file reads as empty (the next save replaces
/// it) so the owner can paste again instead of being stuck.
pub fn read(path: &Path) -> Result<HashMap<String, String>> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_else(|_| {
            tracing::warn!("{name} isn't valid JSON; read as empty");
            HashMap::new()
        })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(HashMap::new()),
        Err(e) => Err(e).with_context(|| format!("{name} isn't readable")),
    }
}

/// One change at a time across these files (an add and a replace together would lose one).
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn put(path: &Path, key: &str, value: &str) -> Result<()> {
    let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut map = read(path)?;
    map.insert(key.to_owned(), value.to_owned());
    write(path, &map)
}

pub fn remove(path: &Path, key: &str) -> Result<()> {
    let _one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut map = read(path)?;
    if map.remove(key).is_some() {
        write(path, &map)?;
    }
    Ok(())
}

fn write(path: &Path, map: &HashMap<String, String>) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let temp = path.with_extension("json.tmp");
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temp)?;
    file.write_all(serde_json::to_string_pretty(map)?.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&temp, path)?;
    Ok(())
}
