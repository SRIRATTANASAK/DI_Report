//! Weekly Excel ingest into schema v2 (REQ-D01, D03, D04, D07, D08).

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::schema::{ALIASES, COLUMNS, Kind};
use crate::xlsx::{cell_i64, cell_opt_f64, cell_opt_i64, cell_str, read_sheet_rows};

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn parse_tier_and_area(file_name: &str) -> Option<(String, &'static str, i64, &'static str)> {
    let lower = file_name.to_ascii_lowercase();
    let (code, name, prio) = if lower.contains("(h)") {
        ("H", "7 Days", 1)
    } else if lower.contains("(j)") {
        ("J", "30 Days", 2)
    } else if lower.contains("(n)") {
        ("N", "90 Days", 3)
    } else {
        return None;
    };
    let area = if lower.starts_with("eol") {
        "EOL"
    } else if lower.starts_with("fol") {
        "FOL"
    } else if lower.starts_with("pre-assy") {
        "PRE-ASSY"
    } else if lower.starts_with("tmsp") {
        "TMSP"
    } else {
        "OTHER"
    };
    Some((area.to_string(), code, prio, name))
}

pub fn ingest_parameters(conn: &mut Connection, data_root: &Path) -> Result<usize> {
    let p_path = data_root.join("Parameter.xlsx");
    if !p_path.exists() {
        bail!("ไม่พบไฟล์ Parameter.xlsx ที่ {}", p_path.display());
    }
    let rows = read_sheet_rows(&p_path, None)?;
    if rows.is_empty() {
        return Ok(0);
    }
    let headers: Vec<String> = rows[0].iter().map(|c| cell_str(c).trim().to_ascii_lowercase()).collect();
    let find_col = |name: &str| headers.iter().position(|h| h == name);
    let idx_ch = find_col("ch_id").context("Parameter.xlsx ไม่มีคอลัมน์ ch_id")?;
    let idx_area = find_col("area");
    let idx_param = find_col("parameter.1").or_else(|| find_col("parameter"));
    let idx_spc = find_col("space_parameter");
    let idx_a = find_col("a");
    let idx_cat = find_col("category");
    let idx_ifx = find_col("ifx category");
    let idx_wer = find_col("wer");
    let idx_proc = find_col("process");

    let tx = conn.transaction()?;
    tx.execute("DELETE FROM dim_parameters", [])?;
    let mut count = 0usize;
    for row in rows.iter().skip(1) {
        let Some(ch_id) = row.get(idx_ch).and_then(cell_opt_i64) else {
            continue;
        };
        let cat = idx_cat.and_then(|i| row.get(i)).map(cell_str).unwrap_or_default();
        // REQ-D03: drop ch_id=2694 AND category='B'
        if ch_id == 2694 && cat.trim().eq_ignore_ascii_case("B") {
            continue;
        }
        let area = idx_area.and_then(|i| row.get(i)).map(cell_str).unwrap_or_default();
        let param_name = idx_param.and_then(|i| row.get(i)).map(cell_str).unwrap_or_default();
        let spc_param = idx_spc.and_then(|i| row.get(i)).map(cell_str).unwrap_or_default();
        let a_code = idx_a.and_then(|i| row.get(i)).map(cell_str).unwrap_or_default();
        let ifx_cat = idx_ifx.and_then(|i| row.get(i)).map(cell_str).unwrap_or_default();
        let wer = idx_wer.and_then(|i| row.get(i)).map(cell_str).unwrap_or_default();
        let wer_num = wer.trim().parse::<i64>().ok();
        let proc = idx_proc.and_then(|i| row.get(i)).map(cell_str).unwrap_or_default();

        tx.execute(
            "INSERT INTO dim_parameters (ch_id, area, parameter_name, space_parameter, area_code, category, ifx_category, wer, wer_numeric, process)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![ch_id, area, param_name, spc_param, a_code, cat, ifx_cat, wer, wer_num, proc],
        )?;
        count += 1;
    }
    tx.commit()?;
    Ok(count)
}

