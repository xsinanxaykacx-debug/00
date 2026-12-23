use anyhow::{bail, ensure, Context, Result};
use csv::{ReaderBuilder, StringRecord};
use rusqlite::{params, Transaction};
use std::{collections::HashMap, fs::File, path::Path};

const META_HEADERS: [&str; 21] = [
    "Tarih",
    "Saat",
    "Lig",
    "Ev Sahibi",
    "Deplasman",
    "1y Skor",
    "2y Skor",
    "Ms Skor",
    "1y EvGol",
    "1y DepGol",
    "2y EvGol",
    "2y DepGol",
    "Ms EvGol",
    "Ms DepGol",
    "1YS",
    "2YS",
    "MSS",
    "KGVY",
    "Tgol",
    "TÇ",
    "MS2,5AÜ",
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct MarketColumn {
    index: usize,
    market: String,
    outcome: String,
}

#[derive(Debug)]
struct CsvSchema {
    indexes: HashMap<String, usize>,
    markets: Vec<MarketColumn>,
}

impl CsvSchema {
    fn index(&self, name: &str) -> usize {
        *self.indexes.get(name).expect("validated CSV header")
    }
}

fn normalize_result(value: &str) -> Option<&'static str> {
    match value.trim() {
        "1" => Some("1"),
        "0" => Some("X"),
        "2" => Some("2"),
        _ => None,
    }
}

fn parse_optional_i64(value: &str) -> Option<i64> {
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        value.parse::<i64>().ok().filter(|number| *number >= 0)
    }
}

fn parse_score(value: &str) -> Option<(i64, i64)> {
    let (home, away) = value.trim().split_once('-')?;
    let home = home.trim().parse::<i64>().ok()?;
    let away = away.trim().parse::<i64>().ok()?;
    if home < 0 || away < 0 {
        return None;
    }
    Some((home, away))
}

fn parse_odd(value: &str) -> Option<f64> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let normalized = value.replace(',', ".");
    let odd = normalized.parse::<f64>().ok()?;
    if odd.is_finite() && odd > 1.0 {
        Some(odd)
    } else {
        None
    }
}

// Tgol is a source classification, not a betting-market price and not a
// replacement for the numeric total_goals value calculated from the score.
fn parse_total_goals_group(value: &str) -> Option<&'static str> {
    match value.trim().replace(' ', "").as_str() {
        "1" | "01" => Some("TG01"),
        "23" => Some("TG23"),
        "45" => Some("TG45"),
        "6+" => Some("TG6+"),
        _ => None,
    }
}

fn group_from_total(goals: i64) -> &'static str {
    match goals {
        0..=1 => "TG01",
        2..=3 => "TG23",
        4..=5 => "TG45",
        _ => "TG6+",
    }
}

fn parse_date(value: &str) -> Option<String> {
    let value = value.trim();
    for format in ["%d/%m/%Y", "%Y-%m-%d", "%d.%m.%Y"] {
        if let Ok(date) = chrono::NaiveDate::parse_from_str(value, format) {
            return Some(date.format("%Y-%m-%d").to_string());
        }
    }
    None
}

