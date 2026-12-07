//! One-off import of Excel (.xlsx), CSV, and TXT files (REQ-I01..I09, D2, D4, D5, D11).

use anyhow::{bail, Context, Result};
use calamine::{open_workbook, Data, Reader, Xlsx};
use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1252, WINDOWS_874};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileEncoding {
    Auto,
    Utf8,
    Utf16,
    Tis620,
    Ansi1252,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DuplicatePolicy {
    Replace,
    Skip,
    Cancel,
}

#[derive(Clone, Debug)]
pub struct ParsedFile {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug)]
pub struct BadRow {
    pub file_name: String,
    pub row_num: usize,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct ImportSummary {
    pub inserted: usize,
    pub skipped: usize,
    pub bad_rows: Vec<BadRow>,
    #[allow(dead_code)]
    pub backup_path: Option<String>,
    pub filled_counts: Vec<(String, usize)>,
    pub unknown_areas: Vec<String>,
}

pub const TARGET_FIELDS: &[&str] = &[
    "(ข้าม)",
    "ch_id",
    "ckc_id",
    "period_code",
    "k_total",
    "area",
    "report_year",
    "report_week",
    "parameter",
    "process",
    "chart_name",
    "chart_desc",
    "sample_size",
    "x_bar",
    "r_bar",
    "s_bar",
    "sigma_means",
    "sigma_all",
    "x_barbar",
    "mean_xi",
    "usl",
    "spec_target",
    "lsl",
    "current_ucl_mean",
    "current_cl_mean",
    "current_lcl_mean",
    "current_ucl_range",
    "current_cl_range",
    "current_lcl_range",
    "di",
    "d1",
    "d2",
    "d3",
    "cp_jedec",
    "cpk_jedec",
    "cp_aiag",
    "cpk_aiag",
    "violations_summary",
    "end_date",
];

fn decode_bytes(bytes: &[u8], enc: FileEncoding) -> String {
    match enc {
        FileEncoding::Auto => {
            if bytes.starts_with(&[0xFF, 0xFE]) {
                UTF_16LE.decode(&bytes[2..]).0.into_owned()
            } else if bytes.starts_with(&[0xFE, 0xFF]) {
                UTF_16BE.decode(&bytes[2..]).0.into_owned()
            } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
                String::from_utf8_lossy(&bytes[3..]).into_owned()
            } else if let Ok(s) = std::str::from_utf8(bytes) {
                s.to_string()
            } else {
                WINDOWS_874.decode(bytes).0.into_owned()
            }
        }
        FileEncoding::Utf8 => {
            let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            String::from_utf8_lossy(b).into_owned()
        }
        FileEncoding::Utf16 => {
            if bytes.starts_with(&[0xFE, 0xFF]) {
                UTF_16BE.decode(&bytes[2..]).0.into_owned()
            } else if bytes.starts_with(&[0xFF, 0xFE]) {
                UTF_16LE.decode(&bytes[2..]).0.into_owned()
            } else {
                UTF_16LE.decode(bytes).0.into_owned()
            }
        }
        FileEncoding::Tis620 => WINDOWS_874.decode(bytes).0.into_owned(),
        FileEncoding::Ansi1252 => WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

pub fn detect_delimiter(text: &str) -> u8 {
    let first_line = text.lines().next().unwrap_or("");
    let candidates = [b',', b'\t', b';', b'|'];
    candidates
        .into_iter()
        .max_by_key(|&d| first_line.bytes().filter(|&b| b == d).count())
        .unwrap_or(b',')
}

pub fn parse_tabular_file(
    path: &Path,
    delimiter: u8,
    enc: FileEncoding,
    has_header: bool,
) -> Result<ParsedFile> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "xlsx" || ext == "xlsm" || ext == "xls" {
        let mut wb: Xlsx<_> = open_workbook(path)
            .with_context(|| format!("ไม่สามารถเปิดไฟล์ Excel: {}", path.display()))?;
        let sheet_name = wb
            .sheet_names()
            .first()
            .cloned()
            .context("ไม่พบชีตในไฟล์ Excel")?;
        let range = wb
            .worksheet_range(&sheet_name)
            .with_context(|| format!("ไม่สามารถอ่านชีต {}", sheet_name))?;
        let mut all_rows: Vec<Vec<String>> = Vec::new();
        for r in range.rows() {
            let row: Vec<String> = r
                .iter()
                .map(|c| match c {
                    Data::Empty => String::new(),
                    Data::String(s) => s.trim().to_string(),
                    Data::Float(f) => {
                        if f.fract() == 0.0 {
                            format!("{}", *f as i64)
                        } else {
                            format!("{}", f)
                        }
                    }
                    Data::Int(i) => i.to_string(),
                    Data::Bool(b) => b.to_string(),
                    _ => format!("{}", c),
                })
                .collect();
            if row.iter().any(|s| !s.is_empty()) {
                all_rows.push(row);
            }
        }
        return split_header_rows(all_rows, has_header);
    }

    let bytes = std::fs::read(path)
        .with_context(|| format!("ไม่สามารถอ่านไฟล์: {}", path.display()))?;
    let text = decode_bytes(&bytes, enc);
    let actual_delim = if delimiter == 0 { detect_delimiter(&text) } else { delimiter };
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(actual_delim)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut all_rows: Vec<Vec<String>> = Vec::new();
    for rec in rdr.records() {
        let rec = rec.with_context(|| format!("อ่านแถวในไฟล์ {} ไม่สำเร็จ", path.display()))?;
        let row: Vec<String> = rec.iter().map(|s| s.trim().to_string()).collect();
        if row.iter().any(|s| !s.is_empty()) {
            all_rows.push(row);
        }
    }
    split_header_rows(all_rows, has_header)
}

fn split_header_rows(mut all_rows: Vec<Vec<String>>, has_header: bool) -> Result<ParsedFile> {
    if all_rows.is_empty() {
        bail!("ไฟล์ว่างเปล่า ไม่มีข้อมูล");
    }
    if has_header {
        let headers = all_rows.remove(0);
        Ok(ParsedFile {
            headers,
            rows: all_rows,
        })
    } else {
        let cols = all_rows.iter().map(|r| r.len()).max().unwrap_or(0);
        let headers = (1..=cols).map(|i| format!("Column{}", i)).collect();
        Ok(ParsedFile {
            headers,
            rows: all_rows,
        })
    }
}

pub fn auto_guess_mapping(headers: &[String]) -> Vec<String> {
    headers
        .iter()
        .map(|h| {
            let l = h.trim().to_ascii_lowercase();
            match l.as_str() {
                "ch_id" | "chid" => "ch_id",
                "ckc_id" | "ckcid" => "ckc_id",
                "period_code" | "period" => "period_code",
                "k_total" | "k(tot)" | "ktotal" => "k_total",
                "area" | "file_area" => "area",
                "report_year" | "year" => "report_year",
                "report_week" | "week" => "report_week",
                "parameter" | "raw_parameter" => "parameter",
                "process" | "raw_process" => "process",
                "chartname" | "chart_name" => "chart_name",
                "chartdesc" | "chart_desc" => "chart_desc",
                "n(smp)" | "sample_size" => "sample_size",
                "mean(x)" | "x_bar" => "x_bar",
                "r-bar" | "r_bar" => "r_bar",
                "s-bar" | "s_bar" => "s_bar",
                "s(x)" | "sigma_means" => "sigma_means",
                "s" | "sigma_all" => "sigma_all",
                "mean of mean" | "x_barbar" => "x_barbar",
                "mean(xi)" | "mean_xi" => "mean_xi",
                "usl" => "usl",
                "target" | "spec_target" => "spec_target",
                "lsl" => "lsl",
                "c.mv ucl" | "current_ucl_mean" => "current_ucl_mean",
                "c.mv ccl" | "current_cl_mean" => "current_cl_mean",
                "c.mv lcl" | "current_lcl_mean" => "current_lcl_mean",
                "c.r ucl" | "current_ucl_range" => "current_ucl_range",
                "c.r ccl" | "current_cl_range" => "current_cl_range",
                "c.r lcl" | "current_lcl_range" => "current_lcl_range",
                "di" => "di",
                "d1" => "d1",
                "d2" => "d2",
                "d3" => "d3",
                "cp" | "cp_jedec" => "cp_jedec",
                "cpk" | "cpk(jedec)" | "cpk_jedec" | "cpkjedec" => "cpk_jedec",
                "cpaiag" | "cp_aiag" => "cp_aiag",
                "cpk(aiag)" | "cpk_aiag" | "cpkaiag" => "cpk_aiag",
                "violations" | "violations_summary" => "violations_summary",
                "end date" | "end_date" => "end_date",
                _ => "(ข้าม)",
            }
            .to_string()
        })
        .collect()
}

#[allow(dead_code)]
pub fn validate_minimum_mapping(mapping: &[String]) -> Result<()> {
    for req in ["ch_id", "ckc_id", "period_code", "k_total", "area"] {
        if !mapping.iter().any(|m| m == req) {
            bail!("ต้อง map คอลัมน์บังคับให้ครบ: ch_id, ckc_id, period_code, k_total, area (ขาด {})", req);
        }
    }
    Ok(())
}

fn period_info(code: &str) -> (&'static str, i64) {
    match code.trim().to_ascii_uppercase().as_str() {
        "H" => ("7 Days", 1),
        "J" => ("30 Days", 2),
        "N" => ("90 Days", 3),
        "E" => ("1M_E", 4),
        "G" => ("1M_G", 5),
        _ => ("OTHER", 9),
    }
}

fn parse_week_num(w: &str) -> i64 {
    w.trim()
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .parse::<i64>()
        .unwrap_or(0)
}

pub fn import_one_off_file(
    db_path: &Path,
    file_path: &Path,
    parsed: &ParsedFile,
    mapping: &[String],
    default_year: i64,
    default_week: &str,
    dup_policy: DuplicatePolicy,
    user_label: &str,
) -> Result<ImportSummary> {
    import_one_off_file_with_defaults(
        db_path,
        file_path,
        parsed,
        mapping,
        default_year,
        default_week,
        None,
        None,
        dup_policy,
        user_label,
    )
}

pub fn import_one_off_file_with_defaults(
    db_path: &Path,
    file_path: &Path,
    parsed: &ParsedFile,
    mapping: &[String],
    default_year: i64,
    default_week: &str,
    default_area: Option<&str>,
    default_period: Option<&str>,
    dup_policy: DuplicatePolicy,
    user_label: &str,
) -> Result<ImportSummary> {
    for req in ["ch_id", "ckc_id", "k_total"] {
        if !mapping.iter().any(|m| m == req) {
            bail!("ต้อง map คอลัมน์บังคับให้ครบ: ch_id, ckc_id, k_total (ขาด {})", req);
        }
    }
    if default_period.is_none() && !mapping.iter().any(|m| m == "period_code") {
        bail!("ต้อง map คอลัมน์ period_code หรือระบุ --period");
    }
    if default_area.is_none() && !mapping.iter().any(|m| m == "area") {
        bail!("ต้อง map คอลัมน์ area หรือระบุ --area");
    }
    if !default_week.starts_with("LW") || parse_week_num(default_week) == 0 {
        bail!("รูปแบบสัปดาห์ไม่ถูกต้อง (ต้องเป็น LWnn เช่น LW01): {}", default_week);
    }

    // REQ-I07 & D5: mandatory VACUUM INTO backup before import
    let backup_path = crate::import_db::backup_db_if_exists(db_path)?;

    let mut conn = Connection::open(db_path)
        .with_context(|| format!("ไม่สามารถเปิดฐานข้อมูลแบบเขียน: {}", db_path.display()))?;
    conn.busy_timeout(std::time::Duration::from_millis(5000))?;
    conn.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA foreign_keys = ON;")?;

    let mut field_idx: HashMap<&str, usize> = HashMap::new();
    for (i, m) in mapping.iter().enumerate() {
        if m != "(ข้าม)" {
            field_idx.insert(m.as_str(), i);
        }
    }

    let get_val = |row: &[String], key: &str| -> String {
        field_idx
            .get(key)
            .and_then(|&idx| row.get(idx))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };

    let file_name = file_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();
    let bytes = std::fs::read(file_path).unwrap_or_default();
    let sha = format!("{:x}", Sha256::digest(&bytes));

    let tx = conn.transaction()?;
    let mut inserted = 0usize;
    let mut skipped = 0usize;
    let mut bad_rows = Vec::new();
    let mut filled_map: HashMap<&'static str, usize> = HashMap::new();
    let mut unknown_areas: Vec<String> = Vec::new();

    // Group valid rows by (year, week, area, period_code) per D2
    type GroupKey = (i64, String, String, String);
    let mut groups: HashMap<GroupKey, Vec<(usize, Vec<String>)>> = HashMap::new();

    for (idx, row) in parsed.rows.iter().enumerate() {
        let row_num = idx + 1;
        let ch_s = get_val(row, "ch_id");
        let ckc_s = get_val(row, "ckc_id");
        let per_raw = get_val(row, "period_code");
        let per_s = if per_raw.is_empty() {
            default_period.unwrap_or("").trim().to_ascii_uppercase()
        } else {
            per_raw.to_ascii_uppercase()
        };
        let k_s = get_val(row, "k_total");
        let area_raw = get_val(row, "area");
        let area_input = if area_raw.is_empty() {
            default_area.unwrap_or("").trim().to_string()
        } else {
            area_raw
        };
        if area_input.is_empty() {
            bad_rows.push(BadRow { file_name: file_name.clone(), row_num, reason: "area ว่าง".into() });
            skipped += 1;
            continue;
        }
        let (area_s, is_canon) = crate::schema::normalize_area(&area_input);
        if !is_canon && !unknown_areas.contains(&area_s) {
            unknown_areas.push(area_s.clone());
        }

        let Ok(ch_id) = ch_s.parse::<i64>() else {
            bad_rows.push(BadRow { file_name: file_name.clone(), row_num, reason: format!("ch_id ไม่ใช่ตัวเลข: '{}'", ch_s) });
            skipped += 1;
            continue;
        };
        let Ok(_ckc_id) = ckc_s.parse::<i64>() else {
            bad_rows.push(BadRow { file_name: file_name.clone(), row_num, reason: format!("ckc_id ไม่ใช่ตัวเลข: '{}'", ckc_s) });
            skipped += 1;
            continue;
        };
        if per_s.is_empty() {
            bad_rows.push(BadRow { file_name: file_name.clone(), row_num, reason: "period_code ว่าง".into() });
            skipped += 1;
            continue;
        }
        let Ok(_k_tot) = k_s.parse::<i64>() else {
            bad_rows.push(BadRow { file_name: file_name.clone(), row_num, reason: format!("k_total ไม่ใช่ตัวเลข: '{}'", k_s) });
            skipped += 1;
            continue;
        };
        if area_s.is_empty() {
            bad_rows.push(BadRow { file_name: file_name.clone(), row_num, reason: "area ว่าง".into() });
            skipped += 1;
            continue;
        }
        let _ = ch_id;

        let yr = get_val(row, "report_year").parse::<i64>().unwrap_or(default_year);
        let wk_raw = get_val(row, "report_week");
        let wk = if wk_raw.is_empty() { default_week.to_string() } else { wk_raw };
        groups.entry((yr, wk, area_s, per_s)).or_default().push((row_num, row.clone()));
    }

    for ((yr, wk, area, per), rows) in groups {
        let wn = parse_week_num(&wk);
        let ywk = yr * 100 + wn;
        let (pname, pprio) = period_info(&per);

        let area_key = area.trim().to_ascii_uppercase().replace(['_', ' '], "-");
        let per_key = per.trim().to_ascii_uppercase();
        let existing: i64 = tx.query_row(
            "SELECT COUNT(*) FROM fact_spc_raw
             WHERE report_year=?1 AND report_week=?2
               AND UPPER(REPLACE(REPLACE(TRIM(file_area),'_','-'),' ','-'))=?3
               AND UPPER(TRIM(period_code))=?4",
            params![yr, wk, area_key, per_key],
            |r| r.get(0),
        )?;

        if existing > 0 {
            match dup_policy {
                DuplicatePolicy::Cancel => {
                    bail!("ยกเลิก: พบข้อมูลซ้ำ {}-{} Area={} Period={}", yr, wk, area, per);
                }
                DuplicatePolicy::Skip => {
                    skipped += rows.len();
                    continue;
                }
                DuplicatePolicy::Replace => {
                    tx.execute(
                        "DELETE FROM fact_spc_raw
                         WHERE report_year=?1 AND report_week=?2
                           AND UPPER(REPLACE(REPLACE(TRIM(file_area),'_','-'),' ','-'))=?3
                           AND UPPER(TRIM(period_code))=?4",
                        params![yr, wk, area_key, per_key],
                    )?;
                    tx.execute(
                        "DELETE FROM ingestion_batches
                         WHERE report_year=?1 AND report_week=?2
                           AND UPPER(REPLACE(REPLACE(TRIM(file_area),'_','-'),' ','-'))=?3
                           AND UPPER(TRIM(period_code))=?4",
                        params![yr, wk, area_key, per_key],
                    )?;
                }
            }
        }

        tx.execute(
            "INSERT INTO ingestion_batches (report_year, report_week, week_number, year_week_key, file_area, period_code, period_name, period_priority, source_file_name, source_file_path, file_sha256, row_count)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                yr,
                wk,
                wn,
                ywk,
                area,
                per,
                pname,
                pprio,
                file_name,
                file_path.to_string_lossy().as_ref(),
                sha,
                rows.len() as i64
            ],
        )?;
        let batch_id = tx.last_insert_rowid();

        let mut stmt = tx.prepare(
            "INSERT INTO fact_spc_raw (
                batch_id, report_year, report_week, year_week_key, file_area,
                period_code, period_name, period_priority, source_file_name, src_row,
                ch_id, ckc_id, merged_key, chart_name, chart_desc, raw_parameter, raw_process,
                sample_size, sample_total, x_bar, r_bar, s_bar, sigma_means, sigma_all, x_barbar, mean_xi,
                usl, spec_target, lsl,
                current_ucl_mean, current_cl_mean, current_lcl_mean,
                current_ucl_range, current_cl_range, current_lcl_range,
                di, d1, d2, d3, cp_jedec, cpk_jedec, cp_aiag, cpk_aiag,
                violations_summary, end_date
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5,
                ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26,
                ?27, ?28, ?29,
                ?30, ?31, ?32,
                ?33, ?34, ?35,
                ?36, ?37, ?38, ?39, ?40, ?41, ?42, ?43,
                ?44, ?45
            )",
        )?;

