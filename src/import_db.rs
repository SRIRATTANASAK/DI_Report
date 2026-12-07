//! Import from legacy SQLite databases: --from-db and --comparison (REQ-D03, D08, D09, X04).

use anyhow::{bail, Context, Result};
use chrono::Local;
use rusqlite::{params, Connection};
use std::path::Path;

pub fn backup_db_if_exists(db_path: &Path) -> Result<Option<String>> {
    if !db_path.exists() {
        return Ok(None);
    }
    let meta = std::fs::metadata(db_path)?;
    if meta.len() == 0 {
        return Ok(None);
    }
    let ts = Local::now().format("%Y%m%d_%H%M%S_%3f");
    let stem = db_path.file_stem().and_then(|s| s.to_str()).unwrap_or("cpk");
    let bak = db_path.with_file_name(format!("{}_bak_{}.db", stem, ts));
    let conn = Connection::open(db_path)
        .with_context(|| format!("ไม่สามารถเปิดฐานข้อมูลเพื่อสำรอง: {}", db_path.display()))?;
    conn.execute("VACUUM INTO ?1", [bak.to_string_lossy().as_ref()])
        .with_context(|| format!("ไม่สามารถสำรองฐานข้อมูลด้วย VACUUM INTO ไปที่ {}", bak.display()))?;
    let bak_meta = std::fs::metadata(&bak)
        .with_context(|| format!("ไม่พบไฟล์สำรองหลัง VACUUM INTO: {}", bak.display()))?;
    if bak_meta.len() == 0 {
        bail!("ไฟล์สำรองมีขนาด 0 ไบต์: {}", bak.display());
    }
    Ok(Some(bak.display().to_string()))
}

pub fn import_from_master_db(conn: &mut Connection, src_path: &Path, db_path: &Path) -> Result<(usize, usize, usize)> {
    if !src_path.exists() {
        bail!("ไม่พบไฟล์ฐานข้อมูลต้นทาง: {}", src_path.display());
    }
    let existing_rows: i64 = conn.query_row("SELECT COUNT(*) FROM fact_spc_raw", [], |r| r.get(0))?;
    if existing_rows > 0 {
        bail!("ฐานข้อมูลปลายทางไม่ว่าง (มี {} แถวแล้ว) — คำสั่ง import --from-db ใช้ได้กับฐานว่างเท่านั้น", existing_rows);
    }

    backup_db_if_exists(db_path)?;

    let src_str = src_path.to_str().context("พาธไฟล์ไม่ถูกต้อง")?;
    conn.execute("ATTACH DATABASE ?1 AS legacy_db", params![src_str])?;

    let res = (|| -> Result<(usize, usize, usize)> {
        let tx = conn.transaction()?;

        // 1. dim_parameters: keep all except ch_id=2694 AND category='B' (REQ-D03 -> 1,479 rows)
        tx.execute("DELETE FROM dim_parameters", [])?;
        let dim_count = tx.execute(
            "INSERT INTO dim_parameters (param_id, ch_id, area, parameter_name, space_parameter, area_code, category, ifx_category, wer, wer_numeric, process, updated_at)
             SELECT param_id, ch_id, area, parameter_name, space_parameter, area_code, category, ifx_category, wer, wer_numeric, process, updated_at
             FROM legacy_db.dim_parameters
             WHERE NOT (ch_id = 2694 AND UPPER(TRIM(COALESCE(category, ''))) = 'B')",
            [],
        )?;

        // 2. ingestion_batches
        let batch_count = tx.execute(
            "INSERT INTO ingestion_batches (batch_id, report_year, report_week, week_number, year_week_key, file_area, period_code, period_name, period_priority, source_file_name, source_file_path, row_count, ingested_at)
             SELECT batch_id, report_year, report_week, week_number, year_week_key, file_area, period_code, period_name, period_priority, source_file_name, source_file_path, row_count, ingested_at
             FROM legacy_db.ingestion_batches",
            [],
        )?;

        // 3. fact_spc_raw (all rows including E/G period codes per REQ-D08)
        let fact_count = tx.execute(
            "INSERT INTO fact_spc_raw (
                record_id, batch_id, report_year, report_week, year_week_key, file_area, period_code, period_name, period_priority, source_file_name,
                ch_id, ckc_id, merged_key, chart_name, chart_desc, raw_parameter, raw_process,
                sample_size, sample_total, x_bar, r_bar, s_bar, sigma_means, sigma_all, x_barbar, mean_xi,
                usl, spec_target, lsl,
                current_ucl_mean, current_cl_mean, current_lcl_mean, current_ucl_range, current_cl_range, current_lcl_range,
                di, d1, d2, d3,
                cp_jedec, cpk_jedec, cpu_jedec, cpl_jedec, cpk_aiag_ci, cp_aiag, cpk_aiag, cpu_aiag, cpl_aiag,
                violations_summary, v_cl, v_total, nc_count, viol_count, v_spec, n_soos, oos_count, ooc_count,
                review_control_limit, suggest_ucl_mean, suggest_cl_mean, suggest_lcl_mean, suggest_ucl_range, suggest_cl_range, suggest_lcl_range,
                end_date, mean_ucl_text, mean_cl_text, mean_lcl_text, r_ucl_text, r_cl_text, r_lcl_text
             )
             SELECT
                record_id, batch_id, report_year, report_week, year_week_key, file_area, period_code, period_name, period_priority, source_file_name,
                ch_id, COALESCE(ckc_id, 0), merged_key, chart_name, chart_desc, raw_parameter, raw_process,
                sample_size, sample_total, x_bar, r_bar, s_bar, sigma_means, sigma_all, x_barbar, mean_xi,
                usl, spec_target, lsl,
                current_ucl_mean, current_cl_mean, current_lcl_mean, current_ucl_range, current_cl_range, current_lcl_range,
                di, d1, d2, d3,
                cp_jedec, cpk_jedec, cpu_jedec, cpl_jedec, cpk_aiag_ci, cp_aiag, cpk_aiag, cpu_aiag, cpl_aiag,
                violations_summary, v_cl, v_total, nc_count, viol_count, v_spec, n_soos, oos_count, ooc_count,
                review_control_limit, suggest_ucl_mean, suggest_cl_mean, suggest_lcl_mean, suggest_ucl_range, suggest_cl_range, suggest_lcl_range,
                end_date, mean_ucl_text, mean_cl_text, mean_lcl_text, r_ucl_text, r_cl_text, r_lcl_text
             FROM legacy_db.fact_spc_raw",
            [],
        )?;

        tx.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('source_mode', 'from_db')",
            [],
        )?;
        tx.commit()?;
        Ok((dim_count, batch_count, fact_count))
    })();

    let _ = conn.execute("DETACH DATABASE legacy_db", []);
    res
}

