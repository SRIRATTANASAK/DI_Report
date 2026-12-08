# REPORT_phase7 — UI v3 (กล่อง Tab 1, 3 ธีม, Targets, Menu Bar, Tab 7 Trend)

## 1. สิ่งที่ทำเพิ่มใน Phase 7
- **Tab 1 Executive Summary ([src/gui.rs](file:///D:/OpenBot/_Team/tasks/1cebde17-940e-45b9-af2c-d269d325adb2/repo/src/gui.rs)):**
  - กล่องขาวขอบ `#C9D3E0` พร้อมแถบหัวเรื่องสีตามธีมและตัวหนา (`NotoSans-SemiBold.ttf` + `NotoSansThai-SemiBold.ttf`) ทั้ง 5 KPI cards และ 7 pivot tables
  - `ScrollArea::both` แบบ `AlwaysVisible` + `ScrollStyle::solid()` + ปุ่มกระโดด `1..7`
  - สัญลักษณ์ `✔` / `✖ ไม่ผ่าน` / `—` วาดเฉพาะตอนแสดงผล (ไม่ปนใน CSV/Excel)
- **3 ธีมพื้นหลัง (A.7):** Sky (`#EAF4FF` / `#D6E8FF`), Mint (`#E8F8F0` / `#D3F0E0`), Warm Cream (`#FFF6E5` / `#FFE8BF`) คงแถบหัว Navy
- **Targets ([src/report.rs](file:///D:/OpenBot/_Team/tasks/1cebde17-940e-45b9-af2c-d269d325adb2/repo/src/report.rs), [src/gui.rs](file:///D:/OpenBot/_Team/tasks/1cebde17-940e-45b9-af2c-d269d325adb2/repo/src/gui.rs)):** หน้าต่างกำหนดเป้าหมาย (`target_*` ใน `settings`, บันทึกผ่าน connection RW แยก, เกณฑ์ Cpk คงที่ 1.5/1.67)
- **Menu Bar:** `File` / `Data` / `View` / `Tools` / `Help` (ฝัง `HOWTO_connect.md` ด้วย `include_str!`)
- **Tab 7 Trend + CLI `trend` ([src/main.rs](file:///D:/OpenBot/_Team/tasks/1cebde17-940e-45b9-af2c-d269d325adb2/repo/src/main.rs)):** `egui_plot 0.29` 2 กราฟ (`% ผ่าน` และ `%OOC`), ตารางรายสัปดาห์, Export CSV/Excel, และคำสั่ง `trend --year --from --to` ใช้ `query_trend` ร่วมกัน

## 2. ผลทดสอบ
- `cargo test --quiet`: **exit 0** (`4 passed; 0 failed`)
- `cargo build --release --quiet`: **exit 0, 0 warnings**
- `CpkDiReport.exe`: **10,182,144 bytes** (9.71 MiB; เพิ่มจาก `9,199,104` bytes = **+983,040 bytes** / +0.94 MiB จาก `egui_plot 0.29` + `NotoSans-SemiBold.ttf`)
- `CpkDiReport.exe verify`: **exit 0, PASS**
- `trend --year 2026 --from LW01 --to LW05`: ตรงตามตาราง A.4 (LW01 เฉพาะ `d2` 69.15✖ และ `d3` 81.23✖ ที่ไม่ผ่าน)

## 3. สิ่งที่ยังไม่ได้ทดสอบใน session นี้
- การเปิดหน้าต่าง GUI เพื่อจับภาพหน้าจอ (Tab 1, หน้าต่าง Targets, Menu Bar, Tab 7 Trend) ใน session แบบ headless นี้
