# REPORT_phase3 — CpkDiReport (P3 Rev 2)

## 1. ผล Build & Verify
- `cargo test --quiet`: **exit 0** (`2 passed; 0 failed`)
- `cargo build --release --quiet`: **exit 0**, **0 warnings**
- `CpkDiReport.exe`: **9,040,896 bytes** (`8.62 MiB` ≤ 40 MB)
- `CpkDiReport.exe verify`: **PASS (exit 0)**
  - `v_selected_dups=0`
  - `vw_summary_report_cols=69`
  - `dim_parameters=1479`, `ch_id_2694=1`
  - `fact_spc_raw=255774`
  - `integrity_check=ok`

## 2. รายการ REQ ที่ทำแล้ว
- **ความปลอดภัย (D1, D3, D5, D6, D11):** ใช้ `PRAGMA journal_mode = DELETE` + `busy_timeout = 5000`, เปิด DB แบบ `SQLITE_OPEN_READ_ONLY` เป็นค่าเริ่มต้น, `verify` ตรวจ `fact_spc_raw > 0` และจำนวนคอลัมน์/พารามิเตอร์, สำรอง DB ด้วย `VACUUM INTO` พร้อมตรวจขนาดไฟล์, ลบ `UNIQUE` บน `source_file_path`
- **เชื่อมต่อฐานข้อมูล (REQ-C01..C06):** เพิ่ม `--db <path>` ใน CLI, `validate_db` ตรวจไฟล์/integrity/สคีมา, โหมดอ่านอย่างเดียวเมื่อโฟลเดอร์เขียนไม่ได้, ช่องเลือกไฟล์ `.db` + ปุ่ม "ใช้ค่าเริ่มต้น" + สร้างฐานใหม่เมื่อไม่พบไฟล์ + บันทึก `db_path` ลง `config.toml`
- **นำเข้าไฟล์ภายนอก (REQ-I01..I09, D2, D4):** โมดูล `src/oneoff_import.rs` + แท็บ 5 รองรับ `.xlsx`/`.csv`/`.txt`, เลือก delimiter & encoding (UTF-8 / TIS-620 / ANSI), map คอลัมน์ (บังคับ `ch_id`, `ckc_id`, `period_code`, `k_total`, `area`), preview 10 แถว, จัดการซ้ำระดับ `year+week+area+period` (แทนที่/ข้าม/ยกเลิก), สำรอง DB อัตโนมัติ, บันทึก `import_log`, รายงานแถวเสีย, ปุ่มตรวจเลข (Verify)
- **Export & Power BI (REQ-E01..E04, D7, D8, D10):** เพิ่ม `v_export_summary`, `v_export_kpi_weekly`, `v_export_comparison` ใน `src/schema.rs`, คู่มือ `HOWTO_connect.md`, ปุ่ม "ส่งออกทั้งฐานเป็น CSV" แบบเลือกโฟลเดอร์ปลายทาง
- **ค่าเริ่มต้นหน้าจอ (REQ-D01, D02, D9b):** คง `cat_abc_only = false` (LW01 = 389), แสดงป้ายเมื่อเปิดตัวกรอง, และคงค่าเริ่มต้นที่ `2026-LW01` พร้อมหมายเหตุเมื่อมีข้อมูลปี 2027

## 3. สิ่งที่ยังไม่ได้ทดสอบใน session นี้
- การเปิดหน้าต่าง GUI แบบโต้ตอบจริงและการจับภาพหน้าจอ (headless session)
- การทดสอบเชื่อมไฟล์ `.db` บน Network Share (`\\server\share\...`) และ Power BI จริง

## 4. หมายเหตุเกณฑ์เลือกแถวเข้า Summary (`H > 25`)
- ไฟล์ตัวอย่าง `EOL-H-.csv` / `EOL-H-.txt` มีข้อมูล 688 แถว แต่ส่วนใหญ่มี `k_total = 14` จึงมีเพียง **4 แถว** ที่ผ่านเกณฑ์ `k_total > 25` ของชั้น `H` เข้าสู่ `vw_summary_report` (อีก 684 แถวถูกเก็บไว้ใน `fact_spc_raw` ตามปกติ ไม่ได้หายไป — เป็นไปตามกติกาเดิม)
