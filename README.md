# DI_Report — CpkDiReport

โปรแกรมอ่านข้อมูล SPC รายสัปดาห์ (Cpk / DI) แล้วสรุปเป็นรายงานและดูย้อนหลังได้
เขียนด้วย Rust + SQLite เป็นไฟล์ `.exe` เดียว (portable) ไม่ต้องติดตั้ง Excel, .NET หรือฐานข้อมูลเพิ่ม

> **สถานะ:** Phase 1 เสร็จแล้ว = นำเข้าข้อมูล + กติกาเลือกข้อมูล H→J→N + ฐานข้อมูล
> หน้าจอรายงาน/กราฟ/ส่งออก Excel และการคำนวณสถิติ (Propose UCL/CL ฯลฯ) อยู่ในเฟสถัดไป

## ข้อมูลเข้า

```
D:\...\DI_Data\<ปี>\LWxx\        ← 1 โฟลเดอร์ต่อสัปดาห์ (ไฟล์ชื่อซ้ำกันได้ เพราะแยกโฟลเดอร์)
├── EOL(H).xlsx   EOL(J).xlsx   EOL(N).xlsx
├── FOL(H).xlsx   FOL(J).xlsx   FOL(N).xlsx
├── PRE-ASSY(H/J/N).xlsx  หรือ  Pre-Assy(H/J/N).xlsx
└── TMSP(H/J/N).xlsx
```

| รหัสไฟล์ | ความหมาย |
|---|---|
| `(H)` | ข้อมูล 7 วัน |
| `(J)` | ข้อมูล 30 วัน |
| `(N)` | ข้อมูล 90 วัน |

โปรแกรม **อ่านไฟล์อย่างเดียว** ไม่แก้ ไม่ย้าย ไม่ลบไฟล์ต้นฉบับ

## กติกาเลือกข้อมูล (หัวใจของโปรแกรม)

ต่อ 1 ช่องข้อมูล (`ch_id` + Sub SPC Channel) ตรวจตามลำดับชั้น:

1. `(H)` ถ้า `k(tot) > 25` → ใช้แถวนี้
2. ไม่ผ่าน → `(J)` ถ้า `k(tot) > 25` → ใช้แถวนี้
3. ไม่ผ่าน → `(N)` ถ้า `k(tot) > 25` → ใช้แถวนี้
4. ไม่ผ่านทั้งสาม → ตัดออก และบันทึกเหตุผลไว้

เกณฑ์ 25 ปรับได้ใน `config.toml` (`min_samples`) หรือตาราง `settings` ในฐานข้อมูล

## ใช้งาน

```bat
CpkDiReport ingest --week LW01     :: นำเข้าหนึ่งสัปดาห์
CpkDiReport ingest --all           :: นำเข้าทุกสัปดาห์ที่พบ
CpkDiReport status                 :: สรุปจำนวนแถว/สัปดาห์ + คำเตือน
CpkDiReport verify                 :: ตรวจกติกาและความซ้ำ
```

ผลลัพธ์เก็บใน `data/cpk.db` (SQLite) ตารางหลัก: `raw_rows` (ข้อมูลดิบทุกชั้น H/J/N),
view `v_selected` (แถวที่ถูกเลือก 1 แถว/ช่อง), `excluded`, `import_log`, `dim_week`, `dim_parameter`, `settings`

## Build

ดู [BUILD.md](BUILD.md) — ต้องมี Rust และ LLVM-MinGW (`x86_64-w64-mingw32-clang`)
ผลลัพธ์: `target/x86_64-pc-windows-gnullvm/release/CpkDiReport.exe` (~3.3 MB)

## หมายเหตุ

- ไม่มีข้อมูลองค์กรหรือไฟล์ Excel จริงอยู่ใน repo นี้ (ฐานข้อมูล `cpk.db` ไม่ถูก commit)
- ค่า Cp / Cpk / DI / d1–d3 ในข้อมูลเป็นค่าที่ระบบ SPC ต้นทางคำนวณมาแล้ว โปรแกรมนี้ไม่ได้คำนวณซ้ำ
