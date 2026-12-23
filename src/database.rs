use anyhow::{Context, Result};
use rusqlite::Connection;
use std::{fs, path::Path, time::Duration};

pub fn open(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let connection =
        Connection::open(path).with_context(|| format!("SQLite açılamadı: {}", path.display()))?;

    connection.busy_timeout(Duration::from_secs(30))?;
    connection.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;
        PRAGMA cache_size = -64000;
        PRAGMA mmap_size = 268435456;
        PRAGMA temp_store = MEMORY;
        ",
    )?;

    Ok(connection)
}

fn ensure_column(
    connection: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<()> {
    let mut statement = connection.prepare(&format!("PRAGMA table_info({table})"))?;
    let columns = statement.query_map([], |row| row.get::<_, String>(1))?;
    for existing in columns {
        if existing? == column {
            return Ok(());
        }
    }
    connection.execute_batch(&format!(
        "ALTER TABLE {table} ADD COLUMN {column} {definition};"
    ))?;
    Ok(())
}

pub fn initialize(path: &Path) -> Result<()> {
    let connection = open(path)?;
    connection.execute_batch(include_str!("../schema.sql"))?;

    // Earlier scaffold databases may already have the initial matches table.
    ensure_column(&connection, "matches", "second_half_score_raw", "TEXT")?;
    ensure_column(&connection, "matches", "second_half_home_goals", "INTEGER")?;
    ensure_column(&connection, "matches", "second_half_away_goals", "INTEGER")?;
    ensure_column(&connection, "matches", "total_goals_group", "TEXT")?;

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
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('matches','odds','source_fields','import_quarantine','import_runs')",
            [],
            |row| row.get(0),
        ).unwrap();

        assert_eq!(count, 5);
    }

    #[test]
    fn migrates_previous_matches_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.db");
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE matches (
                    match_id INTEGER PRIMARY KEY, source_row INTEGER UNIQUE,
                    match_date TEXT, kickoff TEXT, league TEXT, home_team TEXT,
                    away_team TEXT, ht_score_raw TEXT, ft_score_raw TEXT,
                    ht_home_goals INTEGER, ht_away_goals INTEGER,
                    ft_home_goals INTEGER, ft_away_goals INTEGER,
                    first_half_result TEXT, second_half_result TEXT,
                    full_time_result TEXT, total_goals INTEGER,
                    both_teams_scored INTEGER, season TEXT
                );",
            )
            .unwrap();
        drop(connection);

        initialize(&path).unwrap();
        let connection = Connection::open(path).unwrap();
        let count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('matches')
             WHERE name IN ('second_half_score_raw','second_half_home_goals','second_half_away_goals')",
            [],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(count, 3);
    }
}
