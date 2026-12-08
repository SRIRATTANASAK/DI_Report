//! eframe + egui_extras 6-tab GUI (REQ-G01..G13, REQ-X01..X05).

use anyhow::Result;
use eframe::egui;
use egui_extras::{Column, TableBuilder};
use rusqlite::{params, Connection};
use rust_xlsxwriter::{Format, Workbook};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::formula::{add_formula, eval_expr, parse_expr, set_formula, set_formula_active};
use crate::import_db::{import_comparison_db, import_from_master_db};
use crate::ingest::{ingest_parameters, ingest_week};
use crate::oneoff_import::{
    auto_guess_mapping, import_one_off_file, parse_tabular_file, BadRow, DuplicatePolicy,
    FileEncoding, ParsedFile, TARGET_FIELDS,
};
use crate::report::{
    load_targets, query_area_pivot, query_db_badges, query_kpis, query_trend, query_years_weeks,
    save_targets, verify_summary_text, KpiSummary, PivotTable, TargetsConfig, TrendRow,
};

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    ExecutiveSummary,
    SummaryReport,
    Ooc7Days,
    ComparisonAndFormula,
    IngestData,
    DataEditor,
    Trend,
}

#[derive(PartialEq, Clone, Copy)]
enum AppTheme {
    Sky,
    Mint,
    WarmCream,
}

impl AppTheme {
    fn bg(&self) -> egui::Color32 {
        match self {
            AppTheme::Sky => egui::Color32::from_rgb(0xEA, 0xF4, 0xFF),
            AppTheme::Mint => egui::Color32::from_rgb(0xE8, 0xF8, 0xF0),
            AppTheme::WarmCream => egui::Color32::from_rgb(0xFF, 0xF6, 0xE5),
        }
    }
    #[allow(dead_code)]
    fn strip(&self) -> egui::Color32 {
        match self {
            AppTheme::Sky => egui::Color32::from_rgb(0xD6, 0xE8, 0xFF),
            AppTheme::Mint => egui::Color32::from_rgb(0xD3, 0xF0, 0xE0),
            AppTheme::WarmCream => egui::Color32::from_rgb(0xFF, 0xE8, 0xBF),
        }
    }
}

#[derive(Clone)]
struct TableData {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl TableData {
    fn empty() -> Self {
        Self { headers: vec![], rows: vec![] }
    }
}

pub struct CpkApp {
    db_path: PathBuf,
    data_root: PathBuf,
    active_tab: Tab,
    years_weeks: Vec<(i64, String)>,
    selected_year: i64,
    selected_week: String,
    cat_abc_only: bool,
    area_filter: String,
    search_text: String,
    badges: (i64, i64, i64),
    kpi: KpiSummary,
    pivots: Vec<Result<PivotTable, String>>,
    summary_table: TableData,
    ooc_table: TableData,
    comp_table: TableData,
    formulas: Vec<(i64, String, String, String, i64, i64, i64)>, // id, name, model, expr, active, ver, is_sys
    new_f_name: String,
    new_f_model: String,
    new_f_expr: String,
    formula_msg: String,
    formula_preview: Vec<(String, String)>,
    status_msg: String,
    ingest_year_str: String,
    ingest_week_str: String,
    from_db_path_str: String,
    comp_db_path_str: String,
    bg_busy: Arc<Mutex<bool>>,
    bg_log: Arc<Mutex<String>>,
    // P3: DB picker, read-only, D9b note
    db_input_str: String,
    read_only: bool,
    pending_create_db: Option<PathBuf>,
    d9b_note: String,
    // P3: One-off import state
    oneoff_files: Vec<PathBuf>,
    oneoff_delim: usize, // 0=comma, 1=semicolon, 2=tab, 3=pipe
    oneoff_enc: FileEncoding,
    oneoff_has_header: bool,
    oneoff_parsed: Option<ParsedFile>,
    oneoff_mapping: Vec<String>,
    oneoff_year: String,
    oneoff_week: String,
    oneoff_dup_policy: DuplicatePolicy,
    oneoff_bad_rows: Vec<BadRow>,
    verify_result_text: String,
    // P7: UI v3
    theme: AppTheme,
    targets: TargetsConfig,
    show_targets_win: bool,
    show_howto_win: bool,
    kpi_error: Option<String>,
    jump_to_pivot: Option<usize>,
    pivot_y_offsets: [f32; 7],
    trend_from: String,
    trend_to: String,
    trend_rows: Vec<TrendRow>,
}

impl CpkApp {
    pub fn new(cc: &eframe::CreationContext<'_>, db_path: PathBuf, data_root: PathBuf) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "noto_thai".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/NotoSansThai.ttf")),
        );
        fonts.font_data.insert(
            "noto_thai_bold".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/NotoSansThai-SemiBold.ttf")),
        );
        fonts.font_data.insert(
            "noto_latin_bold".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/NotoSans-SemiBold.ttf")),
        );
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "noto_thai".to_owned());
        fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "noto_thai".to_owned());
        fonts.families.insert(
            egui::FontFamily::Name("noto_bold".into()),
            vec!["noto_latin_bold".to_owned(), "noto_thai_bold".to_owned(), "noto_thai".to_owned()],
        );
        cc.egui_ctx.set_fonts(fonts);
        cc.egui_ctx.set_visuals(egui::Visuals::light());

        let db_input_str = db_path.to_string_lossy().to_string();
        let mut app = Self {
            db_path,
            data_root,
            active_tab: Tab::ExecutiveSummary,
            years_weeks: vec![],
            selected_year: 2026,
            selected_week: "LW01".to_string(),
            cat_abc_only: false,
            area_filter: "ALL".to_string(),
            search_text: String::new(),
            badges: (0, 0, 0),
            kpi: KpiSummary::default(),
            pivots: vec![],
            summary_table: TableData::empty(),
            ooc_table: TableData::empty(),
            comp_table: TableData::empty(),
            formulas: vec![],
            new_f_name: String::new(),
            new_f_model: "Custom".to_string(),
            new_f_expr: String::new(),
            formula_msg: String::new(),
            formula_preview: vec![],
            status_msg: String::new(),
            ingest_year_str: "2026".to_string(),
            ingest_week_str: "LW53".to_string(),
            from_db_path_str: String::new(),
            comp_db_path_str: String::new(),
            bg_busy: Arc::new(Mutex::new(false)),
            bg_log: Arc::new(Mutex::new(String::new())),
            db_input_str,
            read_only: false,
            pending_create_db: None,
            d9b_note: String::new(),
            oneoff_files: vec![],
            oneoff_delim: 0,
            oneoff_enc: FileEncoding::Utf8,
            oneoff_has_header: true,
            oneoff_parsed: None,
            oneoff_mapping: vec![],
            oneoff_year: "2026".to_string(),
            oneoff_week: "LW01".to_string(),
            oneoff_dup_policy: DuplicatePolicy::Skip,
            oneoff_bad_rows: vec![],
            verify_result_text: String::new(),
            theme: AppTheme::Sky,
            targets: TargetsConfig::default(),
            show_targets_win: false,
            show_howto_win: false,
            kpi_error: None,
            jump_to_pivot: None,
            pivot_y_offsets: [0.0; 7],
            trend_from: "LW01".to_string(),
            trend_to: "LW52".to_string(),
            trend_rows: vec![],
        };
        app.check_writable();
        app.refresh_all();
        app
    }

    fn check_writable(&mut self) {
        let writable = if let Some(parent) = self.db_path.parent() {
            if !parent.exists() {
                false
            } else {
                let probe = parent.join(".cpk_write_probe");
                match std::fs::write(&probe, b"ok") {
                    Ok(_) => {
                        let _ = std::fs::remove_file(&probe);
                        true
                    }
                    Err(_) => false,
                }
            }
        } else {
            false
        };
        self.read_only = !writable;
    }

    fn save_db_path_to_config(&self) {
        let cfg_path = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join("config.toml")))
            .filter(|p| p.exists())
            .unwrap_or_else(|| PathBuf::from("config.toml"));
        let mut doc = if let Ok(txt) = std::fs::read_to_string(&cfg_path) {
            txt.parse::<toml::Table>().unwrap_or_default()
        } else {
            toml::Table::new()
        };
        doc.insert(
            "db_path".to_string(),
            toml::Value::String(self.db_path.to_string_lossy().to_string()),
        );
        let _ = std::fs::write(&cfg_path, doc.to_string());
    }

    fn switch_db(&mut self, new_path: PathBuf) {
        if !new_path.exists() {
            self.pending_create_db = Some(new_path);
            return;
        }
        match crate::validate_db(&new_path) {
            Ok(_) => {
                self.db_path = new_path;
                self.db_input_str = self.db_path.to_string_lossy().to_string();
                self.check_writable();
                self.save_db_path_to_config();
                self.years_weeks.clear();
                self.refresh_all();
                self.status_msg = format!("เชื่อมต่อฐานข้อมูลสำเร็จ: {}", self.db_path.display());
            }
            Err(e) => {
                self.status_msg = format!("ไม่สามารถใช้ฐานข้อมูล: {}", e);
            }
        }
    }

    fn open_conn(&self) -> Result<Connection> {
        crate::open_ro_db(&self.db_path)
    }

    fn refresh_all(&mut self) {
        let Ok(conn) = self.open_conn() else {
            self.status_msg = format!("ไม่พบฐานข้อมูล: {}", self.db_path.display());
            return;
        };
        if let Ok(yw) = query_years_weeks(&conn) {
            if !yw.is_empty() && self.years_weeks.is_empty() {
                // D9b: open at newest week, but stay on 2026 LW01 if newest data is 2027
                if yw[0].0 >= 2027 && yw.iter().any(|(y, w)| *y == 2026 && w == "LW01") {
                    self.selected_year = 2026;
                    self.selected_week = "LW01".to_string();
                    self.d9b_note = format!("หมายเหตุ: มีข้อมูลใหม่ถึง {}-{} (เปิดที่ 2026-LW01 เป็นค่าเริ่มต้น)", yw[0].0, yw[0].1);
                } else {
                    self.selected_year = yw[0].0;
                    self.selected_week = yw[0].1.clone();
                    self.d9b_note.clear();
                }
            }
            self.years_weeks = yw;
        }
        self.badges = query_db_badges(&conn).unwrap_or((0, 0, 0));
        self.targets = load_targets(&conn);
        match query_kpis(&conn, self.selected_year, &self.selected_week, self.cat_abc_only) {
            Ok(k) => {
                self.kpi = k;
                self.kpi_error = None;
            }
            Err(e) => {
                self.kpi_error = Some(format!("KPI Error: {}", e));
            }
        }
        self.trend_rows = query_trend(
            &conn,
            self.selected_year,
            &self.trend_from,
            &self.trend_to,
            self.cat_abc_only,
            &self.targets,
        )
        .unwrap_or_default();

        self.pivots = ["jedec", "aiag", "di", "d1", "d2", "d3", "ooc"]
            .iter()
            .map(|k| {
                query_area_pivot(&conn, self.selected_year, &self.selected_week, k, self.cat_abc_only)
                    .map_err(|e| format!("{} error: {}", k, e))
            })
            .collect();

        self.summary_table = load_query_table(
            &conn,
            "SELECT * FROM vw_summary_report WHERE [Report_Year] = ?1 AND [Report_Week] = ?2",
            self.selected_year,
            &self.selected_week,
        ).unwrap_or_else(|_| TableData::empty());

        self.ooc_table = load_query_table(
            &conn,
            "SELECT * FROM vw_ooc_7days WHERE [Report_Year] = ?1 AND [Report_Week] = ?2",
            self.selected_year,
            &self.selected_week,
        ).unwrap_or_else(|_| TableData::empty());

        self.comp_table = load_query_table(
            &conn,
            "SELECT record_id, report_year, report_week, spc_channel, area, process, parameter_name, wol, col,
                    cypress_ilimit, cypress_itarget, cypress_di, cypress_di_status,
                    ifx_ilimit, ifx_itarget, ifx_di, ifx_di_status,
                    bkk_ilimit, bkk_itarget, bkk_di, bkk_di_status
             FROM model_comparison WHERE report_year = ?1 AND report_week = ?2",
            self.selected_year,
            &self.selected_week,
        ).unwrap_or_else(|_| TableData::empty());

        self.load_formulas(&conn);
        self.status_msg = format!("โหลดข้อมูลปี {} สัปดาห์ {} สำเร็จ", self.selected_year, self.selected_week);
    }

    fn load_formulas(&mut self, conn: &Connection) {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT formula_id, name, COALESCE(model,'Custom'), expression, is_active, version, is_system FROM formula_registry ORDER BY is_system DESC, formula_id ASC",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
            }) {
                self.formulas = rows.filter_map(|x| x.ok()).collect();
            }
        }
    }
}

