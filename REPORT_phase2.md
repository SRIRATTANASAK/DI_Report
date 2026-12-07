# รายงานผล Phase 2A + 2B — CpkDiReport (Rust)

- วันที่: 7 ธ.ค. 2026
- ผู้ลงมือ (Coder): น้องน้ำฝน (Gemini/Hydrogen)
- อ้างอิงใบงาน: `SPEC-CPKDI-MASTER-2026-12-07.md` (rev.2)

## 1. สรุปผลการสร้างและทดสอบ

| รายการ | ผลลัพธ์ | เกณฑ์ |
|---|---|---|
| `cargo test` | **2 passed, 0 failed** (exit 0) | สูตรถูก 5 + สูตรผิด/NaN/depth 7 เคส |
| `cargo build --release` | **exit 0, 0 warnings** | REQ-C02 |
| `CpkDiReport.exe` | **8.35 MB** (8,759,296 bytes) | ≤ 40 MB (REQ-G13) |
| `data/cpk.db` (หลัง VACUUM) | **146.07 MB** (153,161,728 bytes) | ≤ 150 MB (REQ-S04) |
| `dim_parameters` | **1,479 แถว** (`ch_id=2694` เหลือ 1 แถว `category='K'`) | REQ-D03 |
| `vw_summary_report` | **69 คอลัมน์** | REQ-S02 |
| `import --from-db` | **255,774 แถว** (696 batches) | REQ-D08 |
| `import --comparison` | **88,850 แถว** (`INSERT OR IGNORE` บน `source_record_id`) | REQ-D09 (89,722 ในต้นทาง มี `source_record_id` ซ้ำ 872 แถว) |
| `verify` | **PASS** (`v_selected_dups=0`, `integrity_check=ok`) | REQ-C03 |

## 2. ไฟล์ที่เพิ่ม/แก้ไขใน Repo

- `Cargo.toml` — เพิ่ม `eframe = "0.29"`, `egui_extras = "0.29"`, `rust_xlsxwriter = "0.79"`
- `assets/fonts/NotoSansThai.ttf` + `licenses/OFL-NotoSansThai.txt` — ฟอนต์ภาษาไทย OFL
- `src/schema.rs` — สคีมา v2 (ตัด 20 คอลัมน์ล็อต, `vw_summary_report` 69 คอลัมน์, `vw_ooc_7days`, `vw_weekly_kpi_summary`, `model_comparison`, `formula_registry`, `formula_history`, `settings`)
- `src/formula.rs` — ตัวแปลนิพจน์ AST ปลอดภัย (whitelist, depth ≤ 32, len ≤ 500, `atan/exp/ln/log/sqrt/min/max/abs/round/if`) + seed สูตร Cypress/IFX/BKK + unit tests
- `src/import_db.rs` — `import --from-db` และ `import --comparison` พร้อมสำรอง DB อัตโนมัติ
- `src/ingest.rs`, `src/xlsx.rs`, `src/report.rs` — อัปเดตรองรับหลายปี, กติกา legacy (`H > 25`, `J/N >= 25`), SQL สรุปส่วนกลาง
- `src/gui.rs`, `src/main.rs` — หน้าจอ GUI 6 แท็บ (`eframe`/`egui_extras`) + CLI

## 3. สิ่งที่ยังไม่ได้ทดสอบในรอบนี้

- ยังไม่ได้เปิดหน้าต่าง GUI แบบ interactive เพื่อจับภาพหน้าจอ (รันบน headless agent session)
- ยังไม่ได้ทดสอบเปิด `.exe` บนเครื่องอื่น (Windows 10+ ที่มี GPU/OpenGL)
- `data/cpk.db` เดิม (311 MB) ถูกเปลี่ยนชื่อสำรองเป็น `data/cpk.db.bak` แล้ว
