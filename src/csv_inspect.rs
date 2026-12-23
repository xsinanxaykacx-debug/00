use anyhow::{Context, Result};
use csv::{ReaderBuilder, StringRecord};
use std::{fs::File, io::Read, path::Path};

fn detect_delimiter(path: &Path) -> Result<u8> {
    let mut file =
        File::open(path).with_context(|| format!("CSV açılamadı: {}", path.display()))?;
    let mut buffer = [0_u8; 64 * 1024];
    let count = file.read(&mut buffer)?;
    let first_line = buffer[..count]
        .split(|byte| *byte == b'\n')
        .next()
        .unwrap_or_default();

    let candidates = [b',', b';', b'\t', b'|'];
    let delimiter = candidates
        .into_iter()
        .max_by_key(|candidate| {
            first_line
                .iter()
                .filter(|byte| **byte == *candidate)
                .count()
        })
        .unwrap_or(b',');

    Ok(delimiter)
}

pub fn inspect(path: &Path, sample_limit: usize) -> Result<()> {
    let delimiter = detect_delimiter(path)?;
    let file = File::open(path)?;
    let mut reader = ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .from_reader(file);

    let headers = reader
        .headers()
        .context("CSV başlık satırı okunamadı")?
        .clone();

    println!("Dosya: {}", path.display());
    println!(
        "Ayraç: {}",
        match delimiter {
            b',' => "virgül (,)",
            b';' => "noktalı virgül (;)",
            b'\t' => "TAB",
            b'|' => "pipe (|)",
            _ => "bilinmiyor",
        }
    );
    println!("Kolon sayısı: {}", headers.len());
    println!("\nKOLON BAŞLIKLARI");

    for (index, header) in headers.iter().enumerate() {
        println!("{:>3}. {}", index + 1, header);
    }

    println!("\nİLK {} KAYIT", sample_limit);
    let mut row_count: u64 = 0;

    for record in reader.records() {
        let record = record.context("CSV satırı ayrıştırılamadı")?;
        row_count += 1;

        if row_count <= sample_limit as u64 {
            print_record(&headers, &record);
        }
    }

    println!("\nToplam veri satırı: {}", row_count);
    Ok(())
}

fn print_record(headers: &StringRecord, record: &StringRecord) {
    println!("--- Satır ---");
    for (index, value) in record.iter().enumerate() {
        let name = headers.get(index).unwrap_or("<başlıksız>");
        let value = if value.len() > 120 {
            format!("{}...", value.chars().take(120).collect::<String>())
        } else {
            value.to_string()
        };
        println!("{}: {}", name, value);
    }
}
