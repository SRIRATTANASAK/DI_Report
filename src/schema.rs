//! Database schema (SPEC §3.1, §3.4) and Excel header -> column map (SPEC §3.3).

#[derive(Clone, Copy)]
pub enum Kind {
    Text,
    Real,
}
use Kind::{Real as R, Text as T};

/// (Excel header, DB column, type). `ch_id` and `ckc_id` are handled separately.
pub const COLUMNS: &[(&str, &str, Kind)] = &[
    ("Parameter", "parameter_raw", T), ("Lotnumber", "lot_number", T), ("MachineID", "machine_id", T),
    ("Device", "device", T), ("LotOwner", "lot_owner", T), ("Process", "process_raw", T),
    ("Package", "package", T), ("Characteristic", "characteristic", T), ("Materialtype", "material_type", T),
    ("Recipe", "recipe", T), ("PackageGroup", "package_group", T), ("SRO_BallSize", "sro_ball_size", T),
    ("LotNumberOfFlux", "lot_number_of_flux", T), ("SubstratePartNumber", "substrate_part_number", T),
    ("MaterialLotNumber", "material_lot_number", T), ("MaterialPartNumber", "material_part_number", T),
    ("IDVFamily", "idv_family", T), ("LeadFrameNumber", "lead_frame_number", T), ("MoldPress", "mold_press", T),
    ("not_usedE19", "not_used_e19", T), ("not_usedE20", "not_used_e20", T), ("Graphics", "graphics", T),
    ("ChartName", "chart_name", T), ("ChartDesc", "chart_desc", T),
    ("n(smp)", "sample_size", R), ("k(tot)", "k_total", R), ("mean(x)", "xbar", R), ("r-bar", "rbar", R),
    ("S-bar", "sigma_bar", R), ("S(x)", "sigma_means", R), ("S", "sigma_all", R),
    ("mean of mean", "xbar_bar", R), ("mean(xi)", "mean_xi", R),
    ("USL", "usl", R), ("target", "target_value", R), ("LSL", "lsl", R),
    ("C.MV UCL", "ucl_mean", R), ("C.MV CCL", "cl_mean", R), ("C.MV LCL", "lcl_mean", R),
    ("C.R UCL", "ucl_range", R), ("C.R CCL", "cl_range", R), ("C.R LCL", "lcl_range", R),
    ("DI", "di", R), ("d1", "d1", R), ("d2", "d2", R), ("d3", "d3", R),
    ("Cp", "cp_jedec", R), ("Cpk", "cpk_jedec", R), ("Cpu", "cpu_jedec", R), ("cpl", "cpl_jedec", R),
    ("CpAIAG", "cp_aiag", R), ("CpkAIAG", "cpk_aiag", R), ("Cpk_cu", "cpu_aiag", R), ("Cpk_cl", "cpl_aiag", R),
    ("CpkAIAG CI", "cpk_aiag_ci", T), ("Violations", "violations", T),
    ("V-CL", "v_cl", R), ("V-Total", "v_total", R), ("#NC", "cnt_nc", R), ("#Viol", "cnt_viol", R),
    ("V-Spec", "v_spec", R), ("n (soos)", "n_soos", R), ("#OOS", "cnt_oos", R), ("#OOC", "cnt_ooc", R),
    ("CL_Review_Mean", "cl_review_mean", R),
    ("MV UCL", "suggest_ucl_mean", R), ("mean target", "suggest_cl_mean", R), ("MV LCL", "suggest_lcl_mean", R),
    ("S UCL", "suggest_ucl_range", R), ("S CCL", "suggest_cl_range", R), ("S LCL", "suggest_lcl_range", R),
    ("end date", "end_date", T), ("mean UCL", "mean_ucl", R), ("mean CL", "mean_cl", R),
    ("mean LCL", "mean_lcl", R), ("R UCL", "r_ucl", R), ("R CL", "r_cl", R), ("R LCL", "r_lcl", R),
];