pub fn import_comparison_db(conn: &mut Connection, comp_path: &Path, db_path: &Path) -> Result<usize> {
    if !comp_path.exists() {
        bail!("ไม่พบไฟล์ฐานข้อมูลเปรียบเทียบ: {}", comp_path.display());
    }
    backup_db_if_exists(db_path)?;

    let comp_str = comp_path.to_str().context("พาธไฟล์ไม่ถูกต้อง")?;
    conn.execute("ATTACH DATABASE ?1 AS comp_db", params![comp_str])?;

    let res = (|| -> Result<usize> {
        let tx = conn.transaction()?;
        // The table is a pure copy of the source: rebuild it so a re-run never adds rows
        // and an older table with UNIQUE(source_record_id) is replaced.
        tx.execute_batch("DROP TABLE IF EXISTS model_comparison;")?;
        tx.execute_batch(crate::schema::COMPARISON_SCHEMA)?;
        let inserted = tx.execute(
            "INSERT INTO model_comparison (
                source_record_id, report_year, report_week, year_week_key,
                area, process, parameter_name, category, ifx_category, wer, period_name, is_waterfall_summary,
                spc_channel, sub_channel, chart_name, chart_desc,
                sample_size, sample_total, x_bar, r_bar,
                usl, spec_target, lsl,
                current_ucl_mean, current_cl_mean, current_lcl_mean,
                suggest_ucl_mean, suggest_cl_mean, suggest_lcl_mean,
                sigma_means, cpk_jedec, cpk_aiag,
                wol, col,
                cypress_ilimit, cypress_itarget, cypress_di, cypress_di_status,
                ifx_ilimit, ifx_itarget, ifx_di, ifx_di_status,
                bkk_ilimit, bkk_itarget, bkk_di, bkk_di_status,
                di_diff_ifx_cypress, di_diff_bkk_cypress, di_diff_bkk_ifx, all_models_agree
            )
            SELECT
                source_record_id, report_year, report_week, year_week_key,
                area, process, parameter_name, category, ifx_category, wer, period_name, is_waterfall_summary,
                spc_channel, sub_channel, chart_name, chart_desc,
                sample_size, sample_total, x_bar, r_bar,
                usl, spec_target, lsl,
                current_ucl_mean, current_cl_mean, current_lcl_mean,
                suggest_ucl_mean, suggest_cl_mean, suggest_lcl_mean,
                sigma_means, cpk_jedec, cpk_aiag,
                wol, col,
                cypress_ilimit, cypress_itarget, cypress_di, cypress_di_status,
                ifx_ilimit, ifx_itarget, ifx_di, ifx_di_status,
                bkk_ilimit, bkk_itarget, bkk_di, bkk_di_status,
                di_diff_ifx_cypress, di_diff_bkk_cypress, di_diff_bkk_ifx, all_models_agree
            FROM comp_db.spc_model_comparison",
            [],
        )?;
        tx.commit()?;
        Ok(inserted)
    })();

    let _ = conn.execute("DETACH DATABASE comp_db", []);
    res
}
