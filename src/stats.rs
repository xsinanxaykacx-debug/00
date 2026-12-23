use anyhow::{ensure, Context, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

use crate::database;

#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    matches: i64,
    odds: i64,
    source_fields: i64,
    quarantined: i64,
}

fn table_count(connection: &Connection, table: &str) -> Result<i64> {
    let sql = format!("SELECT COUNT(*) FROM {table}");
    Ok(connection.query_row(&sql, [], |row| row.get(0))?)
}

fn print_distribution(connection: &Connection, title: &str, sql: &str) -> Result<()> {
    println!("\n{title}");
    let mut statement = connection.prepare(sql)?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;

    let mut any = false;
    for row in rows {
        let (label, count) = row?;
        println!("  {label:<24} {count:>12}");
        any = true;
    }
    if !any {
        println!("  (veri yok)");
    }
    Ok(())
}

pub fn report(path: &Path) -> Result<()> {
    let connection = database::open(path)
        .with_context(|| format!("Analiz veritabanı açılamadı: {}", path.display()))?;

    let has_matches: i64 = connection.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='matches'",
        [],
        |row| row.get(0),
    )?;
    ensure!(
        has_matches == 1,
        "Veritabanı şeması bulunamadı. Önce 'init' veya 'import' komutunu çalıştırın."
    );

    let counts = Counts {
        matches: table_count(&connection, "matches")?,
        odds: table_count(&connection, "odds")?,
        source_fields: table_count(&connection, "source_fields")?,
        quarantined: table_count(&connection, "import_quarantine")?,
    };

    let (first_date, last_date): (Option<String>, Option<String>) = connection.query_row(
        "SELECT MIN(match_date), MAX(match_date) FROM matches",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let (league_count, team_count): (i64, i64) = connection.query_row(
        "SELECT COUNT(DISTINCT league), COUNT(DISTINCT team)
         FROM (
             SELECT league, home_team AS team FROM matches
             UNION
             SELECT league, away_team AS team FROM matches
         )",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let (with_ft_score, with_total_goals): (i64, i64) = connection.query_row(
        "SELECT
            SUM(CASE WHEN ft_home_goals IS NOT NULL AND ft_away_goals IS NOT NULL THEN 1 ELSE 0 END),
            SUM(CASE WHEN total_goals IS NOT NULL THEN 1 ELSE 0 END)
         FROM matches",
        [],
        |row| {
            Ok((
                row.get::<_, Option<i64>>(0)?.unwrap_or(0),
                row.get::<_, Option<i64>>(1)?.unwrap_or(0),
            ))
        },
    )?;
    let market_count: i64 =
        connection.query_row("SELECT COUNT(DISTINCT market) FROM odds", [], |row| {
            row.get(0)
        })?;

    println!("EXOR ANALYTICS — VERİTABANI RAPORU");
    println!("Dosya                 : {}", path.display());
    println!("Maç sayısı            : {:>12}", counts.matches);
    println!("Oran kaydı            : {:>12}", counts.odds);
    println!("Kaynak alan kaydı     : {:>12}", counts.source_fields);
    println!("Karantina kaydı       : {:>12}", counts.quarantined);
    println!("Lig sayısı            : {:>12}", league_count);
    println!("Takım sayısı          : {:>12}", team_count);
    println!("Market sayısı         : {:>12}", market_count);
    println!(
        "Tarih aralığı         : {} — {}",
        first_date.as_deref().unwrap_or("yok"),
        last_date.as_deref().unwrap_or("yok")
    );
    if counts.matches > 0 {
        println!(
            "MS skor kapsaması     : {:>11.2}%",
            with_ft_score as f64 * 100.0 / counts.matches as f64
        );
        println!(
            "Gol toplamı kapsaması : {:>11.2}%",
            with_total_goals as f64 * 100.0 / counts.matches as f64
        );
    }

    print_distribution(
        &connection,
        "MAÇ SONUCU DAĞILIMI",
        "SELECT COALESCE(full_time_result, '(boş)'), COUNT(*)
         FROM matches GROUP BY full_time_result
         ORDER BY CASE full_time_result WHEN '1' THEN 1 WHEN 'X' THEN 2 WHEN '2' THEN 3 ELSE 4 END",
    )?;
    print_distribution(
        &connection,
        "KAYNAK TGOL GRUPLARI",
        "SELECT COALESCE(total_goals_group, '(boş)'), COUNT(*)
         FROM matches GROUP BY total_goals_group
         ORDER BY total_goals_group",
    )?;
    print_distribution(
        &connection,
        "EN ÇOK KAYIT BULUNAN İLK 30 MARKET",
        "SELECT market, COUNT(*)
         FROM odds GROUP BY market ORDER BY COUNT(*) DESC, market LIMIT 30",
    )?;
    print_distribution(
        &connection,
        "KARANTİNA NEDENLERİ",
        "SELECT COALESCE(field_name, '(satır)'), COUNT(*)
         FROM import_quarantine GROUP BY field_name ORDER BY COUNT(*) DESC, field_name",
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_empty_initialized_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stats.db");
        database::initialize(&path).unwrap();

        let connection = database::open(&path).unwrap();
        let counts = Counts {
            matches: table_count(&connection, "matches").unwrap(),
            odds: table_count(&connection, "odds").unwrap(),
            source_fields: table_count(&connection, "source_fields").unwrap(),
            quarantined: table_count(&connection, "import_quarantine").unwrap(),
        };

        assert_eq!(counts, Counts::default());
    }
}


/// Checks an existing SQLite database without opening it for writes.
pub fn check(path: &Path) -> Result<()> {
    ensure!(
        path.is_file(),
        "Veritabanı dosyası bulunamadı: {}",
        path.display()
    );

    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .with_context(|| format!("Veritabanı salt okunur açılamadı: {}", path.display()))?;

    connection.busy_timeout(std::time::Duration::from_secs(30))?;

    println!("EXOR ANALYTICS — SALT OKUNUR VERİTABANI KONTROLÜ");
    println!("Dosya: {}", path.display());

    let mut integrity_statement = connection.prepare("PRAGMA integrity_check")?;
    let integrity_rows = integrity_statement.query_map([], |row| row.get::<_, String>(0))?;
    let mut integrity_ok = true;
    for row in integrity_rows {
        let message = row?;
        println!("INTEGRITY: {message}");
        if message != "ok" {
            integrity_ok = false;
        }
    }
    ensure!(integrity_ok, "SQLite integrity_check hata bildirdi.");

    println!("\nTABLOLAR VE İNDEKSLER");
    let mut statement = connection.prepare(
        "SELECT type, name, tbl_name
         FROM sqlite_master
         WHERE type IN ('table', 'index')
           AND name NOT LIKE 'sqlite_%'
         ORDER BY type, name",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;

    let mut table_count = 0usize;
    let mut index_count = 0usize;
    for row in rows {
        let (kind, name, table) = row?;
        println!("{kind:<7} {name} (tablo: {table})");
        match kind.as_str() {
            "table" => table_count += 1,
            "index" => index_count += 1,
            _ => {}
        }
    }

    println!("\nTOPLAM: {table_count} tablo, {index_count} indeks");
    println!("DURUM: BAŞARILI — salt okunur kontrol tamamlandı");
    Ok(())
}
