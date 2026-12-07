//! CpkDiReport — Phase 2A + 2B (CLI + eframe GUI).

mod formula;
mod gui;
mod import_db;
mod ingest;
mod report;
mod schema;
mod xlsx;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use rusqlite::Connection;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize)]
struct Config {
    data_root: PathBuf,
    year: Option<i64>,
    db_path: PathBuf,
    min_samples: Option<i64>,
    min_samples_jn: Option<i64>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            data_root: PathBuf::from(r"D:\OpenBot\001_Deliverable\DI_Data"),
            year: Some(2026),
            db_path: PathBuf::from("data/cpk.db"),
            min_samples: Some(25),
            min_samples_jn: Some(25),
        }
    }
}

#[derive(Parser)]
#[command(name = "CpkDiReport", about = "SPC Cpk & DI Summary System (CLI + GUI)")]
struct Cli {
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    Ingest {
        #[arg(long)]
        year: Option<i64>,
        #[arg(long)]
        week: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        from: Option<i64>,
    },
    Import {
        #[arg(long)]
        from_db: Option<PathBuf>,
        #[arg(long)]
        comparison: Option<PathBuf>,
    },
    Formula {
        #[command(subcommand)]
        sub: FormulaCmd,
    },
    Status,
    Verify,
    Vacuum,
}

#[derive(Subcommand)]
enum FormulaCmd {
    List,
    Add {
        #[arg(long)]
        name: String,
        #[arg(long)]
        expr: String,
        #[arg(long)]
        model: Option<String>,
    },
    Set {
        #[arg(long)]
        name: String,
        #[arg(long)]
        expr: String,
    },
    Disable {
        #[arg(long)]
        name: String,
    },
    Test {
        #[arg(long)]
        name: String,
        #[arg(long, default_value_t = 10)]
        rows: usize,
    },
}