fn load_query_table(conn: &Connection, sql: &str, year: i64, week: &str) -> Result<TableData> {
    let mut stmt = conn.prepare(sql)?;
    let col_count = stmt.column_count();
    let headers: Vec<String> = (0..col_count).map(|i| stmt.column_name(i).unwrap_or("").to_string()).collect();
    let mut rows = Vec::new();
    let mut qrows = stmt.query(params![year, week])?;
    while let Some(r) = qrows.next()? {
        let mut line = Vec::with_capacity(col_count);
        for i in 0..col_count {
            let val = match r.get_ref(i)? {
                rusqlite::types::ValueRef::Null => String::new(),
                rusqlite::types::ValueRef::Integer(v) => v.to_string(),
                rusqlite::types::ValueRef::Real(v) => format!("{:.4}", v).trim_end_matches('0').trim_end_matches('.').to_string(),
                rusqlite::types::ValueRef::Text(s) => String::from_utf8_lossy(s).to_string(),
                rusqlite::types::ValueRef::Blob(_) => "<blob>".to_string(),
            };
            line.push(val);
        }
        rows.push(line);
    }
    Ok(TableData { headers, rows })
}

fn export_csv_bom(path: &PathBuf, table: &TableData) -> Result<()> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0xEF, 0xBB, 0xBF]); // UTF-8 BOM (REQ-G11)
    let esc = |s: &str| {
        if s.contains(',') || s.contains('"') || s.contains('\n') {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    out.extend_from_slice(table.headers.iter().map(|h| esc(h)).collect::<Vec<_>>().join(",").as_bytes());
    out.push(b'\n');
    for row in &table.rows {
        out.extend_from_slice(row.iter().map(|c| esc(c)).collect::<Vec<_>>().join(",").as_bytes());
        out.push(b'\n');
    }
    std::fs::write(path, out)?;
    Ok(())
}

fn export_xlsx_table(path: &PathBuf, table: &TableData) -> Result<()> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let bold = Format::new().set_bold();
    for (c, h) in table.headers.iter().enumerate() {
        ws.write_string_with_format(0, c as u16, h, &bold)?;
    }
    for (r, row) in table.rows.iter().enumerate() {
        for (c, val) in row.iter().enumerate() {
            if let Ok(num) = val.parse::<f64>() {
                ws.write_number((r + 1) as u32, c as u16, num)?;
            } else {
                ws.write_string((r + 1) as u32, c as u16, val)?;
            }
        }
    }
    ws.autofit();
    wb.save(path)?;
    Ok(())
}

