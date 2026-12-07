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
    query_area_pivot, query_db_badges, query_kpis, query_years_weeks, verify_summary_text,
    KpiSummary, PivotTable,
};

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    ExecutiveSummary,
    SummaryReport,
    Ooc7Days,
    ComparisonAndFormula,
    IngestData,
    DataEditor,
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
    pivots: Vec<PivotTable>,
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
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "noto_thai".to_owned());
        fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "noto_thai".to_owned());
        fonts.families.insert(
            egui::FontFamily::Name("noto_bold".into()),
            vec!["noto_thai_bold".to_owned(), "noto_thai".to_owned()],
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
        self.kpi = query_kpis(&conn, self.selected_year, &self.selected_week, self.cat_abc_only).unwrap_or_default();

        self.pivots = ["jedec", "aiag", "di", "d1", "d2", "d3", "ooc"]
            .iter()
            .filter_map(|k| query_area_pivot(&conn, self.selected_year, &self.selected_week, k, self.cat_abc_only).ok())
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
                ui.selectable_value(&mut self.active_tab, Tab::DataEditor, "6. SPC Data Editor (อ่านอย่างเดียว)");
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
        });
    }
}

impl CpkApp {
    fn ui_exec_summary(&self, ui: &mut egui::Ui) {
        let bold_fam = egui::FontFamily::Name("noto_bold".into());
        ui.horizontal(|ui| {
            let cards = [
                ("Active Channels (Total)", format!("{}", self.kpi.active_channels)),
                ("Overall % Cpk(JEDEC) > 1.5 (Target >= 90%)", format!("{:.1}% (>2.0: {:.1}%)", self.kpi.cpk_jedec_pass_pct, self.kpi.cpk_jedec_gt2_pct)),
                ("Overall % Cpk(AIAG) > 1.67 (Target >= 90%)", format!("{:.1}% (>2.0: {:.1}%)", self.kpi.cpk_aiag_pass_pct, self.kpi.cpk_aiag_gt2_pct)),
                ("Overall % Pass DI >= 0.7 (Target >= 90%)", format!("{:.1}% (Pass {}/{})", self.kpi.di_pass_pct, self.kpi.di_pass_cnt, self.kpi.active_channels)),
                ("7-Days %OOC / %Comment", format!("{:.2}% / {:.2}%", self.kpi.ooc_7d_pct, self.kpi.comment_pct)),
            ];
            for (title, val) in cards {
                ui.group(|ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(title).family(bold_fam.clone()).size(11.5));
                        ui.label(egui::RichText::new(val).family(bold_fam.clone()).size(16.0).color(egui::Color32::from_rgb(15, 32, 67)));
                    });
                });
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (idx, tbl) in self.pivots.iter().enumerate() {
                ui.label(egui::RichText::new(&tbl.title).family(bold_fam.clone()).size(14.0).color(egui::Color32::from_rgb(15, 32, 67)));
                ui.push_id(format!("pivot_tbl_{}", idx), |ui| {
                    egui::Grid::new(format!("pivot_grid_{}", idx)).striped(true).show(ui, |ui| {
                        for h in &tbl.headers {
                            egui::Frame::none().fill(egui::Color32::from_rgb(225, 230, 238)).inner_margin(egui::Margin::symmetric(6.0, 3.0)).show(ui, |ui| {
                                ui.label(egui::RichText::new(h).family(bold_fam.clone()));
                            });
                        }
                        ui.end_row();
                        for r in &tbl.rows {
                            let is_tot = r.first().map(|s| s.ends_with("Total")).unwrap_or(false);
                            for cell in r {
                                if is_tot {
                                    ui.label(egui::RichText::new(cell).family(bold_fam.clone()));
                                } else {
                                    ui.label(cell);
                                }
                            }
                            ui.end_row();
                        }
                    });
                });
                ui.add_space(8.0);
            }
        });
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
