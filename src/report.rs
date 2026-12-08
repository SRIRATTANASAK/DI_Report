//! Shared SQL summary & verification queries for both CLI and GUI (REQ-G02, G10, C03, D06).

use anyhow::Result;
use rusqlite::{params, Connection};

#[derive(Debug, Clone)]
pub struct TargetsConfig {
    pub jedec_pct: f64,
    pub aiag_pct: f64,
    pub di_pct: f64,
    pub d1_pct: f64,
    pub d2_pct: f64,
    pub d3_pct: f64,
    pub ooc_max_pct: f64,
    pub comment_pct: f64,
}

impl Default for TargetsConfig {
    fn default() -> Self {
        Self {
            jedec_pct: 90.0,
            aiag_pct: 90.0,
            di_pct: 90.0,
            d1_pct: 90.0,
            d2_pct: 90.0,
            d3_pct: 90.0,
            ooc_max_pct: 1.0,
            comment_pct: 90.0,
        }
    }
}

pub fn load_targets(conn: &Connection) -> TargetsConfig {
    let mut t = TargetsConfig::default();
    let get = |k: &str, def: f64| -> f64 {
        conn.query_row("SELECT value FROM settings WHERE key=?1", [k], |r| r.get::<_, String>(0))
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(def)
    };
    t.jedec_pct = get("target_jedec_pct", t.jedec_pct);
    t.aiag_pct = get("target_aiag_pct", t.aiag_pct);
    t.di_pct = get("target_di_pct", t.di_pct);
    t.d1_pct = get("target_d1_pct", t.d1_pct);
    t.d2_pct = get("target_d2_pct", t.d2_pct);
    t.d3_pct = get("target_d3_pct", t.d3_pct);
    t.ooc_max_pct = get("target_ooc_max_pct", t.ooc_max_pct);
    t.comment_pct = get("target_comment_pct", t.comment_pct);
    t
}

pub fn save_targets(conn: &Connection, t: &TargetsConfig) -> Result<()> {
    for (k, v) in [
        ("target_jedec_pct", t.jedec_pct),
        ("target_aiag_pct", t.aiag_pct),
        ("target_di_pct", t.di_pct),
        ("target_d1_pct", t.d1_pct),
        ("target_d2_pct", t.d2_pct),
        ("target_d3_pct", t.d3_pct),
        ("target_ooc_max_pct", t.ooc_max_pct),
        ("target_comment_pct", t.comment_pct),
    ] {
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)",
            params![k, format!("{}", v)],
        )?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct TrendRow {
    #[allow(dead_code)]
    pub year: i64,
    pub week: String,
    pub channels: i64,
    pub jedec_pct: f64,
    pub aiag_pct: f64,
    pub di_pct: f64,
    pub d1_pct: f64,
    pub d2_pct: f64,
    pub d3_pct: f64,
    pub ooc_pct: Option<f64>,
    pub comment_pct: Option<f64>,
    pub ok_jedec: bool,
    pub ok_aiag: bool,
    pub ok_di: bool,
    pub ok_d1: bool,
    pub ok_d2: bool,
    pub ok_d3: bool,
    pub ok_ooc: Option<bool>,
    pub ok_comment: Option<bool>,
}

