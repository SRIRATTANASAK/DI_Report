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
use crate::report::{query_db_badges, query_kpis, query_pivot, query_years_weeks, KpiSummary, PivotRow};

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
    pivots: Vec<(&'static str, Vec<PivotRow>)>,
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
}

impl CpkApp {
    pub fn new(cc: &eframe::CreationContext<'_>, db_path: PathBuf, data_root: PathBuf) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "noto_thai".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/NotoSansThai.ttf")),
        );
        fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "noto_thai".to_owned());
        fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "noto_thai".to_owned());
        cc.egui_ctx.set_fonts(fonts);
        cc.egui_ctx.set_visuals(egui::Visuals::light());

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
        };
        app.refresh_all();
        app
    }

    fn open_conn(&self) -> Result<Connection> {
        if !self.db_path.exists() {
            anyhow::bail!("ไม่พบไฟล์ฐานข้อมูล: {}", self.db_path.display());
        }
        Ok(Connection::open(&self.db_path)?)
    }

    fn refresh_all(&mut self) {
        let Ok(conn) = self.open_conn() else {
            self.status_msg = format!("ไม่พบฐานข้อมูล: {}", self.db_path.display());
            return;
        };
        if let Ok(yw) = query_years_weeks(&conn) {
            if !yw.is_empty() && !yw.iter().any(|(y, w)| *y == self.selected_year && w == &self.selected_week) {
                // REQ-X05: default to latest week
                self.selected_year = yw[0].0;
                self.selected_week = yw[0].1.clone();
            }
            self.years_weeks = yw;
        }
        self.badges = query_db_badges(&conn).unwrap_or((0, 0, 0));
        self.kpi = query_kpis(&conn, self.selected_year, &self.selected_week, self.cat_abc_only).unwrap_or_default();

        let pivot_cols = [
            ("Cpk(JEDEC) Status", "Cpk(JEDEC) Status"),
            ("Cpk(AIAG) Status", "Cpk(AIAG) Status"),
            ("DI Status", "DI status"),
            ("d1 Status", "d1 Status"),
            ("d2 Status (Control Limits)", "Control Limits Condition"),
            ("d3 Status (Process Average)", "Process Average Status"),
            ("d3 Pass/Fail", "d3 Status"),
        ];
        self.pivots = pivot_cols
            .iter()
            .map(|(title, col)| (*title, query_pivot(&conn, self.selected_year, &self.selected_week, col, self.cat_abc_only).unwrap_or_default()))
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
        egui::TopBottomPanel::top("header").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("SPC Cpk & DI Summary System");
                ui.separator();
                ui.label(format!(
                    "Master DB: {} Params | {} Files | {} Records",
                    self.badges.0, self.badges.1, self.badges.2
                ));
                ui.separator();
                if ui.button("รีเฟรชข้อมูล").clicked() {
                    self.refresh_all();
                }
                if ui.button("+ นำเข้า Raw Data").clicked() {
                    self.active_tab = Tab::IngestData;
                }
                if ui.button("เปรียบเทียบโมเดล").clicked() {
                    self.active_tab = Tab::ComparisonAndFormula;
                }
            });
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
        ui.horizontal(|ui| {
            let cards = [
                ("Active Channels", format!("{}", self.kpi.active_channels)),
                ("% Cpk(JEDEC) > 1.5", format!("{:.1}%", self.kpi.cpk_jedec_pass_pct)),
                ("% Cpk(AIAG) > 1.67", format!("{:.1}%", self.kpi.cpk_aiag_pass_pct)),
                ("% Pass DI >= 0.7", format!("{:.1}%", self.kpi.di_pass_pct)),
                ("7-Days %OOC / %Comment", format!("{:.1}% / {:.1}%", self.kpi.ooc_7d_pct, self.kpi.comment_pct)),
            ];
            for (title, val) in cards {
                ui.group(|ui| {
                    ui.vertical(|ui| {
                        ui.label(title);
                        ui.heading(val);
                    });
                });
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (title, rows) in &self.pivots {
                ui.strong(*title);
                egui::Grid::new(*title).striped(true).show(ui, |ui| {
                    ui.strong("Status");
                    ui.strong("Count");
                    ui.strong("%");
                    ui.end_row();
                    for r in rows {
                        ui.label(&r.label);
                        ui.label(r.count.to_string());
                        ui.label(format!("{:.2}%", r.pct));
                        ui.end_row();
                    }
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
        ui.label(format!("ตารางเปรียบเทียบ (ปี {} สัปดาห์ {}): {} แถว", self.selected_year, self.selected_week, self.comp_table.rows.len()));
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