fn load_config(explicit: Option<&Path>) -> (Config, PathBuf) {
    if let Some(p) = explicit {
        if let Ok(txt) = std::fs::read_to_string(p) {
            if let Ok(cfg) = toml::from_str::<Config>(&txt) {
                let base = p.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
                return (cfg, base);
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("config.toml");
            if let Ok(txt) = std::fs::read_to_string(&p) {
                if let Ok(cfg) = toml::from_str::<Config>(&txt) {
                    return (cfg, dir.to_path_buf());
                }
            }
        }
    }
    let cwd_cfg = PathBuf::from("config.toml");
    if let Ok(txt) = std::fs::read_to_string(&cwd_cfg) {
        if let Ok(cfg) = toml::from_str::<Config>(&txt) {
            return (cfg, PathBuf::from("."));
        }
    }
    (Config::default(), PathBuf::from("."))
}

fn resolve_db(cfg: &Config, base: &Path) -> PathBuf {
    if cfg.db_path.is_absolute() {
        cfg.db_path.clone()
    } else {
        base.join(&cfg.db_path)
    }
}

fn open_and_init_db(db_path: &Path, cfg: &Config) -> Result<Connection> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(db_path).with_context(|| format!("ไม่สามารถเปิดฐานข้อมูล: {}", db_path.display()))?;
    conn.execute_batch(schema::SCHEMA)?;
    conn.execute_batch(schema::COMPARISON_SCHEMA)?;
    if let Some(m) = cfg.min_samples {
        conn.execute("INSERT OR IGNORE INTO settings (key, value) VALUES ('min_samples', ?1)", [m.to_string()])?;
    }
    if let Some(m) = cfg.min_samples_jn {
        conn.execute("INSERT OR IGNORE INTO settings (key, value) VALUES ('min_samples_jn', ?1)", [m.to_string()])?;
    }
    formula::seed_system_formulas(&conn)?;
    Ok(conn)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let (cfg, base) = load_config(cli.config.as_deref());
    let db_path = resolve_db(&cfg, &base);

    let Some(cmd) = cli.cmd else {
        let _ = open_and_init_db(&db_path, &cfg)?;
        return gui::run_gui(db_path, cfg.data_root);
    };

    let mut conn = open_and_init_db(&db_path, &cfg)?;

    match cmd {
        Cmd::Ingest { year, week, all, from } => {
            let p_cnt = ingest::ingest_parameters(&mut conn, &cfg.data_root)?;
            println!("dim_parameters: {} rows", p_cnt);
            if all {
                let list = ingest::list_year_weeks(&cfg.data_root, None)?;
                let mut total = 0usize;
                for (y, w, _) in list {
                    if let Some(fy) = from {
                        if y < fy {
                            continue;
                        }
                    }
                    let (n, warns) = ingest::ingest_week(&mut conn, &cfg.data_root, y, &w)?;
                    total += n;
                    for wn in warns {
                        println!("WARN: {}", wn);
                    }
                }
                println!("ingest --all complete: {} raw rows", total);
            } else {
                let y = year.or(cfg.year).unwrap_or(2026);
                let w = week.context("ต้องระบุ --week เช่น LW01 หรือใช้ --all")?;
                let (n, warns) = ingest::ingest_week(&mut conn, &cfg.data_root, y, &w)?;
                for wn in warns {
                    println!("WARN: {}", wn);
                }
                println!("ingest {}/{} complete: {} raw rows", y, w, n);
            }
        }
        Cmd::Import { from_db, comparison } => {
            if let Some(src) = from_db {
                let (d, b, f) = import_db::import_from_master_db(&mut conn, &src, &db_path)?;
                println!("import --from-db: dim_parameters={}, batches={}, fact_spc_raw={}", d, b, f);
            }
            if let Some(comp) = comparison {
                let n = import_db::import_comparison_db(&mut conn, &comp, &db_path)?;
                println!("import --comparison: {} rows inserted", n);
            }
            conn.execute_batch("VACUUM;")?;
        }
        Cmd::Formula { sub } => match sub {
            FormulaCmd::List => {
                let mut stmt = conn.prepare(
                    "SELECT name, COALESCE(model,'Custom'), version, is_active, is_system, expression FROM formula_registry ORDER BY formula_id",
                )?;
                let rows = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, String>(5)?,
                    ))
                })?;
                for r in rows {
                    let (name, model, ver, act, sys, expr) = r?;
                    println!("{} [{}] v{} active={} sys={} => {}", name, model, ver, act, sys, expr);
                }
            }
            FormulaCmd::Add { name, expr, model } => {
                formula::add_formula(&conn, &name, &expr, model.as_deref(), None)?;
                println!("Added formula '{}'", name);
            }
            FormulaCmd::Set { name, expr } => {
                formula::set_formula(&mut conn, &name, &expr)?;
                println!("Updated formula '{}' (version+1)", name);
            }
            FormulaCmd::Disable { name } => {
                formula::set_formula_active(&conn, &name, false)?;
                println!("Disabled formula '{}'", name);
            }
            FormulaCmd::Test { name, rows } => {
                let expr_str: String = conn.query_row(
                    "SELECT expression FROM formula_registry WHERE name = ?1",
                    [&name],
                    |r| r.get(0),
                )?;
                let expr = formula::parse_expr(&expr_str)?;
                let mut stmt = conn.prepare(
                    "SELECT spc_channel, COALESCE(wol,0), COALESCE(col,0), COALESCE(cypress_ilimit,0), COALESCE(cypress_itarget,0)
                     FROM model_comparison LIMIT ?1",
                )?;
                let qrows = stmt.query_map([rows as i64], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, f64>(1)?,
                        r.get::<_, f64>(2)?,
                        r.get::<_, f64>(3)?,
                        r.get::<_, f64>(4)?,
                    ))
                })?;
                for r in qrows {
                    let (ch, wol, col, ilim, itar) = r?;
                    let mut vars = HashMap::new();
                    vars.insert("wol", wol);
                    vars.insert("col", col);
                    vars.insert("ilimit", ilim);
                    vars.insert("itarget", itar);
                    match formula::eval_expr(&expr, &vars) {
                        Ok(v) => println!("ch={} wol={:.4} col={:.4} => {:.9}", ch, wol, col, v),
                        Err(e) => println!("ch={} Error: {}", ch, e),
                    }
                }
            }
        },
        Cmd::Status => report::print_status(&conn)?,
        Cmd::Verify => report::run_verify(&conn)?,
        Cmd::Vacuum => {
            conn.execute_batch("VACUUM;")?;
            println!("VACUUM complete");
        }
    }
    Ok(())
}
