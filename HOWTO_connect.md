# วิธีเชื่อมต่อข้อมูล CpkDiReport กับ Power BI / Excel / Python

โปรแกรม CpkDiReport ใช้ฐานข้อมูลแบบไฟล์เดียว (**SQLite**) จึง **ไม่มีโหมด Server (Server Mode)** การเชื่อมต่อจากโปรแกรมภายนอกทำได้ 2 วิธี:

## วิธีที่ 1: ส่งออกเป็นไฟล์ CSV (แนะนำสำหรับ Power BI และไฟล์บน Network Share)
1. เปิดโปรแกรม `CpkDiReport.exe`
2. ที่แท็บที่ 2 (Summary_Report) หรือแท็บที่ 4 กดปุ่ม **"ส่งออกทั้งฐานเป็น CSV"**
3. เลือกโฟลเดอร์ปลายทาง (เช่น โฟลเดอร์บนเครื่องของคุณ)
4. โปรแกรมจะสร้างไฟล์ CSV (UTF-8 มี BOM อ่านภาษาไทยใน Excel ได้ทันที) 3 ไฟล์:
   - `v_export_summary.csv` (ข้อมูลสรุป 52 คอลัมน์หลักจาก `vw_summary_report`)
   - `v_export_kpi_weekly.csv` (ตัวเลข KPI รายสัปดาห์ตรงกับหน้าจอ)
   - `v_export_comparison.csv` (ตารางเปรียบเทียบโมเดล)
5. ใน **Power BI Desktop**: เลือก `Get Data` → `Text/CSV` → เลือกไฟล์ที่ต้องการ

## วิธีที่ 2: อ่านไฟล์ `.db` โดยตรง (SQLite)
> **คำแนะนำ:** หากไฟล์ `.db` อยู่บน Network Share (`\\server\share\...`) ควรคัดลอกมาไว้บนเครื่องก่อนเปิดใน Power BI เพื่อความเร็วและป้องกันการล็อกไฟล์ระหว่างนำเข้าข้อมูล

### สำหรับ Python (`sqlite3` / `pandas`)
```python
import sqlite3, pandas as pd

conn = sqlite3.connect(r"file:D:/path/to/cpk.db?mode=ro", uri=True)
df_summary = pd.read_sql_query("SELECT * FROM v_export_summary WHERE report_year = 2026", conn)
df_kpi = pd.read_sql_query("SELECT * FROM v_export_kpi_weekly", conn)
df_comp = pd.read_sql_query("SELECT * FROM v_export_comparison LIMIT 1000", conn)
conn.close()
```

### สำหรับ Power BI / Excel (ผ่าน SQLite ODBC Driver)
1. ติดตั้ง SQLite ODBC Driver (64-bit) บน Windows
2. ใน Power BI: `Get Data` → `ODBC` → ระบุ Connection String: `Driver={SQLite3 ODBC Driver};Database=D:\path\to\cpk.db;`
3. เลือก View ที่ต้องการ: `v_export_summary`, `v_export_kpi_weekly`, `v_export_comparison`
