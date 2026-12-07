//! Weekly import: file discovery, row mapping, change detection, exclusion list.
use crate::schema::{Kind, ALIASES, COLUMNS};
use crate::{xlsx, Config};
use anyhow::{Context, Result};
use chrono::{Local, NaiveDate, Weekday};
use rusqlite::{params, params_from_iter, types::Value, Connection};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn log(db: &Connection, week: &str, file: &str, sha: &str, rows_in: usize, kept: usize, warning: Option<&str>) -> Result<()> {
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.execute(
        "INSERT INTO import_log VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![week, file, sha, rows_in as i64, kept as i64, warning, now],
    )?;
    if let Some(w) = warning.filter(|w| *w != "skipped_unchanged") {
        println!("  [WARN] {week} {file}: {w}");
    }
    Ok(())
}

/// Week folders `LWnn` of the configured year, in numeric order.
pub fn list_weeks(cfg: &Config) -> Result<Vec<u32>> {
    let dir = cfg.data_root.join(cfg.year.to_string());
    let mut weeks = Vec::new();
    for e in std::fs::read_dir(&dir).with_context(|| format!("open {}", dir.display()))? {
        let e = e?;
        if e.file_type()?.is_dir() {
            if let Some(n) = parse_week(&e.file_name().to_string_lossy()) {
                weeks.push(n);
            }
        }
    }
    weeks.sort_unstable();
    Ok(weeks)
}

pub fn parse_week(s: &str) -> Option<u32> {
    let s = s.to_ascii_uppercase();
    let d = s.strip_prefix("LW")?;
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    d.parse().ok().filter(|n| (1..=53).contains(n))
}

/// "EOL(H).xlsx" -> (process "EOL", tier "H", rank 1)
fn tier_of(name: &str) -> Option<(String, &'static str, i64)> {
    let stem = Path::new(name).file_stem()?.to_str()?;
    let upper = stem.to_ascii_uppercase();
    for (suffix, tier, rank) in [("(H)", "H", 1), ("(J)", "J", 2), ("(N)", "N", 3)] {
        if upper.ends_with(suffix) {
            return Some((stem[..stem.len() - suffix.len()].trim().to_string(), tier, rank));
        }
    }
    None
}

pub fn load_parameters(db: &mut Connection, cfg: &Config) -> Result<()> {
    let path = cfg.data_root.join(cfg.year.to_string()).join("Parameter.xlsx");
    let (bytes, sha) = xlsx::load(&path)?;
    let sheet = xlsx::sheet(&bytes, Some("Sheet1"))?;
    let col = |h: &str| -> Result<usize> {
        sheet.headers.iter().position(|x| x == h).with_context(|| format!("Parameter.xlsx: missing column {h}"))
    };
    let id = col("ch_id")?;
    let cols = ["Area", "Parameter.1", "SPACE_Parameter", "A", "Category", "IFX Category", "WER", "Process"]
        .iter()
        .map(|h| col(h))
        .collect::<Result<Vec<_>>>()?;
    let tx = db.transaction()?;
    tx.execute("DELETE FROM dim_parameter", [])?;
    let (mut kept, mut invalid, mut dup) = (0, 0, 0);
    for (_, row) in &sheet.rows {
        let Some(ch) = xlsx::integer(&row[id]) else {
            invalid += 1;
            continue;
        };
        let mut v = vec![Value::Integer(ch)];
        v.extend(cols.iter().map(|&i| xlsx::text(&row[i]).map(Value::Text).unwrap_or(Value::Null)));
        if tx.execute("INSERT OR IGNORE INTO dim_parameter VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)", params_from_iter(v))? == 1 {
            kept += 1;
        } else {
            dup += 1;
        }
    }
    let warning = (invalid + dup > 0)
        .then(|| format!("{invalid} rows with invalid ch_id, {dup} duplicate ch_id rows (first kept)"));
    tx.execute("DELETE FROM import_log WHERE week_id='*'", [])?;
    log(&tx, "*", "Parameter.xlsx", &sha, sheet.rows.len(), kept, warning.as_deref())?;
    tx.commit()?;
    Ok(())
}

pub struct WeekResult {
    pub week_id: String,
    pub imported: usize,
    pub unchanged: usize,
    pub skipped: usize,
    pub seconds: f64,
}