pub fn find_week_dir(data_root: &Path, year: i64, week: &str) -> Option<PathBuf> {
    let p1 = data_root.join(year.to_string()).join(week);
    if p1.is_dir() {
        return Some(p1);
    }
    let p2 = data_root.join(format!("{}_Cpk_DI", year)).join(week);
    if p2.is_dir() {
        return Some(p2);
    }
    None
}

pub fn list_year_weeks(data_root: &Path, year_filter: Option<i64>) -> Result<Vec<(i64, String, PathBuf)>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(data_root)? {
        let entry = entry?;
        if !entry.path().is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let yr: Option<i64> = if let Ok(y) = name.parse::<i64>() {
            Some(y)
        } else if let Some(prefix) = name.strip_suffix("_Cpk_DI") {
            prefix.parse::<i64>().ok()
        } else {
            None
        };
        let Some(y) = yr else { continue };
        if let Some(yf) = year_filter {
            if y != yf {
                continue;
            }
        }
        for w_entry in std::fs::read_dir(entry.path())? {
            let w_entry = w_entry?;
            if !w_entry.path().is_dir() {
                continue;
            }
            let wname = w_entry.file_name().to_string_lossy().to_string();
            if wname.to_ascii_uppercase().starts_with("LW") {
                out.push((y, wname, w_entry.path()));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    Ok(out)
}

pub fn ingest_week(conn: &mut Connection, data_root: &Path, year: i64, week: &str) -> Result<(usize, Vec<String>)> {
    let mode: String = conn
        .query_row("SELECT value FROM settings WHERE key='source_mode'", [], |r| r.get(0))
        .unwrap_or_else(|_| "empty".to_string());
    if mode == "from_db" {
        bail!("ฐานข้อมูลนี้ถูกนำเข้าจาก --from-db ห้าม ingest Excel ทับ (REQ-D08)");
    }

    let dup_week: i64 = conn.query_row(
        "SELECT COUNT(*) FROM fact_spc_raw WHERE report_year = ?1 AND report_week = ?2",
        params![year, week],
        |r| r.get(0),
    )?;
    if dup_week > 0 {
        bail!("ปี {} สัปดาห์ {} มีข้อมูลอยู่ในฐานข้อมูลแล้ว ({} แถว) — ปฏิเสธการนำเข้าซ้ำ (REQ-D08)", year, week, dup_week);
    }

    let week_dir = find_week_dir(data_root, year, week)
        .ok_or_else(|| anyhow::anyhow!("ไม่พบโฟลเดอร์ข้อมูลสำหรับปี {} สัปดาห์ {}", year, week))?;

    let week_num: i64 = week.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(0);
    let yw_key = year * 100 + week_num;

    let mut warnings = Vec::new();
    let mut total_rows = 0usize;

    let mut files: Vec<PathBuf> = std::fs::read_dir(&week_dir)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("xlsx")).unwrap_or(false))
        .collect();
    files.sort();

    let alias_map: HashMap<String, String> = ALIASES
        .iter()
        .map(|(a, b)| (a.to_ascii_lowercase(), b.to_ascii_lowercase()))
        .collect();
    let col_map: HashMap<String, (&str, Kind)> = COLUMNS
        .iter()
        .map(|(h, db, k)| (h.to_ascii_lowercase(), (*db, *k)))
        .collect();

    for fpath in files {
        let fname = fpath.file_name().unwrap().to_string_lossy().to_string();
        if fname.to_ascii_lowercase().starts_with("cpk_and_di_") {
            continue;
        }
        let Some((area, period_code, period_prio, period_name)) = parse_tier_and_area(&fname) else {
            warnings.push(format!("{}/{}: ข้าม {} (ไม่มี (H/J/N))", year, week, fname));
            continue;
        };

        let sha = sha256_file(&fpath)?;
        let rows = read_sheet_rows(&fpath, None)?;
        if rows.is_empty() {
            continue;
        }
        let raw_headers: Vec<String> = rows[0]
            .iter()
            .map(|c| {
                let h = cell_str(c).trim().to_ascii_lowercase();
                alias_map.get(&h).cloned().unwrap_or(h)
            })
            .collect();

        let Some(idx_ch) = raw_headers.iter().position(|h| h == "ch_id") else {
            warnings.push(format!("{}/{}: ข้าม {} (ไม่มีคอลัมน์ ch_id)", year, week, fname));
            continue;
        };
        let idx_ckc = raw_headers.iter().position(|h| h == "ckc_id");

        let mut mapped_cols: Vec<(usize, &str, Kind)> = Vec::new();
        for (i, h) in raw_headers.iter().enumerate() {
            if let Some(&(db_col, kind)) = col_map.get(h.as_str()) {
                mapped_cols.push((i, db_col, kind));
            }
        }

        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO ingestion_batches (report_year, report_week, week_number, year_week_key, file_area, period_code, period_name, period_priority, source_file_name, source_file_path, file_sha256, row_count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![year, week, week_num, yw_key, area, period_code, period_name, period_prio, fname, fpath.to_string_lossy().as_ref(), sha, (rows.len() - 1) as i64],
        )?;
        let batch_id = tx.last_insert_rowid();

        let mut col_names = vec![
            "batch_id", "report_year", "report_week", "year_week_key", "file_area",
            "period_code", "period_name", "period_priority", "source_file_name", "src_row",
            "ch_id", "ckc_id", "merged_key",
        ];
        for &(_, db_col, _) in &mapped_cols {
            col_names.push(db_col);
        }
        let placeholders: Vec<String> = (1..=col_names.len()).map(|i| format!("?{}", i)).collect();
        let sql = format!(
            "INSERT INTO fact_spc_raw ({}) VALUES ({})",
            col_names.join(", "),
            placeholders.join(", ")
        );

        let mut kept = 0usize;
        {
            let mut stmt = tx.prepare(&sql)?;
            for (r_idx, row) in rows.iter().enumerate().skip(1) {
                let ch_id = row.get(idx_ch).and_then(cell_opt_i64);
                let ckc_id = idx_ckc.and_then(|i| row.get(i)).map(|c| cell_i64(c, 0)).unwrap_or(0);
                let merged_key = ch_id.map(|c| format!("{}_{}", c, ckc_id));

                let mut vals: Vec<rusqlite::types::Value> = vec![
                    batch_id.into(),
                    year.into(),
                    week.to_string().into(),
                    yw_key.into(),
                    area.clone().into(),
                    period_code.to_string().into(),
                    period_name.to_string().into(),
                    period_prio.into(),
                    fname.clone().into(),
                    (r_idx as i64 + 1).into(),
                    ch_id.into(),
                    ckc_id.into(),
                    merged_key.into(),
                ];
                for &(ci, _, kind) in &mapped_cols {
                    let cell = row.get(ci);
                    let v: rusqlite::types::Value = match (cell, kind) {
                        (Some(c), Kind::Text) => {
                            let s = cell_str(c);
                            if s.is_empty() { rusqlite::types::Value::Null } else { s.into() }
                        }
                        (Some(c), Kind::Real) => cell_opt_f64(c).into(),
                        (Some(c), Kind::Int) => cell_opt_i64(c).into(),
                        (None, _) => rusqlite::types::Value::Null,
                    };
                    vals.push(v);
                }
                stmt.execute(rusqlite::params_from_iter(vals))?;
                kept += 1;
            }
        }
        tx.execute(
            "INSERT INTO import_log (report_year, report_week, src_file, file_sha256, rows_in, rows_kept, warning)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![year, week, fname, sha, (rows.len() - 1) as i64, kept as i64, ""],
        )?;
        tx.commit()?;
        total_rows += kept;
    }

    conn.execute(
        "INSERT OR REPLACE INTO settings (key, value) VALUES ('source_mode', 'excel')",
        [],
    )?;
    let _ = HashSet::<String>::new();
    Ok((total_rows, warnings))
}
