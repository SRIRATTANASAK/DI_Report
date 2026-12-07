//! Database schema v2 (REQ-S01..S03) and Excel header -> column map.

#[derive(Clone, Copy)]
pub enum Kind {
    Text,
    Real,
    Int,
}
use Kind::{Int as I, Real as R, Text as T};

/// (Excel header, DB column, type). `ch_id` and `ckc_id` are handled separately.
/// 20 lot columns are excluded per REQ-S01.
pub const COLUMNS: &[(&str, &str, Kind)] = &[
    ("Parameter", "raw_parameter", T),
    ("Process", "raw_process", T),
    ("ChartName", "chart_name", T),
    ("ChartDesc", "chart_desc", T),
    ("n(smp)", "sample_size", R),
    ("k(tot)", "sample_total", I),
    ("mean(x)", "x_bar", R),
    ("r-bar", "r_bar", R),
    ("S-bar", "s_bar", R),
    ("S(x)", "sigma_means", R),
    ("S", "sigma_all", R),
    ("mean of mean", "x_barbar", R),
    ("mean(xi)", "mean_xi", R),
    ("USL", "usl", R),
    ("target", "spec_target", R),
    ("LSL", "lsl", R),
    ("C.MV UCL", "current_ucl_mean", R),
    ("C.MV CCL", "current_cl_mean", R),
    ("C.MV LCL", "current_lcl_mean", R),
    ("C.R UCL", "current_ucl_range", R),
    ("C.R CCL", "current_cl_range", R),
    ("C.R LCL", "current_lcl_range", R),
    ("DI", "di", R),
    ("d1", "d1", R),
    ("d2", "d2", R),
    ("d3", "d3", R),
    ("Cp", "cp_jedec", R),
    ("Cpk", "cpk_jedec", R),
    ("Cpu", "cpu_jedec", R),
    ("cpl", "cpl_jedec", R),
    ("CpAIAG", "cp_aiag", R),
    ("CpkAIAG", "cpk_aiag", R),
    ("Cpk_cu", "cpu_aiag", R),
    ("Cpk_cl", "cpl_aiag", R),
    ("CpkAIAG CI", "cpk_aiag_ci", T),
    ("Violations", "violations_summary", T),
    ("V-CL", "v_cl", R),
    ("V-Total", "v_total", R),
    ("#NC", "nc_count", I),
    ("#Viol", "viol_count", I),
    ("V-Spec", "v_spec", R),
    ("n (soos)", "n_soos", R),
    ("#OOS", "oos_count", I),
    ("#OOC", "ooc_count", I),
    ("CL_Review_Mean", "review_control_limit", R),
    ("MV UCL", "suggest_ucl_mean", R),
    ("mean target", "suggest_cl_mean", R),
    ("MV LCL", "suggest_lcl_mean", R),
    ("S UCL", "suggest_ucl_range", R),
    ("S CCL", "suggest_cl_range", R),
    ("S LCL", "suggest_lcl_range", R),
    ("end date", "end_date", T),
    ("mean UCL", "mean_ucl_text", T),
    ("mean CL", "mean_cl_text", T),
    ("mean LCL", "mean_lcl_text", T),
    ("R UCL", "r_ucl_text", T),
    ("R CL", "r_cl_text", T),
    ("R LCL", "r_lcl_text", T),
];

/// (header variant seen in files, canonical header)
pub const ALIASES: &[(&str, &str)] = &[("SubstratelPartNumber", "SubstratePartNumber")];

