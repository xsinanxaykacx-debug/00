mod csv_inspect;
mod database;
mod importer;
mod stats;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "EXOR Analytics", version, about = "Maç ve oran analiz motoru")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// CSV başlıklarını, ayraç karakterini ve örnek satırları inceler.
    Inspect {
        #[arg(long, default_value = "DATA.csv")]
        csv: PathBuf,
        #[arg(long, default_value_t = 5)]
        sample: usize,
    },
    /// Analiz veritabanını ve tabloları oluşturur.
    Init {
        #[arg(long, default_value = "data/exor.db")]
        db: PathBuf,
    },
    /// DATA.csv başlıklarını okuyarak maç ve oran verilerini SQLite tablolarına aktarır.
    Import {
        #[arg(long, default_value = "DATA.csv")]
        csv: PathBuf,
        #[arg(long, default_value = "data/exor.db")]
        db: PathBuf,
    },
    /// İçe aktarılan maç, oran, market ve veri kalitesi özetini gösterir.
    Stats {
        #[arg(long, default_value = "data/exor.db")]
        db: PathBuf,
    },
    /// CSV ve SQLite veri sayılarını salt okunur karşılaştırır.
    Audit {
        #[arg(long, default_value = "DATA.csv")]
        csv: PathBuf,
        #[arg(long, default_value = "data/exor.db")]
        db: PathBuf,
    },
    /// Veritabanını salt okunur modda doğrular; tablo ve indeksleri listeler.
    Check {
        #[arg(long, default_value = "data/exor.db")]
        db: PathBuf,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Inspect { csv, sample } => csv_inspect::inspect(&csv, sample),
        Commands::Init { db } => {
            database::initialize(&db)?;
            println!("SQLite şeması hazır: {}", db.display());
            Ok(())
        }
        Commands::Import { csv, db } => importer::import_csv(&csv, &db),
        Commands::Stats { db } => stats::report(&db),
        Commands::Audit { csv, db } => importer::audit_csv(&csv, &db),
        Commands::Check { db } => stats::check(&db),
    }
}