/// (header variant seen in files, canonical header)
pub const ALIASES: &[(&str, &str)] = &[("SubstratelPartNumber", "SubstratePartNumber")];

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS raw_rows (
  id INTEGER PRIMARY KEY,
  week_id TEXT NOT NULL, tier TEXT NOT NULL, tier_rank INTEGER NOT NULL,
  src_file TEXT NOT NULL, src_row INTEGER NOT NULL, file_sha256 TEXT, row_hash TEXT,
  ch_id INTEGER, sub_channel INTEGER NOT NULL DEFAULT 0,
  chart_name TEXT, chart_desc TEXT,
  parameter_raw TEXT, lot_number TEXT, machine_id TEXT, device TEXT, lot_owner TEXT,
  process_raw TEXT, package TEXT, characteristic TEXT, material_type TEXT, recipe TEXT,
  package_group TEXT, sro_ball_size TEXT, lot_number_of_flux TEXT, substrate_part_number TEXT,
  material_lot_number TEXT, material_part_number TEXT, idv_family TEXT, lead_frame_number TEXT,
  mold_press TEXT, not_used_e19 TEXT, not_used_e20 TEXT, graphics TEXT,
  k_total REAL, sample_size REAL, xbar REAL, rbar REAL, sigma_bar REAL, sigma_means REAL,
  sigma_all REAL, xbar_bar REAL, mean_xi REAL, usl REAL, target_value REAL, lsl REAL,
  ucl_mean REAL, cl_mean REAL, lcl_mean REAL, ucl_range REAL, cl_range REAL, lcl_range REAL,
  di REAL, d1 REAL, d2 REAL, d3 REAL,
  cp_jedec REAL, cpk_jedec REAL, cpu_jedec REAL, cpl_jedec REAL,
  cp_aiag REAL, cpk_aiag REAL, cpu_aiag REAL, cpl_aiag REAL, cpk_aiag_ci TEXT,
  violations TEXT, v_cl REAL, v_total REAL, cnt_nc REAL, cnt_viol REAL, v_spec REAL,
  n_soos REAL, cnt_oos REAL, cnt_ooc REAL, cl_review_mean REAL,
  suggest_ucl_mean REAL, suggest_cl_mean REAL, suggest_lcl_mean REAL,
  suggest_ucl_range REAL, suggest_cl_range REAL, suggest_lcl_range REAL,
  end_date TEXT, mean_ucl REAL, mean_cl REAL, mean_lcl REAL, r_ucl REAL, r_cl REAL, r_lcl REAL,
  extra_json TEXT,
  UNIQUE(week_id, src_file, src_row)
);
CREATE INDEX IF NOT EXISTS ix_raw_key ON raw_rows(week_id, ch_id, sub_channel, tier_rank);
CREATE TABLE IF NOT EXISTS dim_week (week_id TEXT PRIMARY KEY, iso_year INTEGER, iso_week INTEGER, start_date TEXT, end_date TEXT);
CREATE TABLE IF NOT EXISTS dim_parameter (ch_id INTEGER PRIMARY KEY, area TEXT, parameter_name TEXT, spc_parameter TEXT,
  a_code TEXT, category TEXT, ifx_category TEXT, wer TEXT, process TEXT);
CREATE TABLE IF NOT EXISTS import_log (week_id TEXT, src_file TEXT, file_sha256 TEXT, rows_in INTEGER, rows_kept INTEGER, warning TEXT, imported_at TEXT);
CREATE TABLE IF NOT EXISTS excluded (week_id TEXT, src_file TEXT, ch_id INTEGER, sub_channel INTEGER, k_total REAL, reason TEXT);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT);
CREATE VIEW IF NOT EXISTS v_selected AS
SELECT * FROM (
  SELECT r.*, ROW_NUMBER() OVER (
           PARTITION BY r.week_id, r.ch_id, r.sub_channel
           ORDER BY r.tier_rank, r.src_file, r.src_row
         ) AS rn
  FROM raw_rows r
  WHERE r.k_total IS NOT NULL
    AND r.k_total > (SELECT CAST(value AS REAL) FROM settings WHERE key='min_samples')
) WHERE rn = 1;
";