/// Separate from SCHEMA so that `import --comparison` can rebuild this table (REQ-D09).
/// source_record_id repeats in the source, so it is not unique.
pub const COMPARISON_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS model_comparison (
    record_id               INTEGER PRIMARY KEY AUTOINCREMENT,
    source_record_id        INTEGER NOT NULL,
    report_year             INTEGER NOT NULL,
    report_week             TEXT NOT NULL,
    year_week_key           INTEGER NOT NULL,
    area                    TEXT,
    process                 TEXT,
    parameter_name          TEXT,
    category                TEXT,
    ifx_category            TEXT,
    wer                     TEXT,
    period_name             TEXT,
    is_waterfall_summary    INTEGER,
    spc_channel             INTEGER,
    sub_channel             INTEGER,
    chart_name              TEXT,
    chart_desc              TEXT,
    sample_size             REAL,
    sample_total            INTEGER,
    x_bar                   REAL,
    r_bar                   REAL,
    usl                     REAL,
    spec_target             REAL,
    lsl                     REAL,
    current_ucl_mean        REAL,
    current_cl_mean         REAL,
    current_lcl_mean        REAL,
    suggest_ucl_mean        REAL,
    suggest_cl_mean         REAL,
    suggest_lcl_mean        REAL,
    sigma_means             REAL,
    cpk_jedec               REAL,
    cpk_aiag                REAL,
    wol                     REAL,
    col                     REAL,
    cypress_ilimit          REAL,
    cypress_itarget         REAL,
    cypress_di              REAL,
    cypress_di_status       TEXT,
    ifx_ilimit              REAL,
    ifx_itarget             REAL,
    ifx_di                  REAL,
    ifx_di_status           TEXT,
    bkk_ilimit              REAL,
    bkk_itarget             REAL,
    bkk_di                  REAL,
    bkk_di_status           TEXT,
    di_diff_ifx_cypress     REAL,
    di_diff_bkk_cypress     REAL,
    di_diff_bkk_ifx         REAL,
    all_models_agree        INTEGER
);
CREATE INDEX IF NOT EXISTS idx_comp_yw ON model_comparison(report_year, report_week);
CREATE INDEX IF NOT EXISTS idx_comp_area ON model_comparison(area, process);
";