fn validate_headers(headers: &StringRecord) -> Result<CsvSchema> {
    // The CSV header row is the source of truth. Metadata fields are located
    // by name, never by a hard-coded column position.
    let mut indexes = HashMap::with_capacity(headers.len());
    for (index, raw_header) in headers.iter().enumerate() {
        let header = raw_header.trim();
        if header.is_empty() {
            bail!("{} numaralı CSV kolonunun başlığı boş.", index + 1);
        }
        if indexes.insert(header.to_owned(), index).is_some() {
            bail!("CSV içinde yinelenen kolon başlığı var: '{}'. İçe aktarma durduruldu.", header);
        }
    }

    for required in META_HEADERS {
        if !indexes.contains_key(required) {
            bail!("DATA.csv içinde zorunlu başlık bulunamadı: '{}'. İçe aktarma durduruldu.", required);
        }
    }

    let mut markets = Vec::new();
    for (index, raw_header) in headers.iter().enumerate() {
        let header = raw_header.trim();
        if META_HEADERS.contains(&header) {
            continue;
        }
        let (market, outcome) = header.split_once('|').with_context(|| {
            format!("{} numaralı kolon market başlığı değil: '{}'", index + 1, header)
        })?;
        if market.trim().is_empty() || outcome.trim().is_empty() {
            bail!("{} numaralı market kolonunun marketi veya sonucu boş: '{}'.", index + 1, header);
        }
        markets.push(MarketColumn {
            index,
            market: market.trim().to_owned(),
            outcome: outcome.trim().to_owned(),
        });
    }

    if markets.is_empty() {
        bail!("DATA.csv içinde 'Market | Sonuç' biçiminde oran kolonu bulunamadı.");
    }

    Ok(CsvSchema { indexes, markets })
}

fn quarantine(
    tx: &Transaction<'_>,
    source_row: i64,
    field: &str,
    raw: &str,
    reason: &str,
) -> Result<()> {
    tx.execute(
        "INSERT INTO import_quarantine(source_row, field_name, raw_value, reason) VALUES (?1, ?2, ?3, ?4)",
        params![source_row, field, raw, reason],
    )?;
    Ok(())
}

