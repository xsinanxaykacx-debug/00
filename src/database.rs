use anyhow::{Context, Result};
use rusqlite::Connection;
use std::{fs, path::Path, time::Duration};

pub fn open(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let connection = Connection::open(path)
        .with_context(|| format!("SQLite açılamadı: {}", path.display()))?;

    connection.busy_timeout(Duration::from_secs(10))?;
    connection.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        PRAGMA cache_size = -64000;
        PRAGMA mmap_size = 268435456;
        PRAGMA temp_store = MEMORY;
        "
    )?;

    Ok(connection)
}

pub fn initialize(path: &Path) -> Result<()> {
    let connection = open(path)?;
    connection.execute_batch(include_str!("../schema.sql"))?;
    connection.execute_batch("PRAGMA optimize;")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_normalized_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        initialize(&path).unwrap();

        let connection = Connection::open(path).unwrap();
        let count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('matches','odds','import_quarantine')",
            [],
            |row| row.get(0),
        ).unwrap();

        assert_eq!(count, 3);
    }
}
