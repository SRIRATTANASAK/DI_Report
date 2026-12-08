//! CpkDiReport — Phase 2A + 2B (CLI + eframe GUI).

mod formula;
mod gui;
mod import_db;
mod ingest;
mod oneoff_import;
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
pub struct Config {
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
    #[arg(long, global = true)]
    db: Option<PathBuf>,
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
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        year: Option<i64>,
        #[arg(long)]
        week: Option<String>,
        #[arg(long)]
        area: Option<String>,
        #[arg(long)]
        period: Option<String>,
        #[arg(long, default_value = "skip")]
        mode: String,
        #[arg(long, default_value = "auto")]
        csv_delimiter: String,
        #[arg(long, default_value = "auto")]
        encoding: String,
    },
    Formula {
        #[command(subcommand)]
        sub: FormulaCmd,
    },
    Status,
    Verify,
    Vacuum,
    Pivot {
        #[arg(long, default_value_t = 2026)]
        year: i64,
        #[arg(long, default_value = "LW01")]
        week: String,
        #[arg(long)]
        kind: String,
        #[arg(long)]
        cat_abc: bool,
    },
    Trend {
        #[arg(long, default_value_t = 2026)]
        year: i64,
        #[arg(long, default_value = "LW01")]
        from: String,
        #[arg(long, default_value = "LW52")]
        to: String,
        #[arg(long)]
        cat_abc: bool,
    },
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

pub fn validate_db(db_path: &Path) -> Result<()> {
    if !db_path.exists() {
        anyhow::bail!("ไม่พบไฟล์ฐานข้อมูล: {}", db_path.display());
    }
    let conn = Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .with_context(|| format!("ไม่สามารถเปิดไฟล์ฐานข้อมูล (ไม่ใช่ไฟล์ SQLite หรือไม่มีสิทธิ์อ่าน): {}", db_path.display()))?;
    conn.busy_timeout(std::time::Duration::from_millis(5000))?;
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .with_context(|| format!("ไฟล์ฐานข้อมูลเสียหายหรืออ่านไม่ได้: {}", db_path.display()))?;
    if integrity != "ok" {
        anyhow::bail!("ฐานข้อมูลไม่สมบูรณ์ (integrity_check = {}): {}", integrity, db_path.display());
    }
    for tbl in ["dim_parameters", "fact_spc_raw", "vw_summary_report", "model_comparison", "formula_registry"] {
        let cnt: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE name = ?1",
            [tbl],
            |r| r.get(0),
        )?;
        if cnt == 0 {
            anyhow::bail!("สคีมาฐานข้อมูลไม่รองรับ (ไม่พบ {}): {}", tbl, db_path.display());
        }
    }
    Ok(())
}

pub fn open_ro_db(db_path: &Path) -> Result<Connection> {
    validate_db(db_path)?;
    let conn = Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .with_context(|| format!("ไม่สามารถเปิดฐานข้อมูลแบบอ่านอย่างเดียว: {}", db_path.display()))?;
    conn.busy_timeout(std::time::Duration::from_millis(5000))?;
    Ok(conn)
}