impl eframe::App for CpkApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut vis = egui::Visuals::light();
        vis.panel_fill = self.theme.bg();
        ctx.set_visuals(vis);

        egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Connect DB (.db)...").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("SQLite DB", &["db", "sqlite"]).pick_file() {
                            self.db_input_str = p.to_string_lossy().to_string();
                            self.switch_db(p);
                        }
                        ui.close_menu();
                    }
                    if ui.button("Use Default DB (data/cpk.db)").clicked() {
                        let def = PathBuf::from("data/cpk.db");
                        self.db_input_str = def.to_string_lossy().to_string();
                        self.switch_db(def);
                        ui.close_menu();
                    }
                    if ui.button("Export All Views (CSV)...").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            let db_p = self.db_path.clone();
                            let log = self.bg_log.clone();
                            std::thread::spawn(move || {
                                let res = (|| -> Result<String> {
                                    let conn = crate::open_ro_db(&db_p)?;
                                    for (view_name, file_name) in [
                                        ("v_export_summary", "v_export_summary.csv"),
                                        ("v_export_kpi_weekly", "v_export_kpi_weekly.csv"),
                                        ("v_export_comparison", "v_export_comparison.csv"),
                                    ] {
                                        let mut stmt = conn.prepare(&format!("SELECT * FROM {}", view_name))?;
                                        let cols: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
                                        let n = cols.len();
                                        let mut rows_out = Vec::new();
                                        let mut qrows = stmt.query([])?;
                                        while let Some(r) = qrows.next()? {
                                            let mut row = Vec::with_capacity(n);
                                            for i in 0..n {
                                                let v = match r.get_ref(i)? {
                                                    rusqlite::types::ValueRef::Null => String::new(),
                                                    rusqlite::types::ValueRef::Integer(x) => x.to_string(),
                                                    rusqlite::types::ValueRef::Real(x) => format!("{}", x),
                                                    rusqlite::types::ValueRef::Text(x) => String::from_utf8_lossy(x).into_owned(),
                                                    rusqlite::types::ValueRef::Blob(_) => "[blob]".to_string(),
                                                };
                                                row.push(v);
                                            }
                                            rows_out.push(row);
                                        }
                                        let tbl = TableData { headers: cols, rows: rows_out };
                                        export_csv_bom(&dir.join(file_name), &tbl)?;
                                    }
                                    Ok(format!("ส่งออก CSV ทั้ง 3 view สำเร็จที่ {}", dir.display()))
                                })();
                                *log.lock().unwrap() = match res {
                                    Ok(m) => m,
                                    Err(e) => format!("ส่งออก CSV ผิดพลาด: {}", e),
                                };
                            });
                        }
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("Data", |ui| {
                    if ui.add_enabled(!self.read_only, egui::Button::new("Import File (Excel / CSV / TXT)")).clicked() {
                        self.active_tab = Tab::IngestData;
                        ui.close_menu();
                    }
                    if ui.button("Verify DB").clicked() {
                        if let Ok(conn) = self.open_conn() {
                            match verify_summary_text(&conn) {
                                Ok((_, txt)) => self.verify_result_text = txt,
                                Err(e) => self.verify_result_text = format!("Verify Error: {}", e),
                            }
                            self.active_tab = Tab::IngestData;
                        }
                        ui.close_menu();
                    }
                    if ui.button("Refresh").clicked() {
                        self.refresh_all();
                        ui.close_menu();
                    }
                });
                ui.menu_button("View", |ui| {
                    ui.label("Theme:");
                    if ui.selectable_label(self.theme == AppTheme::Sky, "Sky (ฟ้าอ่อน)").clicked() {
                        self.theme = AppTheme::Sky;
                        ui.close_menu();
                    }
                    if ui.selectable_label(self.theme == AppTheme::Mint, "Mint (เขียวมิ้นต์)").clicked() {
                        self.theme = AppTheme::Mint;
                        ui.close_menu();
                    }
                    if ui.selectable_label(self.theme == AppTheme::WarmCream, "Warm Cream (ครีมอุ่น)").clicked() {
                        self.theme = AppTheme::WarmCream;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Reset Zoom (100%)").clicked() {
                        ctx.set_zoom_factor(1.0);
                        ui.close_menu();
                    }
                });
                ui.menu_button("Tools", |ui| {
                    if ui.button("Targets (กำหนดเป้าหมาย)...").clicked() {
                        self.show_targets_win = true;
                        ui.close_menu();
                    }
                    if ui.button("Formula Registry (คลังสูตร)").clicked() {
                        self.active_tab = Tab::ComparisonAndFormula;
                        ui.close_menu();
                    }
                    if ui.button("Open DB Folder").clicked() {
                        if let Some(dir) = self.db_path.parent() {
                            let _ = std::process::Command::new("explorer").arg(dir).spawn();
                        }
                        ui.close_menu();
                    }
                });
                ui.menu_button("Help", |ui| {
                    if ui.button("Connection Guide (HOWTO)").clicked() {
                        self.show_howto_win = true;
                        ui.close_menu();
                    }
                });
            });
        });

        if self.show_targets_win {
            let mut open = self.show_targets_win;
            egui::Window::new("กำหนดเป้าหมาย (Targets)").open(&mut open).show(ctx, |ui| {
                ui.label("เกณฑ์ Cpk คงที่: JEDEC >= 1.50 | AIAG >= 1.67 (ตามช่วงตาราง)");
                ui.separator();
                egui::Grid::new("targets_grid").show(ui, |ui| {
                    ui.label("% Cpk(JEDEC) > 1.5 (>=):");
                    ui.add(egui::DragValue::new(&mut self.targets.jedec_pct).range(0.0..=100.0).speed(0.5).suffix("%"));
                    ui.end_row();
                    ui.label("% Cpk(AIAG) > 1.67 (>=):");
                    ui.add(egui::DragValue::new(&mut self.targets.aiag_pct).range(0.0..=100.0).speed(0.5).suffix("%"));
                    ui.end_row();
                    ui.label("% Pass DI (>=):");
                    ui.add(egui::DragValue::new(&mut self.targets.di_pct).range(0.0..=100.0).speed(0.5).suffix("%"));
                    ui.end_row();
                    ui.label("% Pass d1 (>=):");
                    ui.add(egui::DragValue::new(&mut self.targets.d1_pct).range(0.0..=100.0).speed(0.5).suffix("%"));
                    ui.end_row();
                    ui.label("% Pass d2 (>=):");
                    ui.add(egui::DragValue::new(&mut self.targets.d2_pct).range(0.0..=100.0).speed(0.5).suffix("%"));
                    ui.end_row();
                    ui.label("% Pass d3 (>=):");
                    ui.add(egui::DragValue::new(&mut self.targets.d3_pct).range(0.0..=100.0).speed(0.5).suffix("%"));
                    ui.end_row();
                    ui.label("7-Days %OOC (<=):");
                    ui.add(egui::DragValue::new(&mut self.targets.ooc_max_pct).range(0.0..=100.0).speed(0.1).suffix("%"));
                    ui.end_row();
                    ui.label("7-Days %Comment (>=):");
                    ui.add(egui::DragValue::new(&mut self.targets.comment_pct).range(0.0..=100.0).speed(0.5).suffix("%"));
                    ui.end_row();
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add_enabled(!self.read_only, egui::Button::new("บันทึกเป้าหมาย")).clicked() {
                        if let Ok(conn) = Connection::open(&self.db_path) {
                            match save_targets(&conn, &self.targets) {
                                Ok(_) => {
                                    self.status_msg = "บันทึกเป้าหมายลงฐานข้อมูลสำเร็จ".to_string();
                                    self.refresh_all();
                                }
                                Err(e) => self.status_msg = format!("บันทึกเป้าหมายไม่สำเร็จ: {}", e),
                            }
                        }
                    }
                    if ui.button("คืนค่าเริ่มต้น").clicked() {
                        self.targets = TargetsConfig::default();
                    }
                });
            });
            self.show_targets_win = open;
        }

        if self.show_howto_win {
            let mut open = self.show_howto_win;
            egui::Window::new("คู่มือเชื่อมต่อข้อมูล (HOWTO)").open(&mut open).default_width(560.0).show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    ui.label(include_str!("../HOWTO_connect.md"));
                });
            });
            self.show_howto_win = open;
        }
        let navy = egui::Color32::from_rgb(15, 32, 67);
        let header_frame = egui::Frame::none().fill(navy).inner_margin(egui::Margin::symmetric(10.0, 6.0));
        egui::TopBottomPanel::top("header").frame(header_frame).show(ctx, |ui| {
            ui.visuals_mut().override_text_color = Some(egui::Color32::WHITE);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("SPC Cpk & DI Summary System").family(egui::FontFamily::Name("noto_bold".into())).size(17.0).color(egui::Color32::WHITE));
                ui.separator();
                ui.label(format!(
                    "Master DB: {} Params | {} Files | {} Records",
                    self.badges.0, self.badges.1, self.badges.2
                ));
                ui.separator();
                if ui.add(egui::Button::new(egui::RichText::new("รีเฟรชข้อมูล").color(egui::Color32::WHITE)).fill(egui::Color32::from_rgb(30, 100, 200))).clicked() {
                    self.refresh_all();
                }
                if !self.read_only && ui.add(egui::Button::new(egui::RichText::new("+ นำเข้า Raw Data").color(egui::Color32::WHITE)).fill(egui::Color32::from_rgb(35, 140, 75))).clicked() {
                    self.active_tab = Tab::IngestData;
                }
                if ui.add(egui::Button::new(egui::RichText::new("เปรียบเทียบโมเดล").color(egui::Color32::WHITE)).fill(egui::Color32::from_rgb(110, 65, 175))).clicked() {
                    self.active_tab = Tab::ComparisonAndFormula;
                }
                if self.read_only {
                    ui.colored_label(egui::Color32::from_rgb(255, 200, 100), "[โหมดอ่านอย่างเดียว]");
                }
            });
            ui.horizontal(|ui| {
                ui.label("ฐานข้อมูล (.db):");
                ui.add(egui::TextEdit::singleline(&mut self.db_input_str).desired_width(300.0));
                if ui.button("เลือกไฟล์ .db").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("SQLite DB", &["db", "sqlite"]).pick_file() {
                        self.db_input_str = p.to_string_lossy().to_string();
                        self.switch_db(p);
                    }
                }
                if ui.button("เชื่อมต่อ").clicked() {
                    let p = PathBuf::from(self.db_input_str.trim());
                    self.switch_db(p);
                }
                if ui.button("ใช้ค่าเริ่มต้น").clicked() {
                    let def = PathBuf::from("data/cpk.db");
                    self.db_input_str = def.to_string_lossy().to_string();
                    self.switch_db(def);
                }
            });
            if let Some(pending) = self.pending_create_db.clone() {
                ui.horizontal(|ui| {
                    ui.colored_label(egui::Color32::RED, format!("ไม่พบไฟล์ {} — ต้องการสร้างฐานใหม่หรือไม่?", pending.display()));
                    if ui.button("สร้างฐานใหม่").clicked() {
                        match crate::open_and_init_db(&pending, &crate::Config::default()) {
                            Ok(_) => {
                                self.pending_create_db = None;
                                self.switch_db(pending);
                            }
                            Err(e) => {
                                self.status_msg = format!("สร้างฐานใหม่ไม่สำเร็จ: {}", e);
                                self.pending_create_db = None;
                            }
                        }
                    }
                    if ui.button("ยกเลิก").clicked() {
                        self.pending_create_db = None;
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label("ปี (Year):");
                let years: Vec<i64> = {
                    let mut ys: Vec<i64> = self.years_weeks.iter().map(|(y, _)| *y).collect();
                    ys.sort_unstable_by(|a, b| b.cmp(a));
                    ys.dedup();
                    ys
                };
                egui::ComboBox::from_id_salt("yr_cb")
                    .selected_text(self.selected_year.to_string())
                    .show_ui(ui, |ui| {
                        for y in years {
                            if ui.selectable_value(&mut self.selected_year, y, y.to_string()).clicked() {
                                self.refresh_all();
                            }
                        }
                    });

                ui.label("สัปดาห์ (LW):");
                let weeks: Vec<String> = self.years_weeks.iter().filter(|(y, _)| *y == self.selected_year).map(|(_, w)| w.clone()).collect();
                egui::ComboBox::from_id_salt("wk_cb")
                    .selected_text(&self.selected_week)
                    .show_ui(ui, |ui| {
                        for w in weeks {
                            if ui.selectable_value(&mut self.selected_week, w.clone(), &w).clicked() {
                                self.refresh_all();
                            }
                        }
                    });

                if ui.checkbox(&mut self.cat_abc_only, "กรองเฉพาะ Category: A, B, C").changed() {
                    self.refresh_all();
                }
                if self.cat_abc_only {
                    ui.colored_label(egui::Color32::from_rgb(0, 100, 180), "กำลังกรอง Category A,B,C");
                }
                if !self.d9b_note.is_empty() {
                    ui.small(&self.d9b_note);
                }
                ui.separator();
                ui.label(format!("ข้อมูลปัจจุบัน: ปี {} สัปดาห์ {}", self.selected_year, self.selected_week));
            });
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.active_tab, Tab::ExecutiveSummary, "1. Executive Summary");
                ui.selectable_value(&mut self.active_tab, Tab::SummaryReport, "2. Summary_Report (69 cols)");
                ui.selectable_value(&mut self.active_tab, Tab::Ooc7Days, "3. OOC_7days");
                ui.selectable_value(&mut self.active_tab, Tab::ComparisonAndFormula, "4. เปรียบเทียบโมเดล & คลังสูตร");
                ui.selectable_value(&mut self.active_tab, Tab::IngestData, "5. นำเข้า Raw Data");
                ui.selectable_value(&mut self.active_tab, Tab::DataEditor, "✎ 6. SPC Data Editor (อ่านอย่างเดียว)");
                ui.selectable_value(&mut self.active_tab, Tab::Trend, "↗ 7. Trend (แนวโน้มรายสัปดาห์)");
            });
            ui.colored_label(
                egui::Color32::DARK_GRAY,
                "หมายเหตุ: LW01 มีแถวซ้ำ 4 คู่โดยเจตนา และตัวหาร % จึงรวมแถวซ้ำ (REQ-X01)",
            );
        });

        egui::TopBottomPanel::bottom("footer").show(ctx, |ui| {
            ui.label(&self.status_msg);
        });

        egui::CentralPanel::default().show(ctx, |ui| match self.active_tab {
            Tab::ExecutiveSummary => self.ui_exec_summary(ui),
            Tab::SummaryReport => self.ui_table_tab(ui, true),
            Tab::Ooc7Days => self.ui_table_tab(ui, false),
            Tab::ComparisonAndFormula => self.ui_comparison_and_formula(ui),
            Tab::IngestData => self.ui_ingest(ui),
            Tab::DataEditor => {
                ui.colored_label(egui::Color32::DARK_RED, "โหมดอ่านอย่างเดียวในรอบนี้ (REQ-G07)");
                self.ui_table_tab(ui, true);
            }
            Tab::Trend => self.ui_trend(ui),
        });
    }
}