fn import_record(
    tx: &Transaction<'_>,
    record: &StringRecord,
    schema: &CsvSchema,
    source_row: i64,
    match_stmt: &mut rusqlite::Statement<'_>,
    odds_stmt: &mut rusqlite::Statement<'_>,
    source_stmt: &mut rusqlite::Statement<'_>,
) -> Result<(u64, u64)> {
    let get = |field: &str| record.get(schema.index(field)).unwrap_or("").trim();

    let date_raw = get("Tarih");
    let date = match parse_date(date_raw) {
        Some(value) => value,
        None => {
            if !date_raw.is_empty() {
                quarantine(
                    tx,
                    source_row,
                    "Tarih",
                    date_raw,
                    "Tarih dd/MM/yyyy, yyyy-MM-dd veya dd.MM.yyyy biçiminde çözümlenemedi",
                )?;
            }
            date_raw.to_owned()
        }
    };

    let ht_score = get("1y Skor");
    let second_score = get("2y Skor");
    let ft_score = get("Ms Skor");
    let (ht_home, ht_away) = parse_score(ht_score)
        .map(|(home, away)| (Some(home), Some(away)))
        .unwrap_or((None, None));
    let (second_home, second_away) = parse_score(second_score)
        .map(|(home, away)| (Some(home), Some(away)))
        .unwrap_or((None, None));
    let (ft_home, ft_away) = parse_score(ft_score)
        .map(|(home, away)| (Some(home), Some(away)))
        .unwrap_or((None, None));

    for (field, raw) in [
        ("1y Skor", ht_score),
        ("2y Skor", second_score),
        ("Ms Skor", ft_score),
    ] {
        if !raw.is_empty() && parse_score(raw).is_none() {
            quarantine(
                tx,
                source_row,
                field,
                raw,
                "Skor ev-deplasman sayısal biçiminde değil",
            )?;
        }
    }

    let goal_fields = [
        "1y EvGol",
        "1y DepGol",
        "2y EvGol",
        "2y DepGol",
        "Ms EvGol",
        "Ms DepGol",
    ];
    let goal_values: Vec<Option<i64>> = goal_fields
        .iter()
        .map(|field| parse_optional_i64(get(field)))
        .collect();
    for (offset, field) in goal_fields.iter().enumerate() {
        let raw = get(field);
        if !raw.is_empty() && goal_values[offset].is_none() {
            quarantine(tx, source_row, field, raw, "Gol alanı tam sayıya çevrilemedi")?;
        }
    }

    let result_values = ["1YS", "2YS", "MSS"];
    let mut normalized_results = Vec::with_capacity(3);
    for field in result_values {
        let raw = get(field);
        let normalized = normalize_result(raw);
        if !raw.is_empty() && normalized.is_none() {
            quarantine(tx, source_row, field, raw, "Sonuç kodu 1, 0 veya 2 değil")?;
        }
        normalized_results.push(normalized);
    }

    let btts = match get("KGVY").to_uppercase().as_str() {
        "VAR" => Some(1_i64),
        "YOK" => Some(0_i64),
        "" => None,
        _ => {
            quarantine(tx, source_row, "KGVY", get("KGVY"), "VAR/YOK dışında değer")?;
            None
        }
    };

    // The numeric full-time goal columns are authoritative when present.
    // Fall back to the parsed full-time score independently for each side.
    let ft_home_goals = goal_values[4].or(ft_home);
    let ft_away_goals = goal_values[5].or(ft_away);
    let total_goals = match (ft_home_goals, ft_away_goals) {
        (Some(home), Some(away)) => Some(home + away),
        _ => None,
    };

    let raw_tgol = get("Tgol");
    let total_goals_group = parse_total_goals_group(raw_tgol);
    if !raw_tgol.is_empty() && total_goals_group.is_none() {
        quarantine(
            tx,
            source_row,
            "Tgol",
            raw_tgol,
            "Tgol değeri 1, 01, 23, 45 veya 6+ değil",
        )?;
    }
    if let (Some(source_group), Some(score_total)) = (total_goals_group, total_goals) {
        let score_group = group_from_total(score_total);
        if source_group != score_group {
            quarantine(
                tx, source_row, "Tgol", raw_tgol,
                &format!("Tgol sınıfı skorla uyuşmuyor: kaynak={source_group}, skor={score_group} ({score_total} gol)"),
            )?;
        }
    }

    // Prefer the explicit numeric goal columns. If one is empty, derive only
    // that half's values from its score field; never substitute a full-time score.
    let ht_home_goals = goal_values[0].or(ht_home);
    let ht_away_goals = goal_values[1].or(ht_away);
    let second_half_home_goals = goal_values[2].or(second_home);
    let second_half_away_goals = goal_values[3].or(second_away);

    match_stmt.execute(params![
        source_row,
        date,
        get("Saat"),
        get("Lig"),
        get("Ev Sahibi"),
        get("Deplasman"),
        ht_score,
        second_score,
        ft_score,
        ht_home_goals,
        ht_away_goals,
        second_half_home_goals,
        second_half_away_goals,
        ft_home_goals,
        ft_away_goals,
        normalized_results[0],
        normalized_results[1],
        normalized_results[2],
        total_goals,
        total_goals_group,
        btts
    ])?;
    let match_id = tx.last_insert_rowid();

    let mut source_count = 0_u64;
    for (index, field) in [
        ("1YS", "1YS_raw"),
        ("2YS", "2YS_raw"),
        ("MSS", "MSS_raw"),
        ("KGVY", "KGVY"),
        ("Tgol", "Tgol"),
        ("TÇ", "TÇ"),
        ("MS2,5AÜ", "MS2,5AÜ"),
    ] {
        let raw = get(index);
        if !raw.is_empty() {
            source_stmt.execute(params![match_id, field, raw])?;
            source_count += 1;
        }
    }

    let mut odds_count = 0_u64;
    for market in &schema.markets {
        let raw = record.get(market.index).unwrap_or("").trim();
        if raw.is_empty() {
            continue;
        }
        match parse_odd(raw) {
            Some(odd) => {
                odds_stmt.execute(params![match_id, market.market, market.outcome, odd])?;
                odds_count += 1;
            }
            None => quarantine(
                tx,
                source_row,
                &format!("{} | {}", market.market, market.outcome),
                raw,
                "Oran sayısal değil veya 1.00'dan büyük değil",
            )?,
        }
    }
    Ok((odds_count, source_count))
}