pub fn ingest_week(db: &mut Connection, cfg: &Config, week: u32) -> Result<WeekResult> {
    let started = Instant::now();
    let folder = format!("LW{week:02}");
    let week_id = format!("{}-{folder}", cfg.year);
    let dir = cfg.data_root.join(cfg.year.to_string()).join(&folder);
    let monday = NaiveDate::from_isoywd_opt(cfg.year, week, Weekday::Mon).context("invalid ISO week")?;
    let sunday = NaiveDate::from_isoywd_opt(cfg.year, week, Weekday::Sun).context("invalid ISO week")?;

    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .with_context(|| format!("open {}", dir.display()))?
        .map(|e| e.map(|e| e.path()))
        .collect::<std::io::Result<_>>()?;
    files.retain(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("xlsx")));
    files.sort();

    let tx = db.transaction()?;
    tx.execute(
        "INSERT OR REPLACE INTO dim_week VALUES (?1,?2,?3,?4,?5)",
        params![week_id, cfg.year, week, monday.to_string(), sunday.to_string()],
    )?;
    let mut res = WeekResult { week_id: week_id.clone(), imported: 0, unchanged: 0, skipped: 0, seconds: 0.0 };
    let mut tiers_seen = HashSet::new();

    for path in &files {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some((process, tier, rank)) = tier_of(&name).filter(|_| !name.starts_with("~$")) else {
            skip_untiered(&tx, &week_id, path, &name)?;
            res.skipped += 1;
            continue;
        };
        tiers_seen.insert((process.to_ascii_lowercase(), tier));
        let (bytes, sha) = xlsx::load(path)?;
        let same: i64 = tx.query_row(
            "SELECT COUNT(*) FROM raw_rows WHERE week_id=?1 AND src_file=?2 AND file_sha256=?3",
            params![week_id, name, sha],
            |r| r.get(0),
        )?;
        if same > 0 {
            log(&tx, &week_id, &name, &sha, 0, 0, Some("skipped_unchanged"))?;
            res.unchanged += 1;
            continue;
        }
        let sheet = xlsx::sheet(&bytes, None).with_context(|| format!("{week_id} {name}"))?;
        if !sheet.headers.iter().any(|h| h == "ch_id") {
            log(&tx, &week_id, &name, &sha, sheet.rows.len(), 0, Some("file skipped: no ch_id column"))?;
            res.skipped += 1;
            continue;
        }
        // A changed file replaces only its own rows (SPEC §3.5).
        let replaced = tx.execute("DELETE FROM raw_rows WHERE week_id=?1 AND src_file=?2", params![week_id, name])?;
        tx.execute("DELETE FROM excluded WHERE week_id=?1 AND src_file=?2", params![week_id, name])?;
        let mut warnings = Vec::new();
        if replaced > 0 {
            warnings.push(format!("file changed: {replaced} old rows replaced"));
        }
        if process.eq_ignore_ascii_case("pre-assy") && process != "PRE-ASSY" {
            warnings.push(format!("process name spelled '{process}' (compared as 'pre-assy')"));
        }
        let kept = insert_rows(&tx, &week_id, &name, &sha, tier, rank, &sheet, &mut warnings)?;
        let warning = (!warnings.is_empty()).then(|| warnings.join("; "));
        log(&tx, &week_id, &name, &sha, sheet.rows.len(), kept, warning.as_deref())?;
        res.imported += 1;
    }

    if tiers_seen.len() != 12 {
        let w = format!("expected 12 tier files (4 processes x H/J/N), found {}", tiers_seen.len());
        log(&tx, &week_id, "(folder)", "", 0, 0, Some(&w))?;
    }
    if res.imported > 0 {
        warn_same_tier_duplicates(&tx, &week_id)?;
    }
    rebuild_excluded(&tx, &week_id)?;
    tx.commit()?;
    res.seconds = started.elapsed().as_secs_f64();
    Ok(res)
}

fn skip_untiered(db: &Connection, week_id: &str, path: &Path, name: &str) -> Result<()> {
    let mut warning = "file skipped: no (H)/(J)/(N) in file name".to_string();
    let mut sha = String::new();
    // Also report a missing ch_id column; an unreadable extra file must not stop the week.
    let read = xlsx::load(path).and_then(|(bytes, s)| {
        sha = s;
        xlsx::sheet(&bytes, None)
    });
    match read {
        Ok(s) if !s.headers.iter().any(|h| h == "ch_id") => warning.push_str("; first sheet has no ch_id column"),
        Ok(_) => {}
        Err(e) => warning.push_str(&format!("; could not read: {e}")),
    }
    log(db, week_id, name, &sha, 0, 0, Some(&warning))
}