impl CpkApp {
    fn ui_exec_summary(&mut self, ui: &mut egui::Ui) {
        let bold_fam = egui::FontFamily::Name("noto_bold".into());
        let pass_col = egui::Color32::from_rgb(0x0B, 0x6B, 0x2F);
        let fail_col = egui::Color32::from_rgb(0xB0, 0x00, 0x20);
        let border = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0xC9, 0xD3, 0xE0));

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("OK = ผ่านเป้า").color(pass_col).family(bold_fam.clone()));
            ui.label(" · ");
            ui.label(egui::RichText::new("NG = ไม่ผ่าน").color(fail_col).family(bold_fam.clone()));
            ui.label(" · ");
            ui.colored_label(egui::Color32::GRAY, "— = ไม่มีข้อมูล");
            ui.separator();
            ui.label("หมายเหตุ: d2 นับตาม Control Limits Condition");
            ui.separator();
            ui.label("ไปที่ตาราง:");
            for i in 1..=7 {
                if ui.small_button(format!("{}", i)).clicked() {
                    self.jump_to_pivot = Some(i - 1);
                }
            }
        });
        ui.separator();

        // C.5: read width BEFORE outer ScrollArea
        let w = ui.available_width();
        let two_col = w >= 1200.0;

        ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
        let mut scroll_area = egui::ScrollArea::both()
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
        if let Some(target_idx) = self.jump_to_pivot.take() {
            if target_idx < 7 {
                scroll_area = scroll_area.vertical_scroll_offset(self.pivot_y_offsets[target_idx]);
            }
        }
        scroll_area.show(ui, |ui| {
                let content_top = ui.min_rect().top();
                if let Some(err) = &self.kpi_error {
                    ui.colored_label(fail_col, format!("— {}", err));
                } else {
                    // C.4: 5 KPI cards, 5px coloured left bar, fixed width & height
                    let gap = 12.0_f32;
                    let card_w = ((w - 16.0 - 4.0 * gap) / 5.0).max(165.0);
                    let card_h = 76.0_f32;
                    let navy = egui::Color32::from_rgb(0x1E, 0x29, 0x3B);
                    let grey_lbl = egui::Color32::from_rgb(0x64, 0x74, 0x8B);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        let cards: Vec<(&str, String, Option<bool>)> = vec![
                            ("Active Channels (Total)", format!("{}", self.kpi.active_channels), None),
                            (
                                "Overall % Cpk(JEDEC) > 1.5",
                                format!("{:.2}% (>2.0: {:.1}%)", self.kpi.cpk_jedec_pass_pct, self.kpi.cpk_jedec_gt2_pct),
                                Some(self.kpi.cpk_jedec_pass_pct >= self.targets.jedec_pct),
                            ),
                            (
                                "Overall % Cpk(AIAG) > 1.67",
                                format!("{:.2}% (>2.0: {:.1}%)", self.kpi.cpk_aiag_pass_pct, self.kpi.cpk_aiag_gt2_pct),
                                Some(self.kpi.cpk_aiag_pass_pct >= self.targets.aiag_pct),
                            ),
                            (
                                "Overall % Pass DI >= 0.7",
                                format!("{:.2}% ({}/{})", self.kpi.di_pass_pct, self.kpi.di_pass_cnt, self.kpi.active_channels),
                                Some(self.kpi.di_pass_pct >= self.targets.di_pct),
                            ),
                        ];

                        for (title, val, ok_opt) in cards {
                            let bar_col = match ok_opt {
                                Some(true) => pass_col,
                                Some(false) => fail_col,
                                None => navy,
                            };
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::hover());
                            let p = ui.painter();
                            p.rect_filled(rect, 4.0, egui::Color32::WHITE);
                            p.rect_stroke(rect, 4.0, border);
                            let bar_rect = egui::Rect::from_min_size(rect.min, egui::vec2(5.0, card_h));
                            p.rect_filled(bar_rect, 2.0, bar_col);

                            let inner = rect.shrink2(egui::vec2(10.0, 8.0)).translate(egui::vec2(3.0, 0.0));
                            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new(title).size(11.5).color(grey_lbl));
                                    ui.add_space(4.0);
                                    let val_txt = match ok_opt {
                                        Some(true) => format!("OK  {}", val),
                                        Some(false) => format!("NG  {}", val),
                                        None => val,
                                    };
                                    ui.label(egui::RichText::new(val_txt).family(bold_fam.clone()).size(17.0).color(bar_col));
                                });
                            });
                        }

                        // Card 5: combined 7-Days %OOC & %Comment
                        let ooc_ok = self.kpi.ooc_7d_pct <= self.targets.ooc_max_pct;
                        let com_ok = self.kpi.comment_pct >= self.targets.comment_pct;
                        let bar_col5 = if ooc_ok && com_ok { pass_col } else { fail_col };
                        let (rect5, _) = ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::hover());
                        let p5 = ui.painter();
                        p5.rect_filled(rect5, 4.0, egui::Color32::WHITE);
                        p5.rect_stroke(rect5, 4.0, border);
                        p5.rect_filled(egui::Rect::from_min_size(rect5.min, egui::vec2(5.0, card_h)), 2.0, bar_col5);

                        let inner5 = rect5.shrink2(egui::vec2(10.0, 8.0)).translate(egui::vec2(3.0, 0.0));
                        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner5), |ui| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new("7-Days %OOC / %Comment").size(11.5).color(grey_lbl));
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    let c_ooc = if ooc_ok { pass_col } else { fail_col };
                                    let c_com = if com_ok { pass_col } else { fail_col };
                                    ui.label(egui::RichText::new(format!("{:.2}%", self.kpi.ooc_7d_pct)).family(bold_fam.clone()).size(16.0).color(c_ooc));
                                    ui.label(egui::RichText::new("/").size(15.0).color(grey_lbl));
                                    ui.label(egui::RichText::new(format!("{:.2}%", self.kpi.comment_pct)).family(bold_fam.clone()).size(16.0).color(c_com));
                                });
                            });
                        });
                    });
                }
                ui.add_space(12.0);

                let targets = self.targets.clone();
                let pivots = &self.pivots;
                let mut offsets = self.pivot_y_offsets;

                if two_col {
                    let col_w = ((w - 20.0 - 12.0) / 2.0).max(400.0);
                    for pair in [(0usize, 1usize), (2, 3), (4, 5)] {
                        ui.columns(2, |cols| {
                            cols[0].spacing_mut().item_spacing.x = 12.0;
                            if let Some(res) = pivots.get(pair.0) {
                                let y = Self::render_pivot_box(&mut cols[0], pair.0, res, col_w, &targets);
                                offsets[pair.0] = (y - content_top).max(0.0);
                            }
                            if let Some(res) = pivots.get(pair.1) {
                                let y = Self::render_pivot_box(&mut cols[1], pair.1, res, col_w, &targets);
                                offsets[pair.1] = (y - content_top).max(0.0);
                            }
                        });
                        ui.add_space(12.0);
                    }
                } else {
                    let full_w = (w - 20.0).max(400.0);
                    for idx in 0..6 {
                        if let Some(res) = pivots.get(idx) {
                            let y = Self::render_pivot_box(ui, idx, res, full_w, &targets);
                            offsets[idx] = (y - content_top).max(0.0);
                            ui.add_space(12.0);
                        }
                    }
                }

                // Table 7 full width below
                if let Some(res7) = pivots.get(6) {
                    let full_w = (w - 20.0).max(400.0);
                    let y = Self::render_pivot_box(ui, 6, res7, full_w, &targets);
                    offsets[6] = (y - content_top).max(0.0);
                    ui.add_space(12.0);
                }

                self.pivot_y_offsets = offsets;
            });
    }

    fn render_pivot_box(
        ui: &mut egui::Ui,
        idx: usize,
        res: &Result<PivotTable, String>,
        box_w: f32,
        targets: &TargetsConfig,
    ) -> f32 {
        let bold_fam = egui::FontFamily::Name("noto_bold".into());
        let pass_col = egui::Color32::from_rgb(0x0B, 0x6B, 0x2F);
        let fail_col = egui::Color32::from_rgb(0xB0, 0x00, 0x20);
        let border = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0xC9, 0xD3, 0xE0));
        let title_bg = egui::Color32::from_rgb(0x1E, 0x29, 0x3B);
        let hdr_bg = egui::Color32::from_rgb(0xF1, 0xF5, 0xF9);

        let title_text = match idx {
            0 => format!("1. Cpk(JEDEC) Status | Target (SPACE): Over all (Cpk > 1.5) >= {:.1}%", targets.jedec_pct),
            1 => format!("2. Cpk(AIAG) Status | Target (SPACE): Over all (Cpk > 1.67) >= {:.1}%", targets.aiag_pct),
            2 => format!("3. DI Status | Target (SPACE): Over all (DI >= 0.7) >= {:.1}%", targets.di_pct),
            3 => format!("4. d1 Status | Target (SPACE): Over all (d1 >= 0.7) >= {:.1}%", targets.d1_pct),
            4 => format!("5. d2 Status | Target (SPACE): Over all (d2 >= 0.7) >= {:.1}%", targets.d2_pct),
            5 => format!("6. d3 Status | Target (SPACE): Over all (d3 >= 0.7) >= {:.1}%", targets.d3_pct),
            _ => format!("7. OOC & Comment Summary | Target: %OOC <= {:.1}% | %Comment >= {:.1}%", targets.ooc_max_pct, targets.comment_pct),
        };

        let box_resp = egui::Frame::none()
            .fill(egui::Color32::WHITE)
            .stroke(border)
            .rounding(4.0)
            .show(ui, |ui| {
                ui.set_width(box_w);
                egui::Frame::none()
                    .fill(title_bg)
                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                    .show(ui, |ui| {
                        ui.set_width(box_w - 16.0);
                        ui.label(egui::RichText::new(title_text).family(bold_fam.clone()).size(12.5).color(egui::Color32::WHITE));
                    });

                let tbl = match res {
                    Ok(t) => t,
                    Err(e) => {
                        ui.colored_label(fail_col, format!("— {}", e));
                        return;
                    }
                };

                let ncols = tbl.headers.len().max(1);
                let inner_w = ui.available_width().min(box_w - 4.0).max(300.0);
                let area_w = 108.0_f32;
                let num_cols = ncols.saturating_sub(2).max(1);
                let min_num_w = if ncols >= 8 { 46.0 } else { 54.0 };
                let proc_w = (inner_w - area_w - num_cols as f32 * min_num_w).clamp(68.0, 130.0);
                let rem_w = (inner_w - area_w - proc_w).max(num_cols as f32 * 40.0);
                let each_num_w = (rem_w / num_cols as f32).floor();

                ui.push_id(format!("pivot_tbl_{}", idx), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let mut tb = egui_extras::TableBuilder::new(ui)
                        .vscroll(false)
                        .striped(false)
                        .cell_layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight));
                    tb = tb.column(egui_extras::Column::exact(area_w));
                    tb = tb.column(egui_extras::Column::exact(proc_w));
                    for _ in 2..ncols {
                        tb = tb.column(egui_extras::Column::exact(each_num_w));
                    }

                    let hdr_h = if idx == 4 || idx == 5 { 48.0 } else { 42.0 };
                    tb.header(hdr_h, |mut header| {
                        for h in &tbl.headers {
                            let disp_h = match (idx, h.as_str()) {
                                (2, "% Pass") => "% Pass\nDI",
                                (3, "% Pass") => "% Pass\nd1",
                                (4, "% Pass") => "% Pass\nd2",
                                (5, "% Pass") => "% Pass\nd3",
                                (_, "1.5 < Cpk < 2") => "1.5 <\nCpk < 2",
                                (_, "1.67 < Cpk <2.0") => "1.67 <\nCpk <2.0",
                                (_, "% Cpk > 1.5") => "% Cpk\n> 1.5",
                                (_, "% Cpk > 1.67") => "% Cpk\n> 1.67",
                                (_, "% Cpk > 2.0") => "% Cpk\n> 2.0",
                                (_, "Grand Total") => "Grand\nTotal",
                                (_, "Control Limis too wide") => "Control\nLimits\ntoo wide",
                                (_, "Control limits too tight") => "Control\nlimits\ntoo tight",
                                (_, "Control Limits OK") => "Control\nLimits\nOK",
                                (_, "Process average Shift Down") => "Process\naverage\nShift Down",
                                (_, "Process average Shift up") => "Process\naverage\nShift up",
                                (_, "Process Average Center") => "Process\nAverage\nCenter",
                                _ => h.as_str(),
                            };
                            let hdr_size = if idx == 4 || idx == 5 { 10.0 } else { 10.5 };
                            header.col(|ui| {
                                ui.painter().rect_filled(ui.max_rect(), 0.0, hdr_bg);
                                ui.add(egui::Label::new(egui::RichText::new(disp_h).family(bold_fam.clone()).size(hdr_size).color(title_bg)).wrap());
                            });
                        }
                    })
                    .body(|mut body| {
                        let mut prev_area = String::new();
                        for r in &tbl.rows {
                            let area_val = r.first().map(|s| s.as_str()).unwrap_or("");
                            let is_grand = area_val == "Grand Total";
                            let is_area_tot = !is_grand && area_val.ends_with(" Total");
                            let is_tot = is_grand || is_area_tot;
                            let show_area = is_tot || area_val != prev_area;
                            let group_start = !is_tot && !prev_area.is_empty() && area_val != prev_area;
                            if !is_tot {
                                prev_area = area_val.to_string();
                            }

                            let row_bg = if is_grand {
                                egui::Color32::from_rgb(0xE2, 0xE8, 0xF0)
                            } else if is_area_tot {
                                egui::Color32::from_rgb(0xEA, 0xF1, 0xFB)
                            } else {
                                egui::Color32::WHITE
                            };

                            body.row(22.0, |mut row| {
                                for (c_idx, cell) in r.iter().enumerate() {
                                    let hdr = tbl.headers.get(c_idx).map(|s| s.as_str()).unwrap_or("");
                                    let mut text = if c_idx == 0 && !show_area {
                                        String::new()
                                    } else {
                                        cell.clone()
                                    };
                                    let mut col_override = None;
                                    if hdr.starts_with('%') && hdr != "% Cpk > 2.0" && hdr != "% OOS" {
                                        if let Ok(v) = cell.trim_end_matches('%').parse::<f64>() {
                                            let ok = match (idx, hdr) {
                                                (0, _) => v >= targets.jedec_pct,
                                                (1, _) => v >= targets.aiag_pct,
                                                (2, _) => v >= targets.di_pct,
                                                (3, _) => v >= targets.d1_pct,
                                                (4, _) => v >= targets.d2_pct,
                                                (5, _) => v >= targets.d3_pct,
                                                (6, "% OOC") => v <= targets.ooc_max_pct,
                                                (6, "% Comment") => v >= targets.comment_pct,
                                                _ => true,
                                            };
                                            col_override = Some(if ok { pass_col } else { fail_col });
                                        }
                                    }
                                    if c_idx == 0 && text == "Grand Total" {
                                        text = "Grand Total".to_string();
                                    }
                                    row.col(|ui| {
                                        let rect = ui.max_rect();
                                        ui.painter().rect_filled(rect, 0.0, row_bg);
                                        if is_grand {
                                            ui.painter().line_segment(
                                                [rect.left_top(), rect.right_top()],
                                                egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(0x94, 0xA3, 0xB8)),
                                            );
                                        } else if group_start {
                                            ui.painter().line_segment(
                                                [rect.left_top(), rect.right_top()],
                                                egui::Stroke::new(0.8_f32, egui::Color32::from_rgb(0xCB, 0xD5, 0xE1)),
                                            );
                                        }
                                        let mut rt = egui::RichText::new(text).size(11.5);
                                        if is_tot {
                                            rt = rt.family(bold_fam.clone());
                                        }
                                        if let Some(c) = col_override {
                                            rt = rt.color(c);
                                        }
                                        ui.label(rt);
                                    });
                                }
                            });
                        }
                    });
                });
            });

        box_resp.response.rect.top()
    }

    fn ui_trend(&mut self, ui: &mut egui::Ui) {
        let bold_fam = egui::FontFamily::Name("noto_bold".into());
        let pass_col = egui::Color32::from_rgb(0x0B, 0x6B, 0x2F);
        let fail_col = egui::Color32::from_rgb(0xB0, 0x00, 0x20);
        let weeks: Vec<String> = self
            .years_weeks
            .iter()
            .filter(|(y, _)| *y == self.selected_year)
            .map(|(_, w)| w.clone())
            .collect();

        ui.horizontal(|ui| {
            ui.label("จากสัปดาห์:");
            egui::ComboBox::from_id_salt("tr_from")
                .selected_text(&self.trend_from)
                .show_ui(ui, |ui| {
                    for w in &weeks {
                        if ui.selectable_value(&mut self.trend_from, w.clone(), w).clicked() {
                            self.refresh_all();
                        }
                    }
                });
            ui.label("ถึงสัปดาห์:");
            egui::ComboBox::from_id_salt("tr_to")
                .selected_text(&self.trend_to)
                .show_ui(ui, |ui| {
                    for w in &weeks {
                        if ui.selectable_value(&mut self.trend_to, w.clone(), w).clicked() {
                            self.refresh_all();
                        }
                    }
                });
            if ui.button("Export CSV").clicked() {
                if let Some(p) = rfd::FileDialog::new().set_file_name("trend.csv").save_file() {
                    let tbl = self.trend_table_data();
                    self.status_msg = match export_csv_bom(&p, &tbl) {
                        Ok(_) => format!("ส่งออก Trend CSV สำเร็จ: {}", p.display()),
                        Err(e) => format!("ส่งออกไม่สำเร็จ: {}", e),
                    };
                }
            }
            if ui.button("Export Excel (.xlsx)").clicked() {
                if let Some(p) = rfd::FileDialog::new().set_file_name("trend.xlsx").save_file() {
                    let tbl = self.trend_table_data();
                    self.status_msg = match export_xlsx_table(&p, &tbl) {
                        Ok(_) => format!("ส่งออก Trend Excel สำเร็จ: {}", p.display()),
                        Err(e) => format!("ส่งออกไม่สำเร็จ: {}", e),
                    };
                }
            }
        });
        ui.separator();

        let wk_num = |w: &str| -> f64 {
            w.trim_start_matches(|c: char| !c.is_ascii_digit()).parse::<f64>().unwrap_or(0.0)
        };
        let pts = |f: fn(&TrendRow) -> f64| -> egui_plot::PlotPoints {
            self.trend_rows.iter().map(|r| [wk_num(&r.week), f(r)]).collect()
        };

        ui.columns(2, |cols| {
            cols[0].label(egui::RichText::new("แนวโน้ม % ผ่าน (JEDEC / AIAG / DI / d1 / d2 / d3)").family(bold_fam.clone()));
            egui_plot::Plot::new("trend_pass_plot")
                .height(220.0)
                .legend(egui_plot::Legend::default())
                .show(&mut cols[0], |plot_ui| {
                    plot_ui.line(egui_plot::Line::new(pts(|r| r.jedec_pct)).name("JEDEC%"));
                    plot_ui.line(egui_plot::Line::new(pts(|r| r.aiag_pct)).name("AIAG%"));
                    plot_ui.line(egui_plot::Line::new(pts(|r| r.di_pct)).name("DI%"));
                    plot_ui.line(egui_plot::Line::new(pts(|r| r.d2_pct)).name("d2%"));
                    plot_ui.line(egui_plot::Line::new(pts(|r| r.d3_pct)).name("d3%"));
                    plot_ui.hline(egui_plot::HLine::new(self.targets.jedec_pct).name("Target").style(egui_plot::LineStyle::Dashed { length: 6.0 }));
                });

            cols[1].label(egui::RichText::new("แนวโน้ม 7-Days %OOC (เป้า <= 1%)").family(bold_fam.clone()));
            egui_plot::Plot::new("trend_ooc_plot")
                .height(220.0)
                .legend(egui_plot::Legend::default())
                .show(&mut cols[1], |plot_ui| {
                    let ooc_pts: egui_plot::PlotPoints = self
                        .trend_rows
                        .iter()
                        .filter_map(|r| r.ooc_pct.map(|v| [wk_num(&r.week), v]))
                        .collect();
                    plot_ui.line(egui_plot::Line::new(ooc_pts).name("%OOC"));
                    plot_ui.hline(egui_plot::HLine::new(self.targets.ooc_max_pct).name("Target %OOC").style(egui_plot::LineStyle::Dashed { length: 6.0 }));
                });
        });

        ui.separator();
        egui::ScrollArea::both().show(ui, |ui| {
            egui::Grid::new("trend_table_grid").striped(true).show(ui, |ui| {
                for h in ["LW", "Ch", "JEDEC%", "AIAG%", "DI%", "d1%", "d2%", "d3%", "%OOC", "%Comment"] {
                    ui.label(egui::RichText::new(h).family(bold_fam.clone()));
                }
                ui.end_row();
                for r in &self.trend_rows {
                    ui.label(&r.week);
                    ui.label(r.channels.to_string());
                    for (v, ok) in [
                        (Some(r.jedec_pct), Some(r.ok_jedec)),
                        (Some(r.aiag_pct), Some(r.ok_aiag)),
                        (Some(r.di_pct), Some(r.ok_di)),
                        (Some(r.d1_pct), Some(r.ok_d1)),
                        (Some(r.d2_pct), Some(r.ok_d2)),
                        (Some(r.d3_pct), Some(r.ok_d3)),
                        (r.ooc_pct, r.ok_ooc),
                        (r.comment_pct, r.ok_comment),
                    ] {
                        match (v, ok) {
                            (Some(val), Some(true)) => ui.colored_label(pass_col, format!("✔ {:.2}", val)),
                            (Some(val), Some(false)) => ui.colored_label(fail_col, format!("✖ ไม่ผ่าน {:.2}", val)),
                            _ => ui.colored_label(egui::Color32::GRAY, "—"),
                        };
                    }
                    ui.end_row();
                }
            });
        });
    }

    fn trend_table_data(&self) -> TableData {
        let headers = vec!["LW", "Ch", "JEDEC%", "AIAG%", "DI%", "d1%", "d2%", "d3%", "%OOC", "%Comment"]
            .into_iter()
            .map(String::from)
            .collect();
        let rows = self
            .trend_rows
            .iter()
            .map(|r| {
                vec![
                    r.week.clone(),
                    r.channels.to_string(),
                    format!("{:.2}", r.jedec_pct),
                    format!("{:.2}", r.aiag_pct),
                    format!("{:.2}", r.di_pct),
                    format!("{:.2}", r.d1_pct),
                    format!("{:.2}", r.d2_pct),
                    format!("{:.2}", r.d3_pct),
                    r.ooc_pct.map(|v| format!("{:.3}", v)).unwrap_or_default(),
                    r.comment_pct.map(|v| format!("{:.3}", v)).unwrap_or_default(),
                ]
            })
            .collect();
        TableData { headers, rows }
    }

    fn ui_table_tab(&mut self, ui: &mut egui::Ui, is_summary: bool) {
        let table = if is_summary { &self.summary_table } else { &self.ooc_table };
        ui.horizontal(|ui| {
            ui.label("ค้นหา:");
            ui.text_edit_singleline(&mut self.search_text);
            ui.label("Area:");
            ui.text_edit_singleline(&mut self.area_filter);
            if ui.button("Export CSV (UTF-8 BOM)").clicked() {
                let fname = if is_summary { "Summary_Report.csv" } else { "OOC_7days.csv" };
                let p = self.db_path.with_file_name(fname);
                self.status_msg = match export_csv_bom(&p, table) {
                    Ok(_) => format!("ส่งออก CSV สำเร็จ: {}", p.display()),
                    Err(e) => format!("ส่งออก CSV ผิดพลาด: {}", e),
                };
            }
            if is_summary && ui.button("Export Excel (.xlsx)").clicked() {
                let p = self.db_path.with_file_name("Summary_Report.xlsx");
                self.status_msg = match export_xlsx_table(&p, table) {
                    Ok(_) => format!("ส่งออก Excel สำเร็จ: {}", p.display()),
                    Err(e) => format!("ส่งออก Excel ผิดพลาด: {}", e),
                };
            }
            ui.label(format!("จำนวนแถว: {}", table.rows.len()));
        });
        render_virtual_table(ui, table, &self.search_text);
    }

    fn ui_comparison_and_formula(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("คลังสูตร (Formula Registry)", |ui| {
            ui.horizontal(|ui| {
                ui.label("ชื่อสูตร:");
                ui.text_edit_singleline(&mut self.new_f_name);
                ui.label("Model:");
                ui.text_edit_singleline(&mut self.new_f_model);
            });
            ui.horizontal(|ui| {
                ui.label("นิพจน์:");
                ui.add(egui::TextEdit::singleline(&mut self.new_f_expr).desired_width(450.0));
                if ui.button("ทดสอบ (Preview 10 แถว)").clicked() {
                    self.preview_formula();
                }
                if ui.button("เพิ่มสูตรใหม่").clicked() {
                    if let Ok(conn) = self.open_conn() {
                        match add_formula(&conn, self.new_f_name.trim(), self.new_f_expr.trim(), Some(&self.new_f_model), None) {
                            Ok(_) => {
                                self.formula_msg = format!("เพิ่มสูตร '{}' สำเร็จ", self.new_f_name);
                                self.load_formulas(&conn);
                            }
                            Err(e) => self.formula_msg = format!("ผิดพลาด: {}", e),
                        }
                    }
                }
                if ui.button("บันทึกทับสูตรเดิม (v+1)").clicked() {
                    if let Ok(mut conn) = self.open_conn() {
                        match set_formula(&mut conn, self.new_f_name.trim(), self.new_f_expr.trim()) {
                            Ok(_) => {
                                self.formula_msg = format!("อัปเดตสูตร '{}' สำเร็จ (version+1)", self.new_f_name);
                                self.load_formulas(&conn);
                            }
                            Err(e) => self.formula_msg = format!("ผิดพลาด: {}", e),
                        }
                    }
                }
            });
            if !self.formula_msg.is_empty() {
                ui.label(&self.formula_msg);
            }
            for (k, v) in &self.formula_preview {
                ui.label(format!("{} -> {}", k, v));
            }
            egui::Grid::new("formula_grid").striped(true).show(ui, |ui| {
                ui.strong("Name");
                ui.strong("Model");
                ui.strong("Ver");
                ui.strong("Active");
                ui.strong("Expression");
                ui.strong("Action");
                ui.end_row();
                for (_, name, model, expr, active, ver, _) in self.formulas.clone() {
                    ui.label(&name);
                    ui.label(&model);
                    ui.label(ver.to_string());
                    ui.label(if active == 1 { "ON" } else { "OFF" });
                    ui.label(&expr);
                    if ui.button(if active == 1 { "Disable" } else { "Enable" }).clicked() {
                        if let Ok(conn) = self.open_conn() {
                            let _ = set_formula_active(&conn, &name, active == 0);
                            self.load_formulas(&conn);
                        }
                    }
                    ui.end_row();
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(format!("ตารางเปรียบเทียบ (ปี {} สัปดาห์ {}): {} แถว", self.selected_year, self.selected_week, self.comp_table.rows.len()));
            if ui.button("ส่งออกทั้งฐานเป็น CSV (Power BI)").clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    let db_p = self.db_path.clone();
                    let log = self.bg_log.clone();
                    std::thread::spawn(move || {
                        let res = (|| -> Result<String> {
                            let conn = crate::open_ro_db(&db_p)?;
                            for (view_name, file_name) in [
                                ("v_export_summary", "v_export_summary.csv"),
                                ("v_export_kpi_weekly", "v_export_kpi_weekly.csv"),
                                ("v_export_comparison", "v_export_comparison.csv"),
                            ] {
                                let mut stmt = conn.prepare(&format!("SELECT * FROM {}", view_name))?;
                                let cols: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
                                let n = cols.len();
                                let mut rows_out = Vec::new();
                                let mut qrows = stmt.query([])?;
                                while let Some(r) = qrows.next()? {
                                    let mut row = Vec::with_capacity(n);
                                    for i in 0..n {
                                        let v = match r.get_ref(i)? {
                                            rusqlite::types::ValueRef::Null => String::new(),
                                            rusqlite::types::ValueRef::Integer(x) => x.to_string(),
                                            rusqlite::types::ValueRef::Real(x) => format!("{}", x),
                                            rusqlite::types::ValueRef::Text(x) => String::from_utf8_lossy(x).into_owned(),
                                            rusqlite::types::ValueRef::Blob(_) => "[blob]".to_string(),
                                        };
                                        row.push(v);
                                    }
                                    rows_out.push(row);
                                }
                                let tbl = TableData { headers: cols, rows: rows_out };
                                let out_p = dir.join(file_name);
                                export_csv_bom(&out_p, &tbl)?;
                            }
                            Ok(format!("ส่งออก CSV ทั้ง 3 view สำเร็จที่ {}", dir.display()))
                        })();
                        *log.lock().unwrap() = match res {
                            Ok(m) => m,
                            Err(e) => format!("ส่งออก CSV ผิดพลาด: {}", e),
                        };
                    });
                }
            }
        });
        render_virtual_table(ui, &self.comp_table, &self.search_text);
    }

    fn preview_formula(&mut self) {
        self.formula_preview.clear();
        let expr = match parse_expr(self.new_f_expr.trim()) {
            Ok(e) => e,
            Err(e) => {
                self.formula_msg = format!("สูตรไม่ถูกต้อง: {}", e);
                return;
            }
        };
        let Ok(conn) = self.open_conn() else { return };
        let Ok(mut stmt) = conn.prepare(
            "SELECT spc_channel, COALESCE(wol,0), COALESCE(col,0), COALESCE(cypress_ilimit,0), COALESCE(cypress_itarget,0) FROM model_comparison LIMIT 10",
        ) else { return };
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?, r.get::<_, f64>(2)?, r.get::<_, f64>(3)?, r.get::<_, f64>(4)?))
        }) {
            for r in rows.flatten() {
                let mut vars = HashMap::new();
                vars.insert("wol", r.1);
                vars.insert("col", r.2);
                vars.insert("ilimit", r.3);
                vars.insert("itarget", r.4);
                let res = match eval_expr(&expr, &vars) {
                    Ok(v) => format!("{:.6}", v),
                    Err(e) => format!("Error: {}", e),
                };
                self.formula_preview.push((format!("ch={} wol={:.3} col={:.3}", r.0, r.1, r.2), res));
            }
        };
    }

    fn ui_ingest(&mut self, ui: &mut egui::Ui) {
        let busy = *self.bg_busy.lock().unwrap();
        if self.read_only {
            ui.colored_label(egui::Color32::RED, "โหมดอ่านอย่างเดียว: ไม่สามารถนำเข้าข้อมูลได้");
            return;
        }
        ui.horizontal(|ui| {
            if ui.button("ตรวจเลข (Verify)").clicked() {
                if let Ok(conn) = self.open_conn() {
                    match verify_summary_text(&conn) {
                        Ok((_, txt)) => self.verify_result_text = txt,
                        Err(e) => self.verify_result_text = format!("Verify Error: {}", e),
                    }
                }
            }
        });
        if !self.verify_result_text.is_empty() {
            ui.group(|ui| {
                ui.label(&self.verify_result_text);
            });
        }
        ui.separator();
        ui.collapsing("นำเข้าไฟล์ภายนอกครั้งเดียว (Excel / CSV / TXT)", |ui| {
            ui.horizontal(|ui| {
                if ui.button("เลือกไฟล์ (.xlsx/.csv/.txt)").clicked() {
                    if let Some(files) = rfd::FileDialog::new()
                        .add_filter("Data", &["xlsx", "xlsm", "xls", "csv", "txt"])
                        .pick_files()
                    {
                        self.oneoff_files = files;
                        self.oneoff_parsed = None;
                        self.oneoff_bad_rows.clear();
                    }
                }
                ui.label(format!("เลือกแล้ว {} ไฟล์", self.oneoff_files.len()));
            });
            ui.horizontal(|ui| {
                ui.label("Delimiter:");
                egui::ComboBox::from_id_salt("delim_cb")
                    .selected_text(["Comma (,)", "Semicolon (;)", "Tab (\\t)", "Pipe (|)"][self.oneoff_delim])
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.oneoff_delim, 0, "Comma (,)");
                        ui.selectable_value(&mut self.oneoff_delim, 1, "Semicolon (;)");
                        ui.selectable_value(&mut self.oneoff_delim, 2, "Tab (\\t)");
                        ui.selectable_value(&mut self.oneoff_delim, 3, "Pipe (|)");
                    });
                ui.label("Encoding:");
                egui::ComboBox::from_id_salt("enc_cb")
                    .selected_text(match self.oneoff_enc {
                        FileEncoding::Auto => "Auto",
                        FileEncoding::Utf8 => "UTF-8",
                        FileEncoding::Utf16 => "UTF-16",
                        FileEncoding::Tis620 => "TIS-620 / Windows-874",
                        FileEncoding::Ansi1252 => "ANSI (Windows-1252)",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.oneoff_enc, FileEncoding::Utf8, "UTF-8");
                        ui.selectable_value(&mut self.oneoff_enc, FileEncoding::Tis620, "TIS-620 / Windows-874");
                        ui.selectable_value(&mut self.oneoff_enc, FileEncoding::Ansi1252, "ANSI (Windows-1252)");
                    });
                ui.checkbox(&mut self.oneoff_has_header, "แถวแรกเป็นหัวตาราง");
                if ui.button("อ่านตัวอย่าง (Preview)").clicked() {
                    if let Some(first) = self.oneoff_files.first() {
                        let delim = [b',', b';', b'\t', b'|'][self.oneoff_delim];
                        match parse_tabular_file(first, delim, self.oneoff_enc, self.oneoff_has_header) {
                            Ok(p) => {
                                self.oneoff_mapping = auto_guess_mapping(&p.headers);
                                self.oneoff_parsed = Some(p);
                            }
                            Err(e) => {
                                *self.bg_log.lock().unwrap() = format!("อ่านไฟล์ไม่สำเร็จ: {}", e);
                            }
                        }
                    }
                }
            });
            if let Some(parsed) = &self.oneoff_parsed {
                ui.label(format!("พบทั้งหมด {} แถว (แสดงตัวอย่าง 10 แถวแรก)", parsed.rows.len()));
                ui.horizontal(|ui| {
                    ui.label("ปีเริ่มต้น:");
                    ui.add(egui::TextEdit::singleline(&mut self.oneoff_year).desired_width(60.0));
                    ui.label("สัปดาห์เริ่มต้น:");
                    ui.add(egui::TextEdit::singleline(&mut self.oneoff_week).desired_width(60.0));
                    ui.label("หากปี+สัปดาห์+Area+Period ซ้ำ:");
                    egui::ComboBox::from_id_salt("dup_cb")
                        .selected_text(match self.oneoff_dup_policy {
                            DuplicatePolicy::Replace => "แทนที่",
                            DuplicatePolicy::Skip => "ข้าม",
                            DuplicatePolicy::Cancel => "ยกเลิก",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.oneoff_dup_policy, DuplicatePolicy::Replace, "แทนที่");
                            ui.selectable_value(&mut self.oneoff_dup_policy, DuplicatePolicy::Skip, "ข้าม");
                            ui.selectable_value(&mut self.oneoff_dup_policy, DuplicatePolicy::Cancel, "ยกเลิก");
                        });
                });
                egui::ScrollArea::horizontal().id_salt("map_scroll").show(ui, |ui| {
                    egui::Grid::new("map_grid").striped(true).show(ui, |ui| {
                        for (i, h) in parsed.headers.iter().enumerate() {
                            ui.vertical(|ui| {
                                ui.strong(h);
                                if let Some(sel) = self.oneoff_mapping.get_mut(i) {
                                    egui::ComboBox::from_id_salt(format!("map_{}", i))
                                        .selected_text(sel.as_str())
                                        .show_ui(ui, |ui| {
                                            for &tf in TARGET_FIELDS {
                                                ui.selectable_value(sel, tf.to_string(), tf);
                                            }
                                        });
                                }
                            });
                        }
                        ui.end_row();
                        for row in parsed.rows.iter().take(10) {
                            for i in 0..parsed.headers.len() {
                                ui.label(row.get(i).map(|s| s.as_str()).unwrap_or(""));
                            }
                            ui.end_row();
                        }
                    });
                });
                if ui.add_enabled(!busy, egui::Button::new("ยืนยันนำเข้าไฟล์ที่เลือก")).clicked() {
                    let db_p = self.db_path.clone();
                    let files = self.oneoff_files.clone();
                    let delim = [b',', b';', b'\t', b'|'][self.oneoff_delim];
                    let enc = self.oneoff_enc;
                    let has_h = self.oneoff_has_header;
                    let mapping = self.oneoff_mapping.clone();
                    let yr: i64 = self.oneoff_year.trim().parse().unwrap_or(2026);
                    let wk = self.oneoff_week.trim().to_string();
                    let pol = self.oneoff_dup_policy;
                    let mut total_ins = 0usize;
                    let mut total_skip = 0usize;
                    let mut all_bad = Vec::new();
                    let mut err_msg = None;
                    for f in files {
                        match parse_tabular_file(&f, delim, enc, has_h)
                            .and_then(|p| import_one_off_file(&db_p, &f, &p, &mapping, yr, &wk, pol, "GUI"))
                        {
                            Ok(sum) => {
                                total_ins += sum.inserted;
                                total_skip += sum.skipped;
                                all_bad.extend(sum.bad_rows);
                            }
                            Err(e) => {
                                err_msg = Some(format!("{}: {}", f.display(), e));
                                break;
                            }
                        }
                    }
                    self.oneoff_bad_rows = all_bad;
                    *self.bg_log.lock().unwrap() = if let Some(e) = err_msg {
                        format!("นำเข้าไม่สำเร็จ: {}", e)
                    } else {
                        format!("นำเข้าสำเร็จ: บันทึก {} แถว (ข้าม {} แถว, แถวเสีย {} แถว) — หมายเหตุ: เฉพาะแถวที่เข้าเกณฑ์ H>25 จึงจะปรากฏใน Summary", total_ins, total_skip, self.oneoff_bad_rows.len())
                    };
                    self.refresh_all();
                }
            }
            if !self.oneoff_bad_rows.is_empty() {
                ui.colored_label(egui::Color32::RED, format!("แถวที่ผิดรูป ({} แถว):", self.oneoff_bad_rows.len()));
                egui::Grid::new("bad_rows_grid").striped(true).show(ui, |ui| {
                    ui.strong("ไฟล์");
                    ui.strong("แถวที่");
                    ui.strong("สาเหตุ");
                    ui.end_row();
                    for b in self.oneoff_bad_rows.iter().take(50) {
                        ui.label(&b.file_name);
                        ui.label(b.row_num.to_string());
                        ui.label(&b.reason);
                        ui.end_row();
                    }
                });
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("ปี:");
            ui.text_edit_singleline(&mut self.ingest_year_str);
            ui.label("สัปดาห์ (เช่น LW53):");
            ui.text_edit_singleline(&mut self.ingest_week_str);
            if ui.add_enabled(!busy, egui::Button::new("นำเข้าสัปดาห์ (Excel)")).clicked() {
                let db_p = self.db_path.clone();
                let root = self.data_root.clone();
                let yr: i64 = self.ingest_year_str.trim().parse().unwrap_or(2026);
                let wk = self.ingest_week_str.trim().to_string();
                let busy_flag = Arc::clone(&self.bg_busy);
                let log_buf = Arc::clone(&self.bg_log);
                *busy_flag.lock().unwrap() = true;
                *log_buf.lock().unwrap() = format!("กำลังนำเข้า {}/{} ...", yr, wk);
                std::thread::spawn(move || {
                    let msg = match Connection::open(&db_p) {
                        Ok(mut conn) => {
                            let _ = ingest_parameters(&mut conn, &root);
                            match ingest_week(&mut conn, &root, yr, &wk) {
                                Ok((n, warns)) => format!("นำเข้าสำเร็จ {} แถว\nคำเตือน: {:?}", n, warns),
                                Err(e) => format!("ผิดพลาด: {}", e),
                            }
                        }
                        Err(e) => format!("เปิด DB ไม่ได้: {}", e),
                    };
                    *log_buf.lock().unwrap() = msg;
                    *busy_flag.lock().unwrap() = false;
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("cpk_di_master.db:");
            ui.text_edit_singleline(&mut self.from_db_path_str);
            if ui.add_enabled(!busy, egui::Button::new("Import --from-db")).clicked() {
                let db_p = self.db_path.clone();
                let src = PathBuf::from(self.from_db_path_str.trim());
                let busy_flag = Arc::clone(&self.bg_busy);
                let log_buf = Arc::clone(&self.bg_log);
                *busy_flag.lock().unwrap() = true;
                *log_buf.lock().unwrap() = "กำลัง import --from-db ...".to_string();
                std::thread::spawn(move || {
                    let msg = match Connection::open(&db_p) {
                        Ok(mut conn) => match import_from_master_db(&mut conn, &src, &db_p) {
                            Ok((d, b, f)) => format!("Import สำเร็จ: dim={}, batches={}, fact={}", d, b, f),
                            Err(e) => format!("ผิดพลาด: {}", e),
                        },
                        Err(e) => format!("เปิด DB ไม่ได้: {}", e),
                    };
                    *log_buf.lock().unwrap() = msg;
                    *busy_flag.lock().unwrap() = false;
                });
            }
        });
        ui.horizontal(|ui| {
            ui.label("cpk_di_comparison.db:");
            ui.text_edit_singleline(&mut self.comp_db_path_str);
            if ui.add_enabled(!busy, egui::Button::new("Import --comparison")).clicked() {
                let db_p = self.db_path.clone();
                let src = PathBuf::from(self.comp_db_path_str.trim());
                let busy_flag = Arc::clone(&self.bg_busy);
                let log_buf = Arc::clone(&self.bg_log);
                *busy_flag.lock().unwrap() = true;
                *log_buf.lock().unwrap() = "กำลัง import --comparison ...".to_string();
                std::thread::spawn(move || {
                    let msg = match Connection::open(&db_p) {
                        Ok(mut conn) => match import_comparison_db(&mut conn, &src, &db_p) {
                            Ok(n) => format!("Import comparison สำเร็จ: {} แถว", n),
                            Err(e) => format!("ผิดพลาด: {}", e),
                        },
                        Err(e) => format!("เปิด DB ไม่ได้: {}", e),
                    };
                    *log_buf.lock().unwrap() = msg;
                    *busy_flag.lock().unwrap() = false;
                });
            }
        });
        if busy {
            ui.spinner();
        }
        ui.label(self.bg_log.lock().unwrap().as_str());
    }
}