pub fn open_and_init_db(db_path: &Path, cfg: &Config) -> Result<Connection> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(db_path).with_context(|| format!("ไม่สามารถเปิดฐานข้อมูล: {}", db_path.display()))?;
    conn.busy_timeout(std::time::Duration::from_millis(5000))?;
    conn.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA foreign_keys = ON;")?;
    let has_export: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='view' AND name IN ('v_export_summary','v_export_kpi_weekly','v_export_comparison')",
        [],
        |r| r.get(0),
    )?;
    let export_ok = has_export == 3
        && conn.query_row("SELECT COUNT(*) FROM v_export_summary", [], |r| r.get::<_, i64>(0)).is_ok();
    if !export_ok {
        conn.execute_batch(schema::EXPORT_VIEWS_SQL)?;
    }
    let has_dim: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='dim_parameters'",
        [],
        |r| r.get(0),
    )?;
    if has_dim == 0 {
        conn.execute_batch(schema::SCHEMA)?;
        conn.execute_batch(schema::COMPARISON_SCHEMA)?;
    } else {
        let has_pre_assy_upper: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM vw_summary_report WHERE Area = 'PRE-ASSY'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if has_pre_assy_upper > 0 {
            conn.execute_batch(schema::SCHEMA)?;
            conn.execute_batch(schema::EXPORT_VIEWS_SQL)?;
        }
    }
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
    let db_path = match cli.db {
        Some(p) => p,
        None => resolve_db(&cfg, &base),
    };

    let Some(cmd) = cli.cmd else {
        return gui::run_gui(db_path, cfg.data_root);
    };

    match cmd {
        Cmd::Status => {
            let conn = open_ro_db(&db_path)?;
            report::print_status(&conn)?;
            return Ok(());
        }
        Cmd::Verify => {
            let conn = open_ro_db(&db_path)?;
            report::run_verify(&conn)?;
            return Ok(());
        }
        Cmd::Pivot { year, week, kind, cat_abc } => {
            let conn = open_ro_db(&db_path)?;
            let tbl = report::query_area_pivot(&conn, year, &week, &kind, cat_abc)?;
            println!("=== {} ({}-{}) ===", tbl.title, year, week);
            println!("{}", tbl.headers.join(" | "));
            for r in &tbl.rows {
                println!("{}", r.join(" | "));
            }
            return Ok(());
        }
        Cmd::Trend { year, from, to, cat_abc } => {
            let conn = open_ro_db(&db_path)?;
            let targets = report::load_targets(&conn);
            let rows = report::query_trend(&conn, year, &from, &to, cat_abc, &targets)?;
            println!("=== Trend {} {}..{} ===", year, from, to);
            println!("LW | Ch | JEDEC% | AIAG% | DI% | d1% | d2% | d3% | %OOC | %Comment");
            for r in &rows {
                let ooc_s = r.ooc_pct.map(|v| format!("{:.3}", v)).unwrap_or_else(|| "—".into());
                let com_s = r.comment_pct.map(|v| format!("{:.3}", v)).unwrap_or_else(|| "—".into());
                println!(
                    "{} | {} | {:.2}{} | {:.2}{} | {:.2}{} | {:.2}{} | {:.2}{} | {:.2}{} | {}{} | {}{}",
                    r.week, r.channels,
                    r.jedec_pct, if r.ok_jedec { "✔" } else { "✖" },
                    r.aiag_pct, if r.ok_aiag { "✔" } else { "✖" },
                    r.di_pct, if r.ok_di { "✔" } else { "✖" },
                    r.d1_pct, if r.ok_d1 { "✔" } else { "✖" },
                    r.d2_pct, if r.ok_d2 { "✔" } else { "✖" },
                    r.d3_pct, if r.ok_d3 { "✔" } else { "✖" },
                    ooc_s, r.ok_ooc.map(|b| if b { "✔" } else { "✖" }).unwrap_or(""),
                    com_s, r.ok_comment.map(|b| if b { "✔" } else { "✖" }).unwrap_or(""),
                );
            }
            return Ok(());
        }
        _ => {}
    }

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
        Cmd::Import {
            from_db,
            comparison,
            file,
            year,
            week,
            area,
            period,
            mode,
            csv_delimiter,
            encoding,
        } => {
            if let Some(src) = from_db {
                let (d, b, f) = import_db::import_from_master_db(&mut conn, &src, &db_path)?;
                println!("import --from-db: dim_parameters={}, batches={}, fact_spc_raw={}", d, b, f);
            }
            if let Some(comp) = comparison {
                let n = import_db::import_comparison_db(&mut conn, &comp, &db_path)?;
                println!("import --comparison: {} rows inserted", n);
            }
            if let Some(f) = file {
                drop(conn);
                let delim = match csv_delimiter.to_ascii_lowercase().as_str() {
                    "auto" => 0u8,
                    "," | "comma" => b',',
                    ";" | "semicolon" => b';',
                    "tab" | "\\t" => b'\t',
                    "pipe" | "|" => b'|',
                    other => anyhow::bail!("ไม่รู้จัก --csv-delimiter: {}", other),
                };
                let enc = match encoding.to_ascii_lowercase().as_str() {
                    "auto" => oneoff_import::FileEncoding::Auto,
                    "utf-8" | "utf8" => oneoff_import::FileEncoding::Utf8,
                    "utf-16" | "utf16" | "utf-16le" => oneoff_import::FileEncoding::Utf16,
                    "tis-620" | "tis620" | "windows-874" => oneoff_import::FileEncoding::Tis620,
                    "ansi" | "windows-1252" => oneoff_import::FileEncoding::Ansi1252,
                    other => anyhow::bail!("ไม่รู้จัก --encoding: {}", other),
                };
                let policy = match mode.to_ascii_lowercase().as_str() {
                    "replace" => oneoff_import::DuplicatePolicy::Replace,
                    "skip" => oneoff_import::DuplicatePolicy::Skip,
                    other => anyhow::bail!("--mode ต้องเป็น replace หรือ skip (พบ {})", other),
                };
                let parsed = oneoff_import::parse_tabular_file(&f, delim, enc, true)?;
                let mapping = oneoff_import::auto_guess_mapping(&parsed.headers);
                println!("Preview (first 10 of {} rows, {} cols):", parsed.rows.len(), parsed.headers.len());
                for (i, r) in parsed.rows.iter().take(10).enumerate() {
                    println!("  row {}: {} ...", i + 1, r.iter().take(5).cloned().collect::<Vec<_>>().join(" | "));
                }
                let yr = year.unwrap_or(2026);
                let wk = week.as_deref().unwrap_or("LW01");
                let sum = oneoff_import::import_one_off_file_with_defaults(
                    &db_path,
                    &f,
                    &parsed,
                    &mapping,
                    yr,
                    wk,
                    area.as_deref(),
                    period.as_deref(),
                    policy,
                    "CLI",
                )?;
                println!(
                    "import --file: read={}, inserted={}, skipped={}, bad_rows={}",
                    parsed.rows.len(),
                    sum.inserted,
                    sum.skipped,
                    sum.bad_rows.len()
                );
                println!("Filled counts (non-null / {}):", sum.inserted);
                for (field, cnt) in &sum.filled_counts {
                    println!("  {:<22} {}/{}", field, cnt, sum.inserted);
                }
                if !sum.unknown_areas.is_empty() {
                    println!("WARN: พบชื่อพื้นที่นอกมาตรฐาน (เก็บตามเดิม): {}", sum.unknown_areas.join(", "));
                }
                for b in sum.bad_rows.iter().take(20) {
                    println!("  BAD row {} ({}): {}", b.row_num, b.file_name, b.reason);
                }
                if sum.inserted == 0 {
                    anyhow::bail!("ไม่มีแถวที่ถูกนำเข้า (inserted=0)");
                }
                return Ok(());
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
        Cmd::Status | Cmd::Verify | Cmd::Pivot { .. } | Cmd::Trend { .. } => unreachable!(),
        Cmd::Vacuum => {
            conn.execute_batch("VACUUM;")?;
            println!("VACUUM complete");
        }
    }
    Ok(())
}