#[allow(clippy::too_many_arguments)]
fn insert_rows(
    db: &Connection,
    week_id: &str,
    file: &str,
    sha: &str,
    tier: &str,
    rank: i64,
    sheet: &xlsx::Sheet,
    warnings: &mut Vec<String>,
) -> Result<usize> {
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (i, h) in sheet.headers.iter().enumerate() {
        index.entry(h.as_str()).or_insert(i);
    }
    for &(variant, canonical) in ALIASES {
        if let (false, Some(&i)) = (index.contains_key(canonical), index.get(variant)) {
            index.insert(canonical, i);
            db.execute(
                "INSERT OR REPLACE INTO settings VALUES (?1, ?2)",
                params![format!("alias_used:{variant}"), canonical],
            )?;
        }
    }
    let ch_col = index["ch_id"];
    let sub_col = index.get("ckc_id").copied();
    if sub_col.is_none() {
        warnings.push("no ckc_id column: sub_channel set to 0".into());
    }
    if !index.contains_key("k(tot)") {
        warnings.push("no k(tot) column: rows cannot be selected".into());
    }
    let mapped: Vec<Option<usize>> = COLUMNS.iter().map(|(h, _, _)| index.get(h).copied()).collect();
    let used: HashSet<usize> = mapped.iter().flatten().copied().chain([ch_col]).chain(sub_col).collect();

    const FIXED: &str = "week_id,tier,tier_rank,src_file,src_row,file_sha256,row_hash,ch_id,sub_channel,extra_json";
    let names = COLUMNS.iter().map(|c| c.1).collect::<Vec<_>>().join(",");
    let marks = vec!["?"; FIXED.split(',').count() + COLUMNS.len()].join(",");
    let mut stmt = db.prepare(&format!("INSERT INTO raw_rows ({FIXED},{names}) VALUES ({marks})"))?;

    let (mut kept, mut invalid, mut blank_sub) = (0, 0, 0);
    for (row_no, row) in &sheet.rows {
        let Some(ch) = xlsx::integer(&row[ch_col]) else {
            db.execute(
                "INSERT INTO excluded VALUES (?1,?2,NULL,NULL,NULL,'invalid_ch_id')",
                params![week_id, file],
            )?;
            invalid += 1;
            continue;
        };
        let sub = sub_col.and_then(|i| xlsx::integer(&row[i])).unwrap_or_else(|| {
            blank_sub += 1;
            0
        });
        let mut extra = serde_json::Map::new();
        for (i, h) in sheet.headers.iter().enumerate() {
            if !used.contains(&i) {
                if let Some(v) = xlsx::text(&row[i]) {
                    let key = if h.is_empty() { format!("column_{}", i + 1) } else { h.clone() };
                    extra.insert(key, v.into());
                }
            }
        }
        let mut hash = Sha256::new();
        for c in row {
            hash.update(xlsx::text(c).unwrap_or_default());
            hash.update([0x1f]);
        }
        let mut mapped_values: Vec<Value> = Vec::with_capacity(COLUMNS.len());
        for (&(header, _, kind), col) in COLUMNS.iter().zip(&mapped) {
            let cell = col.map(|i| &row[i]);
            mapped_values.push(match (kind, cell) {
                (_, None) => Value::Null,
                (Kind::Text, Some(c)) => xlsx::text(c).map(Value::Text).unwrap_or(Value::Null),
                (Kind::Real, Some(c)) => match xlsx::number(c) {
                    Some(n) => Value::Real(n),
                    None => {
                        // Non-numeric text such as "n/a (#=0)": NULL in the column, original kept.
                        if let Some(t) = xlsx::text(c) {
                            extra.insert(header.to_string(), t.into());
                        }
                        Value::Null
                    }
                },
            });
        }
        let mut all = vec![
            Value::Text(week_id.into()),
            Value::Text(tier.into()),
            Value::Integer(rank),
            Value::Text(file.into()),
            Value::Integer(i64::from(*row_no)),
            Value::Text(sha.into()),
            Value::Text(xlsx::hex(&hash.finalize())),
            Value::Integer(ch),
            Value::Integer(sub),
            if extra.is_empty() { Value::Null } else { Value::Text(serde_json::Value::Object(extra).to_string()) },
        ];
        all.append(&mut mapped_values);
        stmt.execute(params_from_iter(all))?;
        kept += 1;
    }
    if invalid > 0 {
        warnings.push(format!("invalid_ch_id: {invalid} row(s) skipped"));
    }
    if blank_sub > 0 {
        warnings.push(format!("blank sub_channel in {blank_sub} row(s): set to 0"));
    }
    Ok(kept)
}

fn warn_same_tier_duplicates(db: &Connection, week_id: &str) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT tier, ch_id, sub_channel, COUNT(*), group_concat(src_file || ':' || src_row, ', ')
         FROM raw_rows WHERE week_id=?1 GROUP BY tier_rank, ch_id, sub_channel HAVING COUNT(*)>1
         ORDER BY tier_rank, ch_id, sub_channel",
    )?;
    let found = stmt
        .query_map([week_id], |r| {
            Ok(format!(
                "same-tier duplicate tier={} ch_id={} sub={} x{} [{}]: first by src_file,src_row is used",
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for w in found {
        log(db, week_id, "(duplicate)", "", 0, 0, Some(&w))?;
    }
    Ok(())
}

/// One `excluded` row per channel that passes in no tier. Row-level invalid_ch_id entries are kept.
pub fn rebuild_excluded(db: &Connection, week_id: &str) -> Result<()> {
    db.execute("DELETE FROM excluded WHERE week_id=?1 AND reason<>'invalid_ch_id'", [week_id])?;
    db.execute(
        "INSERT INTO excluded
         SELECT week_id, NULL, ch_id, sub_channel, MAX(k_total),
                'below_threshold (k H=' || COALESCE(MAX(CASE WHEN tier='H' THEN k_total END),'-')
                || ' J=' || COALESCE(MAX(CASE WHEN tier='J' THEN k_total END),'-')
                || ' N=' || COALESCE(MAX(CASE WHEN tier='N' THEN k_total END),'-') || ')'
         FROM raw_rows WHERE week_id=?1
         GROUP BY week_id, ch_id, sub_channel
         HAVING COALESCE(SUM(k_total > (SELECT CAST(value AS REAL) FROM settings WHERE key='min_samples')),0)=0",
        [week_id],
    )?;
    Ok(())
}