fn render_virtual_table(ui: &mut egui::Ui, table: &TableData, search: &str) {
    if table.headers.is_empty() {
        ui.label("ไม่มีข้อมูล");
        return;
    }
    let q = search.trim().to_ascii_lowercase();
    let filtered: Vec<&Vec<String>> = if q.is_empty() {
        table.rows.iter().collect()
    } else {
        table.rows.iter().filter(|r| r.iter().any(|c| c.to_ascii_lowercase().contains(&q))).collect()
    };

    egui::ScrollArea::horizontal().show(ui, |ui| {
        let mut tb = TableBuilder::new(ui).striped(true).resizable(true).cell_layout(egui::Layout::left_to_right(egui::Align::Center));
        for _ in &table.headers {
            tb = tb.column(Column::initial(110.0).at_least(60.0));
        }
        tb.header(22.0, |mut header| {
            for h in &table.headers {
                header.col(|ui| {
                    ui.strong(h);
                });
            }
        })
        .body(|body| {
            body.rows(20.0, filtered.len(), |mut row| {
                let r = filtered[row.index()];
                for val in r {
                    row.col(|ui| {
                        ui.label(val);
                    });
                }
            });
        });
    });
}

pub fn run_gui(db_path: PathBuf, data_root: PathBuf) -> Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native(
        "SPC Cpk & DI Summary System",
        opts,
        Box::new(move |cc| Ok(Box::new(CpkApp::new(cc, db_path, data_root)))),
    )
    .map_err(|e| anyhow::anyhow!("เปิด GUI ไม่สำเร็จ: {}", e))?;
    Ok(())
}
