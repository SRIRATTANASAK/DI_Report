//! CpkDiReport Phase 1: import weekly SPC files, select H -> J -> N, store in SQLite.
//! Index values are stored exactly as read from the source files.
mod ingest;
mod report;
mod schema;
mod xlsx;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
pub struct Config {
    pub data_root: PathBuf,
    pub year: i32,
    pub db_path: PathBuf,
    pub min_samples: f64,
}

#[derive(Parser)]
#[command(version, about = "Cpk/DI weekly data import")]
struct Cli {
    /// Path of config.toml
    #[arg(long, global = true, default_value = "config.toml")]
    config: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Import one week (--week LW01) or every week (--all)
    Ingest {
        #[arg(long, conflicts_with = "all")]
        week: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// Counts per week, aliases used and all warnings
    Status,
    /// Check database consistency; exit code 1 on failure
    Verify,
}

fn open(cfg: &Config) -> Result<Connection> {
    if let Some(dir) = cfg.db_path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let db = Connection::open(&cfg.db_path).with_context(|| format!("open {}", cfg.db_path.display()))?;
    db.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
    db.execute_batch(schema::SCHEMA)?;
    let old: Option<String> = db
        .query_row("SELECT value FROM settings WHERE key='min_samples'", [], |r| r.get(0))
        .optional()?;
    let new = cfg.min_samples.to_string();
    if old.as_deref() != Some(new.as_str()) {
        db.execute("INSERT OR REPLACE INTO settings VALUES ('min_samples', ?1)", params![new])?;
        let weeks = db
            .prepare("SELECT week_id FROM dim_week")?
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for w in weeks {
            ingest::rebuild_excluded(&db, &w)?;
        }
    }
    Ok(db)
}

fn load_config(path: &Path) -> Result<Config> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let mut cfg: Config = toml::from_str(&text)?;
    if cfg.db_path.is_relative() {
        cfg.db_path = path.parent().unwrap_or(Path::new(".")).join(&cfg.db_path);
    }
    // The source tree is read-only: refuse to put the database inside it.
    let norm = |p: &Path| std::path::absolute(p).map(|p| PathBuf::from(p.to_string_lossy().to_lowercase()));
    if norm(&cfg.db_path)?.starts_with(norm(&cfg.data_root)?) {
        bail!("db_path must not be inside data_root");
    }
    Ok(cfg)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let cfg = load_config(&cli.config)?;
    match cli.command {
        Command::Ingest { week, all } => {
            let weeks = match (week, all) {
                (Some(w), false) => {
                    vec![ingest::parse_week(&w).with_context(|| format!("bad week '{w}', use LW01..LW53"))?]
                }
                (None, true) => ingest::list_weeks(&cfg)?,
                _ => bail!("use either --week LWxx or --all"),
            };
            let total = std::time::Instant::now();
            let mut db = open(&cfg)?;
            ingest::load_parameters(&mut db, &cfg)?;
            for w in &weeks {
                let r = ingest::ingest_week(&mut db, &cfg, *w)?;
                println!(
                    "{}: imported={} skipped_unchanged={} skipped_files={} time={:.2}s",
                    r.week_id, r.imported, r.unchanged, r.skipped, r.seconds
                );
            }
            db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
            println!("TOTAL weeks={} time={:.2}s", weeks.len(), total.elapsed().as_secs_f64());
        }
        Command::Status => report::status(&open(&cfg)?)?,
        Command::Verify => {
            if !report::verify(&open(&cfg)?)? {
                std::process::exit(1);
            }
        }
    }
    Ok(())
}