pub fn import_csv(csv_path: &Path, db_path: &Path) -> Result<()> {
    // Ensure schema and parent directory exist even if the user runs import directly.
    crate::database::initialize(db_path)?;

    let file =
        File::open(csv_path).with_context(|| format!("CSV açılamadı: {}", csv_path.display()))?;
    let mut reader = ReaderBuilder::new()
        .delimiter(b';')
        .has_headers(true)
        .flexible(true)
        .from_reader(file);
    let headers = reader.headers()?.clone();
    let schema = validate_headers(&headers)?;

    let mut connection = crate::database::open(db_path)?;
    let existing: i64 =
        connection.query_row("SELECT COUNT(*) FROM matches", [], |row| row.get(0))?;
    if existing > 0 {
        bail!("Veritabanında zaten {existing} maç var. Yinelenen aktarımı önlemek için içe aktarma durduruldu. Yeniden içe aktarma için ayrı/boş DB kullanın.");
    }

    let tx = connection.transaction()?;
    let mut match_stmt = tx.prepare(
        "INSERT INTO matches(source_row,match_date,kickoff,league,home_team,away_team,
         ht_score_raw,second_half_score_raw,ft_score_raw,ht_home_goals,ht_away_goals,
         second_half_home_goals,second_half_away_goals,ft_home_goals,ft_away_goals,
         first_half_result,second_half_result,full_time_result,total_goals,total_goals_group,both_teams_scored)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)"
    )?;
    let mut odds_stmt =
        tx.prepare("INSERT INTO odds(match_id,market,outcome,odd) VALUES (?1,?2,?3,?4)")?;
    let mut source_stmt =
        tx.prepare("INSERT INTO source_fields(match_id,field_name,raw_value) VALUES (?1,?2,?3)")?;

    let mut matches = 0_u64;
    let mut skipped_rows = 0_u64;
    let mut odds = 0_u64;
    let mut source_fields = 0_u64;
    for (index, result) in reader.records().enumerate() {
        let source_row = (index + 2) as i64;
        let record = result.with_context(|| format!("CSV satır {source_row} okunamadı"))?;
        if record.len() != headers.len() {
            let raw = record.iter().collect::<Vec<_>>().join(" | ");
            quarantine(
                &tx,
                source_row,
                "__ROW__",
                &raw,
                &format!(
                    "Kolon sayısı hatalı: beklenen {}, bulunan {}",
                    headers.len(),
                    record.len()
                ),
            )?;
            skipped_rows += 1;
            continue;
        }
        let (row_odds, row_source) = import_record(
            &tx,
            &record,
            &schema,
            source_row,
            &mut match_stmt,
            &mut odds_stmt,
            &mut source_stmt,
        )?;
        matches += 1;
        odds += row_odds;
        source_fields += row_source;
        if matches % 10_000 == 0 {
            println!("Aktarılan maç: {matches} | oran: {odds} | atlanan satır: {skipped_rows}");
        }
    }

    drop(source_stmt);
    drop(odds_stmt);
    drop(match_stmt);
    tx.execute(
        "INSERT INTO import_runs(source_file,match_count,odds_count,source_field_count) VALUES (?1,?2,?3,?4)",
        params![
            csv_path.file_name().and_then(|value| value.to_str()).unwrap_or("DATA.csv"),
            matches, odds, source_fields
        ],
    )?;
    tx.commit()?;

    let quarantined: i64 =
        connection.query_row("SELECT COUNT(*) FROM import_quarantine", [], |row| {
            row.get(0)
        })?;
    println!("İçe aktarma tamamlandı.");
    println!("Maç: {matches}");
    println!("Oran: {odds}");
    println!("Ek kaynak alanı: {source_fields}");
    println!("Atlanan bozuk satır: {skipped_rows}");
    println!("Karantina kaydı: {quarantined}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_comma_decimal_odds_and_ignores_empty_cells() {
        assert_eq!(parse_odd("2,70"), Some(2.70));
        assert_eq!(parse_odd("1.05"), Some(1.05));
        assert_eq!(parse_odd(""), None);
        assert_eq!(parse_odd("1,00"), None);
        assert_eq!(parse_odd("VAR"), None);
    }

    #[test]
    fn maps_result_codes() {
        assert_eq!(normalize_result("1"), Some("1"));
        assert_eq!(normalize_result("0"), Some("X"));
        assert_eq!(normalize_result("2"), Some("2"));
        assert_eq!(normalize_result("VAR"), None);
    }

    #[test]
    fn parses_scores() {
        assert_eq!(parse_score("1-2"), Some((1, 2)));
        assert_eq!(parse_score(" 0-0 "), Some((0, 0)));
        assert_eq!(parse_score("-1-0"), None);
        assert_eq!(parse_score("1--2"), None);
        assert_eq!(parse_score("1.Şub"), None);
        assert_eq!(parse_optional_i64("-1"), None);
        assert_eq!(parse_optional_i64("0"), Some(0));
    }

    #[test]
    fn maps_source_tgol_codes_without_deriving_them_from_score() {
        assert_eq!(parse_total_goals_group("1"), Some("TG01"));
        assert_eq!(parse_total_goals_group("01"), Some("TG01"));
        assert_eq!(parse_total_goals_group("23"), Some("TG23"));
        assert_eq!(parse_total_goals_group("45"), Some("TG45"));
        assert_eq!(parse_total_goals_group("6+"), Some("TG6+"));
        assert_eq!(parse_total_goals_group(" 6 + "), Some("TG6+"));
        assert_eq!(parse_total_goals_group("2-3"), None);
        assert_eq!(parse_total_goals_group(""), None);
    }

    #[test]
    fn classifies_numeric_score_total_at_all_boundaries() {
        assert_eq!(group_from_total(0), "TG01");
        assert_eq!(group_from_total(1), "TG01");
        assert_eq!(group_from_total(2), "TG23");
        assert_eq!(group_from_total(3), "TG23");
        assert_eq!(group_from_total(4), "TG45");
        assert_eq!(group_from_total(5), "TG45");
        assert_eq!(group_from_total(6), "TG6+");
        assert_eq!(group_from_total(12), "TG6+");
    }

    #[test]
    fn parses_market_header_without_inventing_missing_outcomes() {
        let header = "Deplasman 4,5 Alt/Üst | Üst";
        let (market, outcome) = header.split_once(" | ").unwrap();
        assert_eq!(market, "Deplasman 4,5 Alt/Üst");
        assert_eq!(outcome, "Üst");
    }

    #[test]
    fn locates_metadata_and_market_columns_by_header_name() {
        let mut headers = StringRecord::new();
        headers.push_field("Maç Sonucu | 1");
        for field in META_HEADERS.iter().rev() {
            headers.push_field(field);
        }
        headers.push_field("Çifte Şans | 1-X");

        let schema = validate_headers(&headers).unwrap();

        assert_eq!(schema.index("Tarih"), 21);
        assert_eq!(schema.index("Lig"), 19);
        assert_eq!(schema.markets.len(), 2);
        assert_eq!(schema.markets[0].index, 0);
        assert_eq!(schema.markets[0].market, "Maç Sonucu");
        assert_eq!(schema.markets[0].outcome, "1");
        assert_eq!(schema.markets[1].index, 22);
    }

    #[test]
    fn parses_supported_date_formats() {
        assert_eq!(parse_date("23/12/2026").as_deref(), Some("2026-12-23"));
        assert_eq!(parse_date("2026-12-23").as_deref(), Some("2026-12-23"));
        assert_eq!(parse_date("23.12.2026").as_deref(), Some("2026-12-23"));
    }
}