        for (row_num, row) in rows {
            let ch_id: i64 = get_val(&row, "ch_id").parse().unwrap_or(0);
            let ckc_id: i64 = get_val(&row, "ckc_id").parse().unwrap_or(0);
            let merged_key = format!("{}_{}", ch_id, ckc_id);
            let is_na_token = |v: &str| -> bool {
                let l = v.trim().to_ascii_lowercase();
                l.is_empty() || l == "inf" || l == "-inf" || l == "nan" || l == "n/a (#=0)" || l == "n.s." || l == "-" || l == "*"
            };
            let opt_f = |k: &str| -> Option<f64> {
                let v = get_val(&row, k);
                if is_na_token(&v) {
                    None
                } else {
                    v.parse::<f64>().ok().filter(|x| x.is_finite())
                }
            };
            let opt_s = |k: &str| -> Option<String> {
                let v = get_val(&row, k);
                if is_na_token(&v) { None } else { Some(v) }
            };
            let k_tot: i64 = get_val(&row, "k_total").parse().unwrap_or(0);

            let v_ss = opt_f("sample_size");
            let v_xb = opt_f("x_bar");
            let v_rb = opt_f("r_bar");
            let v_sb = opt_f("s_bar");
            let v_sm = opt_f("sigma_means");
            let v_sa = opt_f("sigma_all");
            let v_xbb = opt_f("x_barbar");
            let v_mxi = opt_f("mean_xi");
            let v_usl = opt_f("usl");
            let v_tgt = opt_f("spec_target");
            let v_lsl = opt_f("lsl");
            let v_cum = opt_f("current_ucl_mean");
            let v_ccm = opt_f("current_cl_mean");
            let v_clm = opt_f("current_lcl_mean");
            let v_cur = opt_f("current_ucl_range");
            let v_ccr = opt_f("current_cl_range");
            let v_clr = opt_f("current_lcl_range");
            let v_di = opt_f("di");
            let v_d1 = opt_f("d1");
            let v_d2 = opt_f("d2");
            let v_d3 = opt_f("d3");
            let v_cpj = opt_f("cp_jedec");
            let v_cpkj = opt_f("cpk_jedec");
            let v_cpa = opt_f("cp_aiag");
            let v_cpka = opt_f("cpk_aiag");
            let v_viol = opt_s("violations_summary");
            let v_end = opt_s("end_date");

            for (name, present) in [
                ("sample_size", v_ss.is_some()),
                ("x_bar", v_xb.is_some()),
                ("sigma_all", v_sa.is_some()),
                ("di", v_di.is_some()),
                ("d1", v_d1.is_some()),
                ("d2", v_d2.is_some()),
                ("d3", v_d3.is_some()),
                ("cp_jedec", v_cpj.is_some()),
                ("cpk_jedec", v_cpkj.is_some()),
                ("cp_aiag", v_cpa.is_some()),
                ("cpk_aiag", v_cpka.is_some()),
                ("current_ucl_mean", v_cum.is_some()),
                ("current_cl_mean", v_ccm.is_some()),
                ("current_lcl_mean", v_clm.is_some()),
                ("current_ucl_range", v_cur.is_some()),
                ("current_cl_range", v_ccr.is_some()),
                ("current_lcl_range", v_clr.is_some()),
                ("violations_summary", v_viol.is_some()),
                ("end_date", v_end.is_some()),
            ] {
                if present {
                    *filled_map.entry(name).or_insert(0) += 1;
                }
            }

            stmt.execute(params![
                batch_id, yr, wk, ywk, area,
                per, pname, pprio, file_name, row_num as i64,
                ch_id, ckc_id, merged_key,
                opt_s("chart_name"), opt_s("chart_desc"), opt_s("parameter"), opt_s("process"),
                v_ss, k_tot, v_xb, v_rb, v_sb, v_sm, v_sa, v_xbb, v_mxi,
                v_usl, v_tgt, v_lsl,
                v_cum, v_ccm, v_clm,
                v_cur, v_ccr, v_clr,
                v_di, v_d1, v_d2, v_d3, v_cpj, v_cpkj, v_cpa, v_cpka,
                v_viol, v_end
            ])?;
            inserted += 1;
        }
    }

    tx.execute(
        "INSERT INTO import_log (report_year, report_week, src_file, file_sha256, rows_in, rows_kept, warning) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            default_year,
            default_week,
            file_name,
            sha,
            parsed.rows.len() as i64,
            inserted as i64,
            format!("user={} skipped={}", user_label, skipped)
        ],
    )?;
    tx.commit()?;

    let mut filled_counts: Vec<(String, usize)> = filled_map
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    filled_counts.sort_by(|a, b| a.0.cmp(&b.0));

    Ok(ImportSummary {
        inserted,
        skipped,
        bad_rows,
        backup_path,
        filled_counts,
        unknown_areas,
    })
}