pub fn query_trend(
    conn: &Connection,
    year: i64,
    from_week: &str,
    to_week: &str,
    cat_abc_only: bool,
    t: &TargetsConfig,
) -> Result<Vec<TrendRow>> {
    let s_filt = csharp_summary_cat_filter(cat_abc_only);
    let o_filt = csharp_ooc_cat_filter(cat_abc_only);
    let sql = format!(
        "WITH s AS (
            SELECT Report_Year y, Report_Week w, COUNT(*) channels,
                SUM(CASE WHEN [Cpk(JEDEC)_Status] IN ('1.5 < Cpk < 2','Cpk > 2.0') THEN 1 ELSE 0 END) j,
                SUM(CASE WHEN [Cpk(AIAG) Status] IN ('1.67 < Cpk <2.0','Cpk > 2') THEN 1 ELSE 0 END) a,
                SUM(CASE WHEN [DI status]='Pass' THEN 1 ELSE 0 END) di,
                SUM(CASE WHEN [d1 Status]='Pass' THEN 1 ELSE 0 END) d1,
                SUM(CASE WHEN [d2 Status]='Pass' THEN 1 ELSE 0 END) d2,
                SUM(CASE WHEN [d3 Status]='Pass' THEN 1 ELSE 0 END) d3
            FROM vw_summary_report
            WHERE Report_Year=?1 AND Report_Week BETWEEN ?2 AND ?3{s_filt}
            GROUP BY 1,2
        ),
        o AS (
            SELECT Report_Year y, Report_Week w,
                SUM(COALESCE([Number of Sample Total],0)) smp,
                SUM(COALESCE([#Out of Control],0)) ooc,
                SUM(COALESCE([#Out of Specification],0)) oos,
                SUM(COALESCE([#No Comment Violation],0)) nc
            FROM vw_ooc_7days
            WHERE Report_Year=?1 AND Report_Week BETWEEN ?2 AND ?3{o_filt}
            GROUP BY 1,2
        )
        SELECT s.y, s.w, s.channels,
            100.0*s.j/s.channels, 100.0*s.a/s.channels, 100.0*s.di/s.channels,
            100.0*s.d1/s.channels, 100.0*s.d2/s.channels, 100.0*s.d3/s.channels,
            CASE WHEN COALESCE(o.smp,0)>0 THEN 100.0*(o.ooc+o.oos)/o.smp ELSE NULL END,
            CASE WHEN COALESCE(o.smp,0)>0 THEN 100.0*(1.0 - 1.0*o.nc/o.smp) ELSE NULL END
        FROM s LEFT JOIN o USING(y,w)
        ORDER BY s.y, s.w",
        s_filt = s_filt, o_filt = o_filt
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![year, from_week, to_week], |r| {
            let pj: f64 = r.get(3)?;
            let pa: f64 = r.get(4)?;
            let pdi: f64 = r.get(5)?;
            let p1: f64 = r.get(6)?;
            let p2: f64 = r.get(7)?;
            let p3: f64 = r.get(8)?;
            let pooc: Option<f64> = r.get(9)?;
            let pcom: Option<f64> = r.get(10)?;
            Ok(TrendRow {
                year: r.get(0)?,
                week: r.get(1)?,
                channels: r.get(2)?,
                jedec_pct: pj,
                aiag_pct: pa,
                di_pct: pdi,
                d1_pct: p1,
                d2_pct: p2,
                d3_pct: p3,
                ooc_pct: pooc,
                comment_pct: pcom,
                ok_jedec: pj >= t.jedec_pct,
                ok_aiag: pa >= t.aiag_pct,
                ok_di: pdi >= t.di_pct,
                ok_d1: p1 >= t.d1_pct,
                ok_d2: p2 >= t.d2_pct,
                ok_d3: p3 >= t.d3_pct,
                ok_ooc: pooc.map(|v| v <= t.ooc_max_pct),
                ok_comment: pcom.map(|v| v >= t.comment_pct),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, Default)]
pub struct KpiSummary {
    pub active_channels: i64,
    pub cpk_jedec_pass_pct: f64,
    pub cpk_jedec_gt2_pct: f64,
    pub cpk_aiag_pass_pct: f64,
    pub cpk_aiag_gt2_pct: f64,
    pub di_pass_pct: f64,
    pub di_pass_cnt: i64,
    #[allow(dead_code)]
    pub d1_pass_pct: f64,
    #[allow(dead_code)]
    pub d2_pass_pct: f64,
    #[allow(dead_code)]
    pub d3_pass_pct: f64,
    pub ooc_7d_pct: f64,
    pub comment_pct: f64,
}

#[derive(Debug, Clone)]
pub struct PivotTable {
    pub title: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

fn csharp_summary_cat_filter(cat_abc_only: bool) -> &'static str {
    if cat_abc_only {
        " AND [Category] IN ('A', 'B', 'C') AND COALESCE([Process], '') NOT IN ('LASERG', 'TAPE', '')"
    } else {
        ""
    }
}

fn csharp_ooc_cat_filter(cat_abc_only: bool) -> &'static str {
    if cat_abc_only {
        " AND [Category] IN ('A', 'B', 'C') AND COALESCE([Process], '') NOT IN ('LASERG', 'CLEAN', 'FlipChip', 'FOLPSM1', 'TAPE', '')"
    } else {
        ""
    }
}

pub fn query_years_weeks(conn: &Connection) -> Result<Vec<(i64, String)>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT report_year, report_week FROM fact_spc_raw ORDER BY report_year DESC, report_week DESC",
    )?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn query_db_badges(conn: &Connection) -> Result<(i64, i64, i64)> {
    let params_cnt: i64 = conn.query_row("SELECT COUNT(*) FROM dim_parameters", [], |r| r.get(0))?;
    let files_cnt: i64 = conn.query_row("SELECT COUNT(*) FROM ingestion_batches", [], |r| r.get(0))?;
    let raw_cnt: i64 = conn.query_row("SELECT COUNT(*) FROM fact_spc_raw", [], |r| r.get(0))?;
    Ok((params_cnt, files_cnt, raw_cnt))
}

pub fn query_area_pivot(conn: &Connection, year: i64, week: &str, kind: &str, cat_abc_only: bool) -> Result<PivotTable> {
    let kind_l = kind.to_ascii_lowercase();
    let filt = if kind_l == "ooc" {
        csharp_ooc_cat_filter(cat_abc_only)
    } else {
        csharp_summary_cat_filter(cat_abc_only)
    };
    if kind_l == "ooc" {
        let sql = format!(
            "SELECT COALESCE([Area], 'Unknown') AS area, COALESCE([Process], 'Unknown') AS proc,
                COALESCE(SUM(COALESCE([Number of Sample Total], 0)), 0) AS smp,
                COALESCE(SUM(COALESCE([#Out of Control], 0)), 0) AS ooc,
                COALESCE(SUM(COALESCE([#Out of Specification], 0)), 0) AS oos,
                COALESCE(SUM(COALESCE([#No Comment Violation], 0)), 0) AS nocom
             FROM vw_ooc_7days
             WHERE [Report_Year] = ?1 AND [Report_Week] = ?2{}
             GROUP BY 1, 2 ORDER BY 1, 2",
            filt
        );
        let mut stmt = conn.prepare(&sql)?;
        let raw: Vec<(String, String, i64, i64, i64, i64)> = stmt
            .query_map(params![year, week], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut rows = Vec::new();
        let mut cur_area = String::new();
        let (mut a_smp, mut a_ooc, mut a_oos, mut a_nc) = (0i64, 0i64, 0i64, 0i64);
        let (mut g_smp, mut g_ooc, mut g_oos, mut g_nc) = (0i64, 0i64, 0i64, 0i64);
        let fmt_ooc = |a: &str, p: &str, s: i64, o: i64, os: i64, nc: i64| -> Vec<String> {
            let pooc = if s > 0 { 100.0 * (o + os) as f64 / s as f64 } else { 0.0 };
            let poos = if s > 0 { 100.0 * os as f64 / s as f64 } else { 0.0 };
            let pcom = if s > 0 { 100.0 * (1.0 - nc as f64 / s as f64) } else { 100.0 };
            vec![a.to_string(), p.to_string(), s.to_string(), o.to_string(), os.to_string(), nc.to_string(), format!("{:.2}%", pooc), format!("{:.2}%", poos), format!("{:.2}%", pcom)]
        };
        for (area, proc_name, s, o, os, nc) in raw {
            if !cur_area.is_empty() && cur_area != area {
                rows.push(fmt_ooc(&format!("{} Total", cur_area), "", a_smp, a_ooc, a_oos, a_nc));
                a_smp = 0; a_ooc = 0; a_oos = 0; a_nc = 0;
            }
            cur_area = area.clone();
            a_smp += s; a_ooc += o; a_oos += os; a_nc += nc;
            g_smp += s; g_ooc += o; g_oos += os; g_nc += nc;
            rows.push(fmt_ooc(&area, &proc_name, s, o, os, nc));
        }
        if !cur_area.is_empty() {
            rows.push(fmt_ooc(&format!("{} Total", cur_area), "", a_smp, a_ooc, a_oos, a_nc));
        }
        rows.push(fmt_ooc("Grand Total", "", g_smp, g_ooc, g_oos, g_nc));
        return Ok(PivotTable {
            title: "7. OOC & Comment Summary (7-Days)".to_string(),
            headers: vec!["Area", "Process", "Samples", "OOC", "OOS", "No Comment", "% OOC", "% OOS", "% Comment"].into_iter().map(String::from).collect(),
            rows,
        });
    }

    if kind_l == "jedec" || kind_l == "aiag" {
        let (title, col, c1, c2, c3, p1, p2) = if kind_l == "jedec" {
            ("1. Cpk (JEDEC)", "[Cpk(JEDEC)_Status]", "Cpk < 1.5", "1.5 < Cpk < 2", "Cpk > 2.0", "% Cpk > 1.5", "% Cpk > 2.0")
        } else {
            ("2. Cpk (AIAG)", "[Cpk(AIAG) Status]", "Cpk < 1.67", "1.67 < Cpk <2.0", "Cpk > 2", "% Cpk > 1.67", "% Cpk > 2.0")
        };
        let sql = format!(
            "SELECT COALESCE([Area], 'Unknown'), COALESCE([Process], 'Unknown'),
                SUM(CASE WHEN {col} = '{c1}' THEN 1 ELSE 0 END),
                SUM(CASE WHEN {col} = '{c2}' THEN 1 ELSE 0 END),
                SUM(CASE WHEN {col} = '{c3}' THEN 1 ELSE 0 END),
                COUNT(*)
             FROM vw_summary_report
             WHERE [Report_Year] = ?1 AND [Report_Week] = ?2{filt}
             GROUP BY 1, 2 ORDER BY 1, 2",
            col = col, c1 = c1, c2 = c2, c3 = c3, filt = filt
        );
        let mut stmt = conn.prepare(&sql)?;
        let raw: Vec<(String, String, i64, i64, i64, i64)> = stmt
            .query_map(params![year, week], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for (area, proc_name, v1, v2, v3, tot) in &raw {
            if v1 + v2 + v3 != *tot {
                anyhow::bail!(
                    "Unrecognized status in {} ({}-{} {} / {}): matched {} of {} rows",
                    col, year, week, area, proc_name, v1 + v2 + v3, tot
                );
            }
        }

        let mut rows = Vec::new();
        let mut cur_area = String::new();
        let (mut a1, mut a2, mut a3, mut at) = (0i64, 0i64, 0i64, 0i64);
        let (mut g1, mut g2, mut g3, mut gt) = (0i64, 0i64, 0i64, 0i64);
        let fmt_cpk = |a: &str, p: &str, v1: i64, v2: i64, v3: i64, tot: i64| -> Vec<String> {
            let pct1 = if tot > 0 { 100.0 * (v2 + v3) as f64 / tot as f64 } else { 0.0 };
            let pct2 = if tot > 0 { 100.0 * v3 as f64 / tot as f64 } else { 0.0 };
            vec![a.to_string(), p.to_string(), v1.to_string(), v2.to_string(), v3.to_string(), tot.to_string(), format!("{:.1}%", pct1), format!("{:.1}%", pct2)]
        };
        for (area, proc_name, v1, v2, v3, tot) in raw {
            if !cur_area.is_empty() && cur_area != area {
                rows.push(fmt_cpk(&format!("{} Total", cur_area), "", a1, a2, a3, at));
                a1 = 0; a2 = 0; a3 = 0; at = 0;
            }
            cur_area = area.clone();
            a1 += v1; a2 += v2; a3 += v3; at += tot;
            g1 += v1; g2 += v2; g3 += v3; gt += tot;
            rows.push(fmt_cpk(&area, &proc_name, v1, v2, v3, tot));
        }
        if !cur_area.is_empty() {
            rows.push(fmt_cpk(&format!("{} Total", cur_area), "", a1, a2, a3, at));
        }
        rows.push(fmt_cpk("Grand Total", "", g1, g2, g3, gt));
        return Ok(PivotTable {
            title: title.to_string(),
            headers: vec!["Area", "Process", c1, c2, c3, "Grand Total", p1, p2].into_iter().map(String::from).collect(),
            rows,
        });
    }

    if kind_l == "d2" || kind_l == "d3" {
        let (title, band_col, status_col, c1, c2, c3) = if kind_l == "d2" {
            (
                "5. d2 Status",
                "[Control Limits Condition]",
                "[d2 Status]",
                "Control Limis too wide",
                "Control limits too tight",
                "Control Limits OK",
            )
        } else {
            (
                "6. d3 Status",
                "[Process Average Status]",
                "[d3 Status]",
                "Process average Shift Down",
                "Process average Shift up",
                "Process Average Center",
            )
        };
        let sql = format!(
            "SELECT COALESCE([Area], 'Unknown'), COALESCE([Process], 'Unknown'),
                SUM(CASE WHEN {band_col} = '{c1}' THEN 1 ELSE 0 END),
                SUM(CASE WHEN {band_col} = '{c2}' THEN 1 ELSE 0 END),
                SUM(CASE WHEN {band_col} = '{c3}' THEN 1 ELSE 0 END),
                COUNT(*),
                SUM(CASE WHEN {status_col} = 'Pass' THEN 1 ELSE 0 END)
             FROM vw_summary_report
             WHERE [Report_Year] = ?1 AND [Report_Week] = ?2{filt}
             GROUP BY 1, 2 ORDER BY 1, 2",
            band_col = band_col,
            status_col = status_col,
            c1 = c1,
            c2 = c2,
            c3 = c3,
            filt = filt
        );
        let mut stmt = conn.prepare(&sql)?;
        let raw: Vec<(String, String, i64, i64, i64, i64, i64)> = stmt
            .query_map(params![year, week], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut rows = Vec::new();
        let mut cur_area = String::new();
        let (mut a1, mut a2, mut a3, mut at, mut ap) = (0i64, 0i64, 0i64, 0i64, 0i64);
        let (mut g1, mut g2, mut g3, mut gt, mut gp) = (0i64, 0i64, 0i64, 0i64, 0i64);
        let fmt_d = |a: &str, p: &str, v1: i64, v2: i64, v3: i64, tot: i64, pass_cnt: i64| -> Vec<String> {
            let pct = if tot > 0 { 100.0 * pass_cnt as f64 / tot as f64 } else { 0.0 };
            vec![
                a.to_string(),
                p.to_string(),
                v1.to_string(),
                v2.to_string(),
                v3.to_string(),
                tot.to_string(),
                format!("{:.1}%", pct),
            ]
        };
        for (area, proc_name, v1, v2, v3, tot, pass_cnt) in raw {
            if !cur_area.is_empty() && cur_area != area {
                rows.push(fmt_d(&format!("{} Total", cur_area), "", a1, a2, a3, at, ap));
                a1 = 0; a2 = 0; a3 = 0; at = 0; ap = 0;
            }
            cur_area = area.clone();
            a1 += v1; a2 += v2; a3 += v3; at += tot; ap += pass_cnt;
            g1 += v1; g2 += v2; g3 += v3; gt += tot; gp += pass_cnt;
            rows.push(fmt_d(&area, &proc_name, v1, v2, v3, tot, pass_cnt));
        }
        if !cur_area.is_empty() {
            rows.push(fmt_d(&format!("{} Total", cur_area), "", a1, a2, a3, at, ap));
        }
        rows.push(fmt_d("Grand Total", "", g1, g2, g3, gt, gp));
        return Ok(PivotTable {
            title: title.to_string(),
            headers: vec!["Area", "Process", c1, c2, c3, "Grand Total", "% Pass"]
                .into_iter()
                .map(String::from)
                .collect(),
            rows,
        });
    }

    let (title, col) = match kind_l.as_str() {
        "di" => ("3. DI Status", "[DI status]"),
        _ => ("4. d1 Status", "[d1 Status]"),
    };
    let sql = format!(
        "SELECT COALESCE([Area], 'Unknown'), COALESCE([Process], 'Unknown'),
            SUM(CASE WHEN {col} = 'Fail' THEN 1 ELSE 0 END),
            SUM(CASE WHEN {col} = 'Pass' THEN 1 ELSE 0 END),
            COUNT(*)
         FROM vw_summary_report
         WHERE [Report_Year] = ?1 AND [Report_Week] = ?2{filt}
         GROUP BY 1, 2 ORDER BY 1, 2",
        col = col, filt = filt
    );
    let mut stmt = conn.prepare(&sql)?;
    let raw: Vec<(String, String, i64, i64, i64)> = stmt
        .query_map(params![year, week], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut rows = Vec::new();
    let mut cur_area = String::new();
    let (mut af, mut ap, mut at) = (0i64, 0i64, 0i64);
    let (mut gf, mut gp, mut gt) = (0i64, 0i64, 0i64);
    let fmt_di = |a: &str, p: &str, f: i64, ps: i64, tot: i64| -> Vec<String> {
        let pct = if tot > 0 { 100.0 * ps as f64 / tot as f64 } else { 0.0 };
        vec![a.to_string(), p.to_string(), f.to_string(), ps.to_string(), tot.to_string(), format!("{:.1}%", pct)]
    };
    for (area, proc_name, f, ps, tot) in raw {
        if !cur_area.is_empty() && cur_area != area {
            rows.push(fmt_di(&format!("{} Total", cur_area), "", af, ap, at));
            af = 0; ap = 0; at = 0;
        }
        cur_area = area.clone();
        af += f; ap += ps; at += tot;
        gf += f; gp += ps; gt += tot;
        rows.push(fmt_di(&area, &proc_name, f, ps, tot));
    }
    if !cur_area.is_empty() {
        rows.push(fmt_di(&format!("{} Total", cur_area), "", af, ap, at));
    }
    rows.push(fmt_di("Grand Total", "", gf, gp, gt));
    Ok(PivotTable {
        title: title.to_string(),
        headers: vec!["Area", "Process", "Fail", "Pass", "Grand Total", "% Pass"].into_iter().map(String::from).collect(),
        rows,
    })
}

pub fn query_kpis(conn: &Connection, year: i64, week: &str, cat_abc_only: bool) -> Result<KpiSummary> {
    let jedec = query_area_pivot(conn, year, week, "jedec", cat_abc_only)?;
    let aiag = query_area_pivot(conn, year, week, "aiag", cat_abc_only)?;
    let di = query_area_pivot(conn, year, week, "di", cat_abc_only)?;
    let d1 = query_area_pivot(conn, year, week, "d1", cat_abc_only)?;
    let d2 = query_area_pivot(conn, year, week, "d2", cat_abc_only)?;
    let d3 = query_area_pivot(conn, year, week, "d3", cat_abc_only)?;
    let ooc = query_area_pivot(conn, year, week, "ooc", cat_abc_only)?;

    let parse_pct = |s: Option<&String>| -> f64 {
        s.and_then(|x| x.trim_end_matches('%').parse::<f64>().ok()).unwrap_or(0.0)
    };
    let parse_i = |s: Option<&String>| -> i64 {
        s.and_then(|x| x.parse::<i64>().ok()).unwrap_or(0)
    };

    let j_gt = jedec.rows.last();
    let a_gt = aiag.rows.last();
    let d_gt = di.rows.last();
    let d1_gt = d1.rows.last();
    let d2_gt = d2.rows.last();
    let d3_gt = d3.rows.last();
    let o_gt = ooc.rows.last();

    let active = parse_i(j_gt.and_then(|r| r.get(5)));
    let pct = |num: i64, den: i64| -> f64 {
        if den > 0 { 100.0 * num as f64 / den as f64 } else { 0.0 }
    };
    let j_15 = parse_i(j_gt.and_then(|r| r.get(3)));
    let j_20 = parse_i(j_gt.and_then(|r| r.get(4)));
    let a_167 = parse_i(a_gt.and_then(|r| r.get(3)));
    let a_20 = parse_i(a_gt.and_then(|r| r.get(4)));
    let di_pass = parse_i(d_gt.and_then(|r| r.get(3)));
    let di_tot = parse_i(d_gt.and_then(|r| r.get(4)));
    let d1_pass = parse_i(d1_gt.and_then(|r| r.get(3)));
    let d1_tot = parse_i(d1_gt.and_then(|r| r.get(4)));

    Ok(KpiSummary {
        active_channels: active,
        cpk_jedec_pass_pct: pct(j_15 + j_20, active),
        cpk_jedec_gt2_pct: pct(j_20, active),
        cpk_aiag_pass_pct: pct(a_167 + a_20, active),
        cpk_aiag_gt2_pct: pct(a_20, active),
        di_pass_pct: pct(di_pass, di_tot),
        di_pass_cnt: di_pass,
        d1_pass_pct: pct(d1_pass, d1_tot),
        d2_pass_pct: parse_pct(d2_gt.and_then(|r| r.get(6))),
        d3_pass_pct: parse_pct(d3_gt.and_then(|r| r.get(6))),
        ooc_7d_pct: parse_pct(o_gt.and_then(|r| r.get(6))),
        comment_pct: parse_pct(o_gt.and_then(|r| r.get(8))),
    })
}

pub fn print_status(conn: &Connection) -> Result<()> {
    let (p_cnt, f_cnt, r_cnt) = query_db_badges(conn)?;
    let mode: String = conn
        .query_row("SELECT value FROM settings WHERE key='source_mode'", [], |r| r.get(0))
        .unwrap_or_else(|_| "unknown".into());
    println!("Master DB: {} Params | {} Files | {} Raw Records (mode: {})", p_cnt, f_cnt, r_cnt, mode);
    let mut stmt = conn.prepare(
        "SELECT [Report_Year], [Report_Week], COUNT(*) FROM vw_summary_report GROUP BY 1, 2 ORDER BY 1, 2",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)))?;
    for row in rows {
        let (y, w, c) = row?;
        println!("  {}-{}: {} rows (vw_summary_report)", y, w, c);
    }
    let non_std_areas: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT Area) FROM vw_summary_report WHERE Area NOT IN ('EOL', 'FOL', 'Pre-Assy', 'TMSP')",
        [],
        |r| r.get(0),
    )?;
    if non_std_areas > 0 {
        println!("WARN: พบชื่อพื้นที่นอกมาตรฐาน {} ค่าใน vw_summary_report", non_std_areas);
    }
    Ok(())
}

pub fn verify_summary_text(conn: &Connection) -> Result<(bool, String)> {
    // REQ-C03 & D3: check duplicate 0 at v_selected, view cols 69, dim_parameters 1479, non-empty fact_spc_raw, integrity ok
    let dup_cnt: i64 = conn.query_row(
        "SELECT COUNT(*) FROM (
            SELECT report_year, report_week, merged_key, COUNT(*) c
            FROM v_selected
            GROUP BY 1, 2, 3 HAVING c > 1
        )",
        [],
        |r| r.get(0),
    )?;
    let view_cols: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('vw_summary_report')",
        [],
        |r| r.get(0),
    )?;
    let dim_cnt: i64 = conn.query_row("SELECT COUNT(*) FROM dim_parameters", [], |r| r.get(0))?;
    let dim_2694: i64 = conn.query_row(
        "SELECT COUNT(*) FROM dim_parameters WHERE ch_id = 2694",
        [],
        |r| r.get(0),
    )?;
    let fact_cnt: i64 = conn.query_row("SELECT COUNT(*) FROM fact_spc_raw", [], |r| r.get(0))?;
    let exp_sum = conn.query_row("SELECT COUNT(*) FROM v_export_summary", [], |r| r.get::<_, i64>(0));
    let exp_kpi = conn.query_row("SELECT COUNT(*) FROM v_export_kpi_weekly", [], |r| r.get::<_, i64>(0));
    let exp_cmp = conn.query_row("SELECT COUNT(*) FROM v_export_comparison", [], |r| r.get::<_, i64>(0));
    let exp_ok = exp_sum.is_ok() && exp_kpi.is_ok() && exp_cmp.is_ok();
    let integrity: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;

    let pass = dup_cnt == 0
        && view_cols == 69
        && dim_cnt == 1479
        && dim_2694 == 1
        && fact_cnt > 0
        && exp_ok
        && integrity == "ok";

    let exp_note = format!(
        "\nverify: v_export_summary={}, v_export_kpi_weekly={}, v_export_comparison={}",
        exp_sum.map(|n| n.to_string()).unwrap_or_else(|e| format!("ERR({})", e)),
        exp_kpi.map(|n| n.to_string()).unwrap_or_else(|e| format!("ERR({})", e)),
        exp_cmp.map(|n| n.to_string()).unwrap_or_else(|e| format!("ERR({})", e)),
    );

    let text = format!(
        "verify: v_selected_dups={} (expect 0)\nverify: vw_summary_report_cols={} (expect 69)\nverify: dim_parameters={} (expect 1479), ch_id_2694={} (expect 1)\nverify: fact_spc_raw={} (>0)\nverify: integrity_check={}{}\nverify: {}",
        dup_cnt, view_cols, dim_cnt, dim_2694, fact_cnt, integrity, exp_note,
        if pass { "PASS" } else { "FAIL" }
    );
    Ok((pass, text))
}

pub fn run_verify(conn: &Connection) -> Result<()> {
    let (pass, text) = verify_summary_text(conn)?;
    println!("{}", text);
    if !pass {
        anyhow::bail!("verify FAILED");
    }
    let non_std_areas: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT Area) FROM vw_summary_report WHERE Area NOT IN ('EOL', 'FOL', 'Pre-Assy', 'TMSP')",
        [],
        |r| r.get(0),
    )?;
    if non_std_areas > 0 {
        println!("WARN: พบชื่อพื้นที่นอกมาตรฐาน {} ค่าใน vw_summary_report", non_std_areas);
    }
    Ok(())
}
