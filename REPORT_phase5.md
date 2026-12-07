# REPORT_phase5 — มาตรฐานชื่อพื้นที่ (EOL, FOL, Pre-Assy, TMSP)

## 1. สิ่งที่เปลี่ยน
- [src/schema.rs](file:///D:/OpenBot/_Team/tasks/1cebde17-940e-45b9-af2c-d269d325adb2/repo/src/schema.rs): เพิ่ม `normalize_area(raw)` + unit tests 2 ชุด (`test_normalize_area_canonical`, `test_normalize_area_unknown`) และปรับ `vw_summary_report` กับ `vw_ooc_7days` ให้แสดงชื่อมาตรฐาน 4 ค่า (`EOL`, `FOL`, `Pre-Assy`, `TMSP`) โดย **ไม่แก้ข้อมูลดิบ** ใน `fact_spc_raw` / `dim_parameters` (REQ-A07 — ย้อนกลับได้ทันที)
- [src/oneoff_import.rs](file:///D:/OpenBot/_Team/tasks/1cebde17-940e-45b9-af2c-d269d325adb2/repo/src/oneoff_import.rs) & [src/main.rs](file:///D:/OpenBot/_Team/tasks/1cebde17-940e-45b9-af2c-d269d325adb2/repo/src/main.rs): normalize ค่า `area` ตอนนำเข้า (CLI + GUI) และแจ้งเตือนเมื่อพบชื่อนอกมาตรฐาน
- [src/report.rs](file:///D:/OpenBot/_Team/tasks/1cebde17-940e-45b9-af2c-d269d325adb2/repo/src/report.rs): `status` และ `verify` รายงานหากพบชื่อพื้นที่นอกมาตรฐานใน `vw_summary_report`

## 2. ผลทดสอบ
- `cargo test --quiet`: **exit 0** (`4 passed; 0 failed`)
- `cargo build --release --quiet`: **exit 0, 0 warnings**
- `CpkDiReport.exe`: **9,119,232 bytes** (`8.70 MiB`)
- `CpkDiReport.exe verify`: **exit 0, PASS** (`vw_summary_report_cols=69`, `dim_parameters=1479`, `fact_spc_raw=255774`, `v_export_summary=21920`, `v_export_kpi_weekly=56`, `v_export_comparison=89722`)
- `SELECT Area, COUNT(*) FROM vw_summary_report GROUP BY Area`: `EOL=6402`, `FOL=13030`, `Pre-Assy=1400`, `TMSP=1088`
- `SELECT DISTINCT Area` ของ `vw_ooc_7days` และ `v_export_summary`: `EOL`, `FOL`, `Pre-Assy`, `TMSP`
- ทดสอบนำเข้า `--area pre-assy` → `file_area = 'Pre-Assy'`
- ทดสอบนำเข้า `--area XYZ` → `file_area = 'XYZ'` พร้อมคำเตือน `WARN: พบชื่อพื้นที่นอกมาตรฐาน (เก็บตามเดิม): XYZ`