pub const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS dim_parameters (
    param_id         INTEGER PRIMARY KEY AUTOINCREMENT,
    ch_id            INTEGER NOT NULL,
    area             TEXT NOT NULL,
    parameter_name   TEXT,
    space_parameter  TEXT,
    area_code        TEXT,
    category         TEXT,
    ifx_category     TEXT,
    wer              TEXT,
    wer_numeric      INTEGER,
    process          TEXT,
    updated_at       TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
CREATE INDEX IF NOT EXISTS idx_dim_parameters_ch_id ON dim_parameters(ch_id);
CREATE INDEX IF NOT EXISTS idx_dim_parameters_area_process ON dim_parameters(area, process);
CREATE INDEX IF NOT EXISTS idx_dim_parameters_category ON dim_parameters(ifx_category, category);

CREATE TABLE IF NOT EXISTS ingestion_batches (
    batch_id          INTEGER PRIMARY KEY AUTOINCREMENT,
    report_year       INTEGER NOT NULL,
    report_week       TEXT NOT NULL,
    week_number       INTEGER NOT NULL,
    year_week_key     INTEGER NOT NULL,
    file_area         TEXT NOT NULL,
    period_code       TEXT NOT NULL,
    period_name       TEXT NOT NULL,
    period_priority   INTEGER NOT NULL,
    source_file_name  TEXT NOT NULL,
    source_file_path  TEXT NOT NULL,
    file_sha256       TEXT,
    row_count         INTEGER NOT NULL DEFAULT 0,
    ingested_at       TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
CREATE INDEX IF NOT EXISTS idx_batches_year_week ON ingestion_batches(year_week_key, period_priority);

CREATE TABLE IF NOT EXISTS fact_spc_raw (
    record_id             INTEGER PRIMARY KEY AUTOINCREMENT,
    batch_id              INTEGER NOT NULL REFERENCES ingestion_batches(batch_id) ON DELETE CASCADE,
    report_year           INTEGER NOT NULL,
    report_week           TEXT NOT NULL,
    year_week_key         INTEGER NOT NULL,
    file_area             TEXT NOT NULL,
    period_code           TEXT NOT NULL,
    period_name           TEXT NOT NULL,
    period_priority       INTEGER NOT NULL,
    source_file_name      TEXT NOT NULL,
    src_row               INTEGER NOT NULL DEFAULT 0,
    ch_id                 INTEGER,
    ckc_id                INTEGER NOT NULL DEFAULT 0,
    merged_key            TEXT,
    chart_name            TEXT,
    chart_desc            TEXT,
    raw_parameter         TEXT,
    raw_process           TEXT,
    sample_size           REAL,
    sample_total          INTEGER,
    x_bar                 REAL,
    r_bar                 REAL,
    s_bar                 REAL,
    sigma_means           REAL,
    sigma_all             REAL,
    x_barbar              REAL,
    mean_xi               REAL,
    usl                   REAL,
    spec_target           REAL,
    lsl                   REAL,
    current_ucl_mean      REAL,
    current_cl_mean       REAL,
    current_lcl_mean      REAL,
    current_ucl_range     REAL,
    current_cl_range      REAL,
    current_lcl_range     REAL,
    di                    REAL,
    d1                    REAL,
    d2                    REAL,
    d3                    REAL,
    cp_jedec              REAL,
    cpk_jedec             REAL,
    cpu_jedec             REAL,
    cpl_jedec             REAL,
    cpk_aiag_ci           TEXT,
    cp_aiag               REAL,
    cpk_aiag              REAL,
    cpu_aiag              REAL,
    cpl_aiag              REAL,
    violations_summary    TEXT,
    v_cl                  REAL,
    v_total               REAL,
    nc_count              INTEGER,
    viol_count            INTEGER,
    v_spec                REAL,
    n_soos                REAL,
    oos_count             INTEGER,
    ooc_count             INTEGER,
    review_control_limit  REAL,
    suggest_ucl_mean      REAL,
    suggest_cl_mean       REAL,
    suggest_lcl_mean      REAL,
    suggest_ucl_range     REAL,
    suggest_cl_range      REAL,
    suggest_lcl_range     REAL,
    end_date              TEXT,
    mean_ucl_text         TEXT,
    mean_cl_text          TEXT,
    mean_lcl_text         TEXT,
    r_ucl_text            TEXT,
    r_cl_text             TEXT,
    r_lcl_text            TEXT
);
CREATE INDEX IF NOT EXISTS idx_fact_year_week_period ON fact_spc_raw(year_week_key, period_priority, sample_total);
CREATE INDEX IF NOT EXISTS idx_fact_year_week_merged ON fact_spc_raw(report_year, report_week, merged_key, period_priority, sample_total);
CREATE INDEX IF NOT EXISTS idx_fact_ooc_7days ON fact_spc_raw(period_code, report_year, report_week, sample_total);
CREATE INDEX IF NOT EXISTS idx_fact_ch_id ON fact_spc_raw(ch_id, year_week_key);
CREATE INDEX IF NOT EXISTS idx_fact_area ON fact_spc_raw(file_area, year_week_key);

CREATE TABLE IF NOT EXISTS import_log (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    report_year INTEGER,
    report_week TEXT,
    src_file    TEXT,
    file_sha256 TEXT,
    rows_in     INTEGER,
    rows_kept   INTEGER,
    warning     TEXT,
    imported_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

CREATE TABLE IF NOT EXISTS excluded (
    report_year INTEGER,
    report_week TEXT,
    src_file    TEXT,
    ch_id       INTEGER,
    ckc_id      INTEGER,
    k_total     REAL,
    reason      TEXT
);

CREATE TABLE IF NOT EXISTS settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
INSERT OR IGNORE INTO settings (key, value) VALUES ('min_samples', '25');
INSERT OR IGNORE INTO settings (key, value) VALUES ('min_samples_jn', '25');
INSERT OR IGNORE INTO settings (key, value) VALUES ('source_mode', 'empty');

CREATE TABLE IF NOT EXISTS formula_registry (
    formula_id  INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL UNIQUE,
    model       TEXT,
    expression  TEXT NOT NULL,
    description TEXT,
    is_active   INTEGER NOT NULL DEFAULT 1,
    version     INTEGER NOT NULL DEFAULT 1,
    is_system   INTEGER NOT NULL DEFAULT 0,
    updated_at  TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

CREATE TABLE IF NOT EXISTS formula_history (
    history_id      INTEGER PRIMARY KEY AUTOINCREMENT,
    formula_id      INTEGER NOT NULL,
    name            TEXT NOT NULL,
    model           TEXT,
    expression      TEXT NOT NULL,
    version         INTEGER NOT NULL,
    archived_at     TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

CREATE TABLE IF NOT EXISTS data_edit_history (
    edit_id     INTEGER PRIMARY KEY AUTOINCREMENT,
    table_name  TEXT NOT NULL,
    record_id   INTEGER NOT NULL,
    column_name TEXT NOT NULL,
    old_value   TEXT,
    new_value   TEXT,
    edited_at   TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

-- v_selected: Waterfall H -> J -> N before dim_parameters join (REQ-D01, REQ-D06, REQ-C03)
DROP VIEW IF EXISTS v_selected;
CREATE VIEW v_selected AS
WITH QualifiedPeriods AS (
    SELECT *
    FROM fact_spc_raw
    WHERE (period_code = 'H' AND sample_total > (SELECT CAST(value AS REAL) FROM settings WHERE key='min_samples'))
       OR (period_code IN ('J', 'N') AND sample_total >= (SELECT CAST(value AS REAL) FROM settings WHERE key='min_samples_jn'))
),
WaterfallRanked AS (
    SELECT
        q.*,
        ROW_NUMBER() OVER (
            PARTITION BY q.report_year, q.report_week, q.merged_key
            ORDER BY q.period_priority ASC, q.source_file_name ASC, q.src_row ASC, q.record_id ASC
        ) AS priority_rank
    FROM QualifiedPeriods q
)
SELECT * FROM WaterfallRanked WHERE priority_rank = 1;

-- vw_summary_report: exact 69 columns matching legacy schema.sql (REQ-S02, REQ-D02)
DROP VIEW IF EXISTS vw_summary_report;
CREATE VIEW vw_summary_report AS
SELECT
    w.record_id                                             AS [Record_Id],
    w.report_year                                           AS [Report_Year],
    w.report_week                                           AS [Report_Week],
    w.year_week_key                                         AS [Year_Week_Key],
    w.ch_id                                                 AS [SPC Channel],
    w.chart_name                                            AS [ChartName],
    w.ckc_id                                                AS [Sub SPC Channel],
    w.chart_desc                                            AS [ChartDesc],
    CASE
        WHEN UPPER(REPLACE(REPLACE(TRIM(COALESCE(p.area, w.file_area)), '_', '-'), ' ', '-')) = 'EOL' THEN 'EOL'
        WHEN UPPER(REPLACE(REPLACE(TRIM(COALESCE(p.area, w.file_area)), '_', '-'), ' ', '-')) = 'FOL' THEN 'FOL'
        WHEN UPPER(REPLACE(REPLACE(TRIM(COALESCE(p.area, w.file_area)), '_', '-'), ' ', '-')) = 'TMSP' THEN 'TMSP'
        WHEN UPPER(REPLACE(REPLACE(TRIM(COALESCE(p.area, w.file_area)), '_', '-'), ' ', '-')) IN ('PRE-ASSY', 'PREASSY') THEN 'Pre-Assy'
        ELSE TRIM(COALESCE(p.area, w.file_area))
    END AS [Area],
    COALESCE(p.process, w.raw_process)                      AS [Process],
    COALESCE(p.parameter_name, w.raw_parameter)             AS [Parameter],
    w.period_name                                           AS [Period],
    p.ifx_category                                          AS [IFX Category],
    p.category                                              AS [Category],
    'N > 25'                                                AS [Number of Total Sample],
    w.sample_size                                           AS [Sample Size],
    w.sample_total                                          AS [Number of Samples Total],
    w.x_bar                                                 AS [X-Bar],
    w.r_bar                                                 AS [R-Bar],
    w.s_bar                                                 AS [Sigma-bar],
    w.sigma_means                                           AS [Sigma of Means],
    w.sigma_all                                             AS [Sigma of All Raw Values],
    ROUND(w.usl, 2)                                         AS [USL],
    ROUND(w.spec_target, 2)                                 AS [Spec Target],
    ROUND(w.lsl, 2)                                         AS [LSL],
    w.current_ucl_mean                                      AS [Current UCL(Mean)],
    w.current_cl_mean                                       AS [Current CL(Mean)],
    w.current_lcl_mean                                      AS [Current LCL(Mean)],
    w.current_ucl_range                                     AS [Current UCL(Range)],
    w.current_cl_range                                      AS [Current CL(Range)],
    w.current_lcl_range                                     AS [Current LCL(Range)],
    ROUND(w.di, 2)                                          AS [DI],
    ROUND(w.d1, 2)                                          AS [d1],
    ROUND(w.d2, 2)                                          AS [d2],
    ROUND(w.d3, 2)                                          AS [d3],
    ROUND(w.cp_jedec, 2)                                    AS [Cp(JEDEC)],
    ROUND(w.cpu_jedec, 2)                                   AS [Cpu(JEDEC)],
    ROUND(w.cpl_jedec, 2)                                   AS [Cpl(JEDEC)],
    ROUND(w.cpk_jedec, 2)                                   AS [Cpk(JEDEC)],
    ROUND(w.cp_aiag, 2)                                     AS [Cp(AIAG)],
    ROUND(w.cpu_aiag, 2)                                    AS [Cpu(AIAG)],
    ROUND(w.cpl_aiag, 2)                                    AS [Cpl(AIAG)],
    ROUND(w.cpk_aiag, 2)                                    AS [Cpk(AIAG)],
    w.review_control_limit                                  AS [Review Control limit 1=Yes],
    w.suggest_ucl_mean                                      AS [Suggest UCL(Mean)],
    w.suggest_cl_mean                                       AS [Suggest CL(Mean)],
    w.suggest_lcl_mean                                      AS [Suggest LCL(Mean)],
    w.suggest_ucl_range                                     AS [Suggest UCL(Range)],
    w.suggest_cl_range                                      AS [Suggest CL(Range)],
    w.suggest_lcl_range                                     AS [Suggest LCL(Range)],
    CASE WHEN w.di >= 0.7 THEN 'Pass' ELSE 'Fail' END       AS [DI_Status],
    CASE WHEN w.d1 >= 0.7 THEN 'Pass' ELSE 'Fail' END       AS [d1_Status],
    CASE WHEN w.d2 >= 0.7 THEN 'Pass' ELSE 'Fail' END       AS [d2_Status],
    CASE WHEN w.d3 >= 0.7 THEN 'Pass' ELSE 'Fail' END       AS [d3_Status],
    CASE
        WHEN w.cpk_jedec > 2.0 THEN 'Cpk > 2.0'
        WHEN w.cpk_jedec >= 1.5 THEN '1.5 < Cpk < 2'
        ELSE 'Cpk < 1.5'
    END                                                     AS [Cpk(JEDEC)_Status],
    CASE
        WHEN w.cpk_aiag >= 2.0 THEN 'Cpk > 2.0'
        WHEN w.cpk_aiag >= 1.67 THEN '1.67 < Cpk < 2.0'
        ELSE 'Cpk < 1.67'
    END                                                     AS [Cpk(AIAG)_Status],
    CASE
        WHEN ROUND(w.cpk_jedec, 2) < 1.5 THEN 'Cpk < 1.5'
        WHEN ROUND(w.cpk_jedec, 2) < 2.0 THEN '1.5 < Cpk <2.0'
        ELSE 'Cpk > 2.0'
    END                                                     AS [Cpk(JEDEC) Status],
    CASE
        WHEN ROUND(w.cpk_aiag, 2) < 1.67 THEN 'Cpk < 1.67'
        WHEN ROUND(w.cpk_aiag, 2) < 2.0 THEN '1.67 < Cpk <2.0'
        ELSE 'Cpk > 2'
    END                                                     AS [Cpk(AIAG) Status],
    CASE WHEN ROUND(w.di, 2) < 0.7 THEN 'Fail' ELSE 'Pass' END AS [DI status],
    CASE WHEN ROUND(w.d1, 2) < 0.7 THEN 'Fail' ELSE 'Pass' END AS [d1 Status],
    CASE WHEN ROUND(w.d2, 2) < 0.7 THEN 'Fail' ELSE 'Pass' END AS [d2 Status],
    (COALESCE(w.current_ucl_mean, 0) - COALESCE(w.current_cl_mean, 0)) AS [3Sigma_Old],
    (COALESCE(w.suggest_ucl_mean, 0) - COALESCE(w.suggest_cl_mean, 0)) AS [3Sigma_New],
    CASE
        WHEN (COALESCE(w.suggest_ucl_mean, 0) - COALESCE(w.suggest_cl_mean, 0)) != 0
        THEN (COALESCE(w.current_ucl_mean, 0) - COALESCE(w.current_cl_mean, 0)) / (COALESCE(w.suggest_ucl_mean, 0) - COALESCE(w.suggest_cl_mean, 0))
        ELSE NULL
    END                                                     AS [Cpc],
    CASE
        WHEN ROUND(w.d2, 2) >= 0.7 THEN 'Control Limits OK'
        WHEN ((COALESCE(w.current_ucl_mean, 0) - COALESCE(w.current_cl_mean, 0)) / NULLIF(COALESCE(w.suggest_ucl_mean, 0) - COALESCE(w.suggest_cl_mean, 0), 0)) > 1.0 THEN 'Control Limis too wide'
        ELSE 'Control limits too tight'
    END                                                     AS [Control Limits Condition],
    CASE WHEN ROUND(w.d3, 2) > 0.7 THEN 'Pass' ELSE 'Fail' END AS [d3 Status],
    CASE
        WHEN ROUND(w.d3, 2) > 0.7 THEN 'Process Average Center'
        WHEN (COALESCE(w.current_cl_mean, 0) - COALESCE(w.suggest_cl_mean, 0)) < 0 THEN 'Process average Shift Down'
        ELSE 'Process average Shift up'
    END                                                     AS [Process Average Status],
    w.suggest_ucl_mean                                      AS [Propose UCL],
    w.suggest_cl_mean                                       AS [Propose CL]
FROM v_selected w
LEFT JOIN dim_parameters p ON w.ch_id = p.ch_id
WHERE (w.sample_size IS NULL OR w.sample_size != 2000);

DROP VIEW IF EXISTS vw_ooc_7days;
CREATE VIEW vw_ooc_7days AS
SELECT
    w.record_id                                             AS [Record_Id],
    w.report_year                                           AS [Report_Year],
    w.report_week                                           AS [Report_Week],
    w.year_week_key                                         AS [Year_Week_Key],
    w.ch_id                                                 AS [SPC Channel],
    w.chart_name                                            AS [ChartName],
    w.ckc_id                                                AS [Sub SPC Channel],
    w.chart_desc                                            AS [ChartDesc],
    CASE
        WHEN UPPER(REPLACE(REPLACE(TRIM(COALESCE(p.area, w.file_area)), '_', '-'), ' ', '-')) = 'EOL' THEN 'EOL'
        WHEN UPPER(REPLACE(REPLACE(TRIM(COALESCE(p.area, w.file_area)), '_', '-'), ' ', '-')) = 'FOL' THEN 'FOL'
        WHEN UPPER(REPLACE(REPLACE(TRIM(COALESCE(p.area, w.file_area)), '_', '-'), ' ', '-')) = 'TMSP' THEN 'TMSP'
        WHEN UPPER(REPLACE(REPLACE(TRIM(COALESCE(p.area, w.file_area)), '_', '-'), ' ', '-')) IN ('PRE-ASSY', 'PREASSY') THEN 'Pre-Assy'
        ELSE TRIM(COALESCE(p.area, w.file_area))
    END AS [Area],
    COALESCE(p.process, w.raw_process)                      AS [Process],
    COALESCE(p.parameter_name, w.raw_parameter)             AS [Parameter],
    w.period_name                                           AS [Period],
    p.ifx_category                                          AS [IFX Category],
    p.category                                              AS [Category],
    p.wer                                                   AS [WER],
    w.sample_size                                           AS [Sample Size],
    w.sample_total                                          AS [Number of Sample Total],
    w.x_bar                                                 AS [X-Bar],
    w.r_bar                                                 AS [R-Bar],
    w.usl                                                   AS [USL],
    w.spec_target                                           AS [Spec target],
    w.lsl                                                   AS [LSL],
    w.current_ucl_mean                                      AS [Current UCL of  Mean Chart],
    w.current_cl_mean                                       AS [Current CL of  Mean Chart],
    w.current_lcl_mean                                      AS [Current LCL of  Mean Chart],
    w.current_ucl_range                                     AS [Current UCL of  Range Chart],
    w.current_cl_range                                      AS [Current CL of  Range Chart],
    w.current_lcl_range                                     AS [Current LCL of  Range Chart],
    w.violations_summary                                    AS [Violations Summary],
    w.nc_count                                              AS [#No Comment Violation],
    w.oos_count                                             AS [#Out of Specification],
    w.ooc_count                                             AS [#Out of Control]
FROM fact_spc_raw w
LEFT JOIN dim_parameters p ON w.ch_id = p.ch_id
WHERE w.period_code = 'H'
  AND w.sample_total IS NOT NULL
  AND w.sample_total != 0;

DROP VIEW IF EXISTS vw_weekly_kpi_summary;
CREATE VIEW vw_weekly_kpi_summary AS
SELECT
    [Report_Year],
    [Report_Week],
    [Year_Week_Key],
    [Area],
    COUNT(*)                                                                AS [Total_Active_Channels],
    SUM(CASE WHEN [DI_Status] = 'Pass' THEN 1 ELSE 0 END)                   AS [DI_Pass_Count],
    SUM(CASE WHEN [DI_Status] = 'Fail' THEN 1 ELSE 0 END)                   AS [DI_Fail_Count],
    ROUND(100.0 * SUM(CASE WHEN [DI_Status] = 'Pass' THEN 1 ELSE 0 END) / COUNT(*), 2) AS [DI_Pass_Pct],
    SUM(CASE WHEN [Cpk(JEDEC)_Status] = 'Cpk < 1.5' THEN 1 ELSE 0 END)      AS [Cpk_JEDEC_Fail_Count],
    SUM(CASE WHEN [Cpk(AIAG)_Status] = 'Cpk < 1.67' THEN 1 ELSE 0 END)      AS [Cpk_AIAG_Fail_Count],
    ROUND(AVG([Cpk(JEDEC)]), 2)                                             AS [Avg_Cpk_JEDEC],
    ROUND(AVG([DI]), 2)                                                     AS [Avg_DI]
FROM vw_summary_report
GROUP BY [Report_Year], [Report_Week], [Year_Week_Key], [Area];
";

pub const EXPORT_VIEWS_SQL: &str = r#"
DROP VIEW IF EXISTS v_export_summary;
CREATE VIEW v_export_summary AS
SELECT
    [Record_Id] AS record_id,
    [Report_Year] AS report_year,
    [Report_Week] AS report_week,
    [Year_Week_Key] AS year_week_key,
    [SPC Channel] AS spc_channel,
    [ChartName] AS chart_name,
    [Sub SPC Channel] AS sub_spc_channel,
    [ChartDesc] AS chart_desc,
    [Area] AS area,
    [Process] AS process,
    [Parameter] AS parameter,
    [Period] AS period,
    [IFX Category] AS ifx_category,
    [Category] AS category,
    [Number of Total Sample] AS number_of_total_sample,
    [Sample Size] AS sample_size,
    [Number of Samples Total] AS number_of_samples_total,
    [X-Bar] AS x_bar,
    [R-Bar] AS r_bar,
    [Sigma-bar] AS sigma_bar,
    [Sigma of Means] AS sigma_of_means,
    [Sigma of All Raw Values] AS sigma_of_all_raw_values,
    [USL] AS usl,
    [Spec Target] AS spec_target,
    [LSL] AS lsl,
    [Current UCL(Mean)] AS current_ucl_mean,
    [Current CL(Mean)] AS current_cl_mean,
    [Current LCL(Mean)] AS current_lcl_mean,
    [Current UCL(Range)] AS current_ucl_range,
    [Current CL(Range)] AS current_cl_range,
    [Current LCL(Range)] AS current_lcl_range,
    [DI] AS di,
    [d1] AS d1,
    [d2] AS d2,
    [d3] AS d3,
    [Cp(JEDEC)] AS cp_jedec,
    [Cpu(JEDEC)] AS cpu_jedec,
    [Cpl(JEDEC)] AS cpl_jedec,
    [Cpk(JEDEC)] AS cpk_jedec,
    [Cp(AIAG)] AS cp_aiag,
    [Cpu(AIAG)] AS cpu_aiag,
    [Cpl(AIAG)] AS cpl_aiag,
    [Cpk(AIAG)] AS cpk_aiag,
    [Review Control limit 1=Yes] AS review_control_limit,
    [Suggest UCL(Mean)] AS suggest_ucl_mean,
    [Suggest CL(Mean)] AS suggest_cl_mean,
    [Suggest LCL(Mean)] AS suggest_lcl_mean,
    [Suggest UCL(Range)] AS suggest_ucl_range,
    [Suggest CL(Range)] AS suggest_cl_range,
    [Suggest LCL(Range)] AS suggest_lcl_range,
    [DI_Status] AS di_status,
    [d1_Status] AS d1_status,
    [d2_Status] AS d2_status,
    [d3_Status] AS d3_status,
    [Cpk(JEDEC)_Status] AS cpk_jedec_status,
    [Cpk(AIAG)_Status] AS cpk_aiag_status,
    [Cpk(JEDEC) Status] AS cpk_jedec_status_raw,
    [Cpk(AIAG) Status] AS cpk_aiag_status_raw,
    [DI status] AS di_status_raw,
    [d1 Status] AS d1_status_raw,
    [d2 Status] AS d2_status_raw,
    [3Sigma_Old] AS three_sigma_old,
    [3Sigma_New] AS three_sigma_new,
    [Cpc] AS cpc,
    [Control Limits Condition] AS control_limits_condition,
    [d3 Status] AS d3_status_raw,
    [Process Average Status] AS process_average_status,
    [Propose UCL] AS propose_ucl,
    [Propose CL] AS propose_cl
FROM vw_summary_report;

DROP VIEW IF EXISTS v_export_kpi_weekly;
CREATE VIEW v_export_kpi_weekly AS
SELECT
    s.[Report_Year] AS report_year,
    s.[Report_Week] AS report_week,
    s.[Year_Week_Key] AS year_week_key,
    COUNT(*) AS total_active_channels,
    SUM(CASE WHEN s.[DI_Status] = 'Pass' THEN 1 ELSE 0 END) AS di_pass_count,
    SUM(CASE WHEN s.[DI_Status] = 'Fail' THEN 1 ELSE 0 END) AS di_fail_count,
    ROUND(100.0 * SUM(CASE WHEN s.[DI_Status] = 'Pass' THEN 1 ELSE 0 END) / NULLIF(COUNT(*), 0), 2) AS di_pass_pct,
    SUM(CASE WHEN s.[Cpk(JEDEC)_Status] = 'Cpk >= 1.5' THEN 1 ELSE 0 END) AS cpk_jedec_pass_count,
    ROUND(100.0 * SUM(CASE WHEN s.[Cpk(JEDEC)_Status] = 'Cpk >= 1.5' THEN 1 ELSE 0 END) / NULLIF(COUNT(*), 0), 2) AS cpk_jedec_pass_pct,
    SUM(CASE WHEN s.[Cpk(AIAG)_Status] = 'Cpk >= 1.67' THEN 1 ELSE 0 END) AS cpk_aiag_pass_count,
    ROUND(100.0 * SUM(CASE WHEN s.[Cpk(AIAG)_Status] = 'Cpk >= 1.67' THEN 1 ELSE 0 END) / NULLIF(COUNT(*), 0), 2) AS cpk_aiag_pass_pct,
    ROUND(AVG(s.[Cpk(JEDEC)]), 2) AS avg_cpk_jedec,
    ROUND(AVG(s.[DI]), 2) AS avg_di,
    (SELECT COUNT(*) FROM vw_ooc_7days o WHERE o.[Report_Year] = s.[Report_Year] AND o.[Report_Week] = s.[Report_Week]) AS ooc_count
FROM vw_summary_report s
GROUP BY s.[Report_Year], s.[Report_Week], s.[Year_Week_Key];

DROP VIEW IF EXISTS v_export_comparison;
CREATE VIEW v_export_comparison AS
SELECT * FROM model_comparison;
"#;

pub fn normalize_area(raw: &str) -> (String, bool) {
    let trimmed = raw.trim();
    let key = trimmed.to_ascii_uppercase().replace(['_', ' '], "-");
    match key.as_str() {
        "EOL" => ("EOL".to_string(), true),
        "FOL" => ("FOL".to_string(), true),
        "TMSP" => ("TMSP".to_string(), true),
        "PRE-ASSY" | "PREASSY" => ("Pre-Assy".to_string(), true),
        _ => (trimmed.to_string(), false),
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_area;

    #[test]
    fn test_normalize_area_canonical() {
        assert_eq!(normalize_area("eol"), ("EOL".to_string(), true));
        assert_eq!(normalize_area(" Eol "), ("EOL".to_string(), true));
        assert_eq!(normalize_area("fol"), ("FOL".to_string(), true));
        assert_eq!(normalize_area("tmsp"), ("TMSP".to_string(), true));
        assert_eq!(normalize_area("PRE-ASSY"), ("Pre-Assy".to_string(), true));
        assert_eq!(normalize_area("PREASSY"), ("Pre-Assy".to_string(), true));
        assert_eq!(normalize_area("PRE ASSY"), ("Pre-Assy".to_string(), true));
        assert_eq!(normalize_area("pre-assy"), ("Pre-Assy".to_string(), true));
        assert_eq!(normalize_area("Pre_Assy"), ("Pre-Assy".to_string(), true));
    }

    #[test]
    fn test_normalize_area_unknown() {
        assert_eq!(normalize_area(" XYZ "), ("XYZ".to_string(), false));
        assert_eq!(normalize_area("ABC"), ("ABC".to_string(), false));
    }
}
