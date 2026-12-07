//! Shared SQL summary & verification queries for both CLI and GUI (REQ-G02, G10, C03, D06).

use anyhow::Result;
use rusqlite::{params, Connection};

#[derive(Debug, Clone, Default)]
pub struct KpiSummary {
    pub active_channels: i64,
    pub cpk_jedec_pass_pct: f64,
    pub cpk_aiag_pass_pct: f64,
    pub di_pass_pct: f64,
    pub ooc_7d_pct: f64,
    pub comment_pct: f64,
}

#[derive(Debug, Clone)]
pub struct PivotRow {
    pub label: String,
    pub count: i64,
    pub pct: f64,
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

pub fn query_kpis(conn: &Connection, year: i64, week: &str, cat_abc_only: bool) -> Result<KpiSummary> {
    let cat_filter = if cat_abc_only {
        " AND [Category] IN ('A', 'B', 'C')"
    } else {
        ""
    };
    let sql = format!(
        "SELECT
            COUNT(*),
            COALESCE(100.0 * SUM(CASE WHEN [Cpk(JEDEC)] > 1.5 THEN 1 ELSE 0 END) / NULLIF(COUNT(*), 0), 0.0),
            COALESCE(100.0 * SUM(CASE WHEN [Cpk(AIAG)] > 1.67 THEN 1 ELSE 0 END) / NULLIF(COUNT(*), 0), 0.0),
            COALESCE(100.0 * SUM(CASE WHEN [DI_Status] = 'Pass' THEN 1 ELSE 0 END) / NULLIF(COUNT(*), 0), 0.0)
         FROM vw_summary_report
         WHERE [Report_Year] = ?1 AND [Report_Week] = ?2{}",
        cat_filter
    );
    let (active_channels, cpk_jedec_pass_pct, cpk_aiag_pass_pct, di_pass_pct): (i64, f64, f64, f64) =
        conn.query_row(&sql, params![year, week], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;

    let (ooc_7d_pct, comment_pct): (f64, f64) = conn
        .query_row(
            "SELECT
                COALESCE(100.0 * SUM(CASE WHEN COALESCE([#Out of Control], 0) > 0 THEN 1 ELSE 0 END) / NULLIF(COUNT(*), 0), 0.0),
                COALESCE(100.0 * SUM(CASE WHEN COALESCE([#Out of Control], 0) > 0 AND COALESCE([#No Comment Violation], 0) = 0 THEN 1 ELSE 0 END)
                    / NULLIF(SUM(CASE WHEN COALESCE([#Out of Control], 0) > 0 THEN 1 ELSE 0 END), 0), 100.0)
             FROM vw_ooc_7days
             WHERE [Report_Year] = ?1 AND [Report_Week] = ?2",
            params![year, week],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0.0, 100.0));

    Ok(KpiSummary {
        active_channels,
        cpk_jedec_pass_pct,
        cpk_aiag_pass_pct,
        di_pass_pct,
        ooc_7d_pct,
        comment_pct,
    })
}

pub fn query_pivot(conn: &Connection, year: i64, week: &str, col_name: &str, cat_abc_only: bool) -> Result<Vec<PivotRow>> {
    let cat_filter = if cat_abc_only {
        " AND [Category] IN ('A', 'B', 'C')"
    } else {
        ""
    };
    let sql = format!(
        "SELECT COALESCE([{col}], 'N/A') AS lbl, COUNT(*) AS cnt
         FROM vw_summary_report
         WHERE [Report_Year] = ?1 AND [Report_Week] = ?2{cat_filter}
         GROUP BY lbl
         ORDER BY cnt DESC",
        col = col_name,
        cat_filter = cat_filter
    );
    let mut stmt = conn.prepare(&sql)?;
    let raw: Vec<(String, i64)> = stmt
        .query_map(params![year, week], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let total: i64 = raw.iter().map(|(_, c)| *c).sum();
    let mut out: Vec<PivotRow> = raw
        .into_iter()
        .map(|(label, count)| PivotRow {
            label,
            count,
            pct: if total > 0 { 100.0 * count as f64 / total as f64 } else { 0.0 },
        })
        .collect();
    out.push(PivotRow {
        label: "Grand Total".to_string(),
        count: total,
        pct: if total > 0 { 100.0 } else { 0.0 },
    });
    Ok(out)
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