/// Read-only comparison of the source CSV and an existing SQLite import.
pub fn audit_csv(csv_path: &Path, db_path: &Path) -> Result<()> {
    use rusqlite::OpenFlags;

    let file = File::open(csv_path)
        .with_context(|| format!("CSV açılamadı: {}", csv_path.display()))?;
    let mut reader = ReaderBuilder::new()
        .delimiter(b';')
        .has_headers(true)
        .flexible(true)
        .from_reader(file);
    let headers = reader.headers()?.clone();
    let schema = validate_headers(&headers)?;

    let mut rows = 0_u64;
    let mut malformed_rows = 0_u64;
    let mut valid_odds = 0_u64;
    let mut blank_odds = 0_u64;
    let mut rejected_odds = 0_u64;

    for (index, result) in reader.records().enumerate() {
        let source_row = index + 2;
        let record = result.with_context(|| format!("CSV satır {source_row} okunamadı"))?;
        rows += 1;
        if record.len() != headers.len() {
            malformed_rows += 1;
            continue;
        }
        for market in &schema.markets {
            let raw = record.get(market.index).unwrap_or("").trim();
            if raw.is_empty() {
                blank_odds += 1;
            } else if parse_odd(raw).is_some() {
                valid_odds += 1;
            } else {
                rejected_odds += 1;
            }
        }
    }

    let connection = rusqlite::Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ).with_context(|| format!("Veritabanı salt okunur açılamadı: {}", db_path.display()))?;

    let db_matches: i64 = connection.query_row("SELECT COUNT(*) FROM matches", [], |r| r.get(0))?;
    let db_odds: i64 = connection.query_row("SELECT COUNT(*) FROM odds", [], |r| r.get(0))?;
    let db_min_row: Option<i64> = connection.query_row("SELECT MIN(source_row) FROM matches", [], |r| r.get(0))?;
    let db_max_row: Option<i64> = connection.query_row("SELECT MAX(source_row) FROM matches", [], |r| r.get(0))?;
    let db_quarantine: i64 = connection.query_row("SELECT COUNT(*) FROM import_quarantine", [], |r| r.get(0))?;

    let match_count_ok = db_matches == rows as i64 && malformed_rows == 0;
    let odds_count_ok = db_odds == valid_odds as i64;
    let source_rows_ok = if rows == 0 {
        db_matches == 0
    } else {
        db_min_row == Some(2) && db_max_row == Some(rows as i64 + 1)
    };

    println!("EXOR ANALYTICS — CSV / SQLITE VERİ HAZIRLIK DENETİMİ");
    println!("CSV kolon sayısı    : {}", headers.len());
    println!("Metadata kolonu     : {}", META_HEADERS.len());
    println!("Market/oran kolonu  : {}", schema.markets.len());
    println!("CSV veri satırı     : {rows}");
    println!("Bozuk kolonlu satır : {malformed_rows}");
    println!("Geçerli oran hücresi: {valid_odds}");
    println!("Boş oran hücresi    : {blank_odds}");
    println!("Reddedilen oran     : {rejected_odds}");
    println!("SQLite maç          : {db_matches} [{}]", if match_count_ok { "OK" } else { "UYUŞMAZ" });
    println!("SQLite oran         : {db_odds} [{}]", if odds_count_ok { "OK" } else { "UYUŞMAZ" });
    println!("SQLite kaynak satır : {:?} — {:?} [{}]", db_min_row, db_max_row, if source_rows_ok { "OK" } else { "UYUŞMAZ" });
    println!("SQLite karantina    : {db_quarantine}");

    let all_ok = headers.len() == META_HEADERS.len() + 233
        && malformed_rows == 0
        && match_count_ok
        && odds_count_ok
        && source_rows_ok;
    ensure!(all_ok, "CSV / SQLite denetimi başarısız. Kaynak veya veritabanı sayımları uyuşmuyor.");
    println!("\nDURUM: BAŞARILI — CSV ve SQLite kayıt sayıları eşleşiyor.");
    Ok(())
}
