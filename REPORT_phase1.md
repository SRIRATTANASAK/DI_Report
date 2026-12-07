# รายงาน Phase 1 — CpkDiReport (น้องมะลิ, 7 ธ.ค. 2026)

## สรุป
- เฟส 1 ใช้งานได้ ผ่านเกณฑ์ §5 ข้อ 1–9 โดยข้อ 1 มีเงื่อนไขเครื่องมือ build (ดู "ต่างจากที่คาด")
- ยังไม่ commit, ไม่ push, ไม่ได้ตั้ง remote
- exe (CLI): 3,288,576 ไบต์ · `data/cpk.db`: 311,447,552 ไบต์
- 53 สัปดาห์: แถวดิบ 233,526 · ช่อง 77,842 · เลือก 20,215 (H 4,960 / J 7,930 / N 7,325) · ตัด 57,627 · invalid_ch_id 0 · แถวซ้ำ 0
- เวลานำเข้าทั้งหมด 25.61 วินาที (รายสัปดาห์ 0.36–0.55 วินาที) · คำเตือน 210 รายการ

## คำสั่งและ exit code
| คำสั่ง | exit |
|---|---|
| `cargo build --release` (หลัง `cargo clean`, ไม่มี warning) | 0 |
| `CpkDiReport ingest --week LW01 / LW20 / LW45 / LW53` | 0 ทุกตัว |
| `CpkDiReport ingest --week LW01` ซ้ำ (imported=0, skipped_unchanged=12) | 0 |
| `CpkDiReport ingest --all` (จากฐานข้อมูลว่าง) | 0 |
| `CpkDiReport status` | 0 |
| `CpkDiReport verify` (5 ข้อ PASS) | 0 |

## เกณฑ์ผ่าน §5
| # | เกณฑ์ | ผลจริง |
|---|---|---|
| 1 | build | exit 0 |
| 2 | selected LW01/20/45/53 | 379 / 360 / 399 / 388 |
| 3 | LW01 ช่อง → เลือก → ตัด | 1,446 → 379 → 1,067 |
| 4 | LW01 แถวดิบ | H/J/N = 1,446 × 3 = 4,338 |
| 5 | ซ้ำ | 0 |
| 6 | รันซ้ำ | จำนวนเท่าเดิม, log skipped_unchanged 12 |
| 7 | คำเตือน | LW39/45/46 ไฟล์เกิน, LW51 EOL.xlsx, LW45 Singulation_Fail_DI.xlsx, Pre-Assy LW07–LW53, invalid_ch_id ไม่มี |
| 8 | ต้นฉบับ | แฮช SHA-256 ของ 716 ไฟล์ใต้ DI_Data (รวม LW01 14 ไฟล์) ก่อน/หลังตรงกันทั้งหมด |
| 9 | ไม่มีสูตรสถิติ | ตรวจโค้ดไม่พบ sqrt/pow/ค่าเฉลี่ย/stddev ค่าดัชนีเก็บตามไฟล์ |

ทดสอบเพิ่มบนสำเนาข้อมูล (ลบสำเนาแล้ว): วางไฟล์ทับ → แทนเฉพาะ 688 แถวของไฟล์นั้น, อีก 11 ไฟล์ข้าม · เปลี่ยนเกณฑ์เป็น 30 → LW01 เลือก 353 ตัด 1,093 · verify PASS

## ต่างจากที่คาด / สิ่งที่สีนวลควรรู้
1. **Build**: ตัวคอมไพล์ C ในเครื่อง (LLVM-MinGW) เข้ากับ Rust target เดิม (gnu) ไม่ได้ (ลิงก์ไม่ผ่าน แล้ว exe crash) จึงเพิ่ม `rustup target add x86_64-pc-windows-gnullvm` (ถอดได้ ค่าเริ่มต้นเครื่องไม่เปลี่ยน) ตั้งค่าใน `.cargo/config.toml` ซึ่งเป็นค่าเฉพาะเครื่องและไม่เข้า git; วิธีตั้งอยู่ใน `BUILD.md`
2. exe อยู่ที่ `target\x86_64-pc-windows-gnullvm\release\CpkDiReport.exe`
3. ใช้ `calamine` 0.31 (0.26 คอมไพล์ไม่ผ่าน)
4. ใช้รอบแก้ build/crash ครบ 5 จาก 5 รอบ หลังจากนั้นเป็นการ build ซ้ำแบบ clean เพื่อยืนยันและทดสอบ
5. **cpk.db 311 MB** ไม่ใช่ 15–25 MB ตามแบบ: `extra_json` ราว 147 ล้านตัวอักษร (ใบงานสั่งเก็บทุกคอลัมน์ทุกชั้น)
6. `Parameter.xlsx` มี ch_id ซ้ำ 3 แถว ใบงานไม่ได้กำหนด จึงเก็บแถวแรกและเตือน (ได้ 1,477 ch_id) — ขอให้ยืนยัน
7. รายละเอียดที่ใบงานไม่ได้กำหนด: `excluded` เก็บ 1 แถวต่อช่องที่ไม่ผ่านทั้งสามชั้น · ข้อความในช่องตัวเลขเก็บใน `extra_json` · ไฟล์ค้างของ Excel (`~$...`) ถูกเตือนว่าข้าม · `.gitignore` เพิ่ม `evidence/`, `.cargo/`
8. ยังไม่ได้ทดสอบรัน exe บนเครื่องอื่น (ใช้ Universal CRT ที่มีใน Windows 10 ขึ้นไป)

## หลักฐาน SQL (ผลจริง)
```
SQL> SELECT week_id,COUNT(*) FROM v_selected WHERE week_id IN ('2026-LW01','2026-LW20','2026-LW45','2026-LW53') GROUP BY 1 ORDER BY 1
  -> [('2026-LW01', 379), ('2026-LW20', 360), ('2026-LW45', 399), ('2026-LW53', 388)]
SQL> SELECT tier,COUNT(*) FROM raw_rows WHERE week_id='2026-LW01' GROUP BY tier ORDER BY tier
  -> [('H', 1446), ('J', 1446), ('N', 1446)]
SQL> SELECT COUNT(*) FROM (SELECT week_id,ch_id,sub_channel FROM v_selected GROUP BY 1,2,3 HAVING COUNT(*)>1)
  -> [(0,)]
SQL> SELECT COUNT(*),MIN(k_total) FROM v_selected
  -> [(20215, 26.0)]
SQL> SELECT reason='invalid_ch_id',COUNT(*) FROM excluded GROUP BY 1
  -> [(0, 57627)]
SQL> SELECT COUNT(*) FROM raw_rows WHERE k_total IS NULL
  -> [(0,)]
SQL> SELECT COUNT(*),SUM(p.ch_id IS NULL) FROM v_selected s LEFT JOIN dim_parameter p USING(ch_id) WHERE s.week_id='2026-LW01'
  -> [(379, 0)]
SQL> SELECT COUNT(*) FROM dim_parameter
  -> [(1477,)]
SQL> SELECT MIN(week_id),COUNT(DISTINCT week_id) FROM import_log WHERE warning LIKE '%''Pre-Assy''%'
  -> [('2026-LW07', 47)]
SQL> SELECT week_id,src_file FROM import_log WHERE warning LIKE 'file skipped%' AND src_file NOT LIKE '%Cpk_And_DI%' ORDER BY 1,2
  -> [('2026-LW39', 'CPK0_Carsem_PG-FCBGA.xlsx'), ('2026-LW39', 'GAGE _Carsem_PG-FCBGA.xlsx'), ('2026-LW45', 'Singulation_Fail_DI.xlsx'), ('2026-LW46', 'DI_Compare_CY-IFX.xlsx'), ('2026-LW46', 'Singulation.xlsx'), ('2026-LW51', 'EOL.xlsx')]
SQL> SELECT CAST(AVG(LENGTH(extra_json)) AS INT),SUM(LENGTH(extra_json))/1000000,SUM(LENGTH(graphics))/1000000,SUM(LENGTH(violations))/1000000,SUM(LENGTH(chart_desc))/1000000,SUM(LENGTH(parameter_raw))/1000000 FROM raw_rows
  -> [(630, 147, None, 1, 3, 5)]
```

## จำนวนรายสัปดาห์
```
week	raw_rows	channels	selected	excluded	H	J	N	invalid_ch_id
2026-LW01	4338	1446	379	1067	92	145	142	0
2026-LW02	4338	1446	380	1066	65	158	157	0
2026-LW03	4338	1446	379	1067	112	122	145	0
2026-LW04	4338	1446	384	1062	93	141	150	0
2026-LW05	4338	1446	383	1063	107	135	141	0
2026-LW06	4338	1446	382	1064	89	161	132	0
2026-LW07	4338	1446	381	1065	90	152	139	0
2026-LW08	4335	1445	382	1063	92	144	146	0
2026-LW09	4335	1445	362	1083	78	155	129	0
2026-LW10	4335	1445	364	1081	96	145	123	0
2026-LW11	4335	1445	364	1081	99	131	134	0
2026-LW12	4335	1445	362	1083	102	136	124	0
2026-LW13	4335	1445	363	1082	52	168	143	0
2026-LW14	4335	1445	365	1080	61	161	143	0
2026-LW15	4335	1445	363	1082	86	123	154	0
2026-LW16	4335	1445	361	1084	101	113	147	0
2026-LW17	4335	1445	363	1082	111	124	128	0
2026-LW18	4335	1445	355	1090	102	146	107	0
2026-LW19	4335	1445	357	1088	113	145	99	0
2026-LW20	4335	1445	360	1085	104	153	103	0
2026-LW21	4335	1445	361	1084	100	159	102	0
2026-LW22	4455	1485	375	1110	73	201	101	0
2026-LW23	4455	1485	377	1108	89	170	118	0
2026-LW24	4455	1485	378	1107	104	139	135	0
2026-LW25	4455	1485	383	1102	106	138	139	0
2026-LW26	4455	1485	385	1100	93	162	130	0
2026-LW27	4455	1485	384	1101	110	149	125	0
2026-LW28	4455	1485	370	1115	40	195	135	0
2026-LW29	4455	1485	368	1117	53	164	151	0
2026-LW30	4455	1485	376	1109	69	142	165	0
2026-LW31	4455	1485	376	1109	99	114	163	0
2026-LW32	4455	1485	387	1098	93	131	163	0
2026-LW33	4455	1485	385	1100	91	146	148	0
2026-LW34	4455	1485	391	1094	96	146	149	0
2026-LW35	4455	1485	388	1097	88	164	136	0
2026-LW36	4455	1485	392	1093	87	161	144	0
2026-LW37	4455	1485	391	1094	89	144	158	0
2026-LW38	4455	1485	397	1088	100	126	171	0
2026-LW39	4455	1485	394	1091	101	135	158	0
2026-LW40	4455	1485	396	1089	125	129	142	0
2026-LW41	4455	1485	401	1084	104	163	134	0
2026-LW42	4455	1485	407	1078	103	165	139	0
2026-LW43	4455	1485	403	1082	88	178	137	0
2026-LW44	4446	1482	403	1079	100	154	149	0
2026-LW45	4446	1482	399	1083	100	157	142	0
2026-LW46	4446	1482	396	1086	108	136	152	0
2026-LW47	4446	1482	393	1089	110	141	142	0
2026-LW48	4446	1482	392	1090	105	144	143	0
2026-LW49	4446	1482	397	1085	117	134	146	0
2026-LW50	4446	1482	403	1079	100	168	135	0
2026-LW51	4446	1482	397	1085	104	169	124	0
2026-LW52	4446	1482	393	1089	83	175	135	0
2026-LW53	4446	1482	388	1094	87	173	128	0
TOTAL	233526	77842	20215	57627	4960	7930	7325	0
```

## เวลาต่อสัปดาห์
```
2026-LW01: imported=12 skipped_unchanged=0 skipped_files=1 time=0.37s
2026-LW02: imported=12 skipped_unchanged=0 skipped_files=1 time=0.37s
2026-LW03: imported=12 skipped_unchanged=0 skipped_files=1 time=0.36s
2026-LW04: imported=12 skipped_unchanged=0 skipped_files=1 time=0.36s
2026-LW05: imported=12 skipped_unchanged=0 skipped_files=1 time=0.36s
2026-LW06: imported=12 skipped_unchanged=0 skipped_files=1 time=0.38s
2026-LW07: imported=12 skipped_unchanged=0 skipped_files=1 time=0.37s
2026-LW08: imported=12 skipped_unchanged=0 skipped_files=1 time=0.37s
2026-LW09: imported=12 skipped_unchanged=0 skipped_files=2 time=0.49s
2026-LW10: imported=12 skipped_unchanged=0 skipped_files=1 time=0.50s
2026-LW11: imported=12 skipped_unchanged=0 skipped_files=1 time=0.48s
2026-LW12: imported=12 skipped_unchanged=0 skipped_files=1 time=0.48s
2026-LW13: imported=12 skipped_unchanged=0 skipped_files=1 time=0.48s
2026-LW14: imported=12 skipped_unchanged=0 skipped_files=1 time=0.47s
2026-LW15: imported=12 skipped_unchanged=0 skipped_files=1 time=0.47s
2026-LW16: imported=12 skipped_unchanged=0 skipped_files=1 time=0.48s
2026-LW17: imported=12 skipped_unchanged=0 skipped_files=1 time=0.48s
2026-LW18: imported=12 skipped_unchanged=0 skipped_files=1 time=0.45s
2026-LW19: imported=12 skipped_unchanged=0 skipped_files=1 time=0.49s
2026-LW20: imported=12 skipped_unchanged=0 skipped_files=1 time=0.48s
2026-LW21: imported=12 skipped_unchanged=0 skipped_files=1 time=0.48s
2026-LW22: imported=12 skipped_unchanged=0 skipped_files=2 time=0.49s
2026-LW23: imported=12 skipped_unchanged=0 skipped_files=2 time=0.49s
2026-LW24: imported=12 skipped_unchanged=0 skipped_files=1 time=0.49s
2026-LW25: imported=12 skipped_unchanged=0 skipped_files=1 time=0.50s
2026-LW26: imported=12 skipped_unchanged=0 skipped_files=1 time=0.51s
2026-LW27: imported=12 skipped_unchanged=0 skipped_files=1 time=0.50s
2026-LW28: imported=12 skipped_unchanged=0 skipped_files=1 time=0.52s
2026-LW29: imported=12 skipped_unchanged=0 skipped_files=1 time=0.48s
2026-LW30: imported=12 skipped_unchanged=0 skipped_files=1 time=0.51s
2026-LW31: imported=12 skipped_unchanged=0 skipped_files=1 time=0.53s
2026-LW32: imported=12 skipped_unchanged=0 skipped_files=1 time=0.51s
2026-LW33: imported=12 skipped_unchanged=0 skipped_files=2 time=0.51s
2026-LW34: imported=12 skipped_unchanged=0 skipped_files=1 time=0.50s
2026-LW35: imported=12 skipped_unchanged=0 skipped_files=3 time=0.51s
2026-LW36: imported=12 skipped_unchanged=0 skipped_files=1 time=0.50s
2026-LW37: imported=12 skipped_unchanged=0 skipped_files=1 time=0.51s
2026-LW38: imported=12 skipped_unchanged=0 skipped_files=1 time=0.53s
2026-LW39: imported=12 skipped_unchanged=0 skipped_files=3 time=0.53s
2026-LW40: imported=12 skipped_unchanged=0 skipped_files=1 time=0.52s
2026-LW41: imported=12 skipped_unchanged=0 skipped_files=3 time=0.53s
2026-LW42: imported=12 skipped_unchanged=0 skipped_files=1 time=0.49s
2026-LW43: imported=12 skipped_unchanged=0 skipped_files=1 time=0.52s
2026-LW44: imported=12 skipped_unchanged=0 skipped_files=1 time=0.51s
2026-LW45: imported=12 skipped_unchanged=0 skipped_files=2 time=0.53s
2026-LW46: imported=12 skipped_unchanged=0 skipped_files=3 time=0.52s
2026-LW47: imported=12 skipped_unchanged=0 skipped_files=1 time=0.52s
2026-LW48: imported=12 skipped_unchanged=0 skipped_files=1 time=0.50s
2026-LW49: imported=12 skipped_unchanged=0 skipped_files=2 time=0.52s
2026-LW50: imported=12 skipped_unchanged=0 skipped_files=1 time=0.53s
2026-LW51: imported=12 skipped_unchanged=0 skipped_files=2 time=0.55s
2026-LW52: imported=12 skipped_unchanged=0 skipped_files=1 time=0.52s
2026-LW53: imported=12 skipped_unchanged=0 skipped_files=1 time=0.52s
TOTAL weeks=53 time=25.61s
```

## คำเตือนทั้งหมด
```
Warnings:
  *	Parameter.xlsx	0 rows with invalid ch_id, 3 duplicate ch_id rows (first kept)
  2026-LW01	Cpk_And_DI_LW01.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW02	Cpk_And_DI_LW02.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW03	Cpk_And_DI_LW03.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW04	Cpk_And_DI_LW04.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW05	Cpk_And_DI_LW05.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW06	Cpk_And_DI_LW06.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW07	Cpk_And_DI_LW07.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW07	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW07	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW07	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW08	Cpk_And_DI_LW08.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW08	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW08	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW08	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW09	Cpk_And_DI_LW09.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW09	Cpk_And_DI_LW09_Reconfirm.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW09	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW09	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW09	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW10	Cpk_And_DI_LW10.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW10	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW10	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW10	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW11	Cpk_And_DI_LW11.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW11	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW11	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW11	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW12	Cpk_And_DI_LW12.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW12	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW12	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW12	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW13	Cpk_And_DI_LW13.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW13	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW13	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW13	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW14	Cpk_And_DI_LW14.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW14	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW14	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW14	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW15	Cpk_And_DI_LW15.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW15	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW15	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW15	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW16	Cpk_And_DI_LW16.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW16	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW16	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW16	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW17	Cpk_And_DI_LW17.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW17	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW17	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW17	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW18	Cpk_And_DI_LW18.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW18	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW18	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW18	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW19	Cpk_And_DI_LW19.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW19	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW19	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW19	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW20	Cpk_And_DI_LW20.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW20	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW20	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW20	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW21	Cpk_And_DI_LW21.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW21	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW21	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW21	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW22	Cpk_And_DI_LW22.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW22	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW22	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW22	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW22	~$Cpk_And_DI_LW22.xlsx	file skipped: no (H)/(J)/(N) in file name; could not read: Zip error: invalid Zip archive: Could not find EOCD
  2026-LW23	Cpk_And_DI_LW23.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW23	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW23	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW23	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW23	~$Cpk_And_DI_LW23.xlsx	file skipped: no (H)/(J)/(N) in file name; could not read: Zip error: invalid Zip archive: Could not find EOCD
  2026-LW24	Cpk_And_DI_LW24.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW24	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW24	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW24	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW25	Cpk_And_DI_LW25.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW25	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW25	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW25	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW26	Cpk_And_DI_LW26.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW26	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW26	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW26	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW27	Cpk_And_DI_LW27.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW27	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW27	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW27	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW28	Cpk_And_DI_LW28.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW28	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW28	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW28	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW29	Cpk_And_DI_LW29.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW29	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW29	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW29	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW30	Cpk_And_DI_LW30.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW30	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW30	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW30	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW31	Cpk_And_DI_LW31.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW31	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW31	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW31	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW32	Cpk_And_DI_LW32.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW32	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW32	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW32	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW33	Cpk_And_DI_LW33.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW33	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW33	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW33	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW33	~$Cpk_And_DI_LW33.xlsx	file skipped: no (H)/(J)/(N) in file name; could not read: Zip error: invalid Zip archive: Could not find EOCD
  2026-LW34	Cpk_And_DI_LW34.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW34	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW34	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW34	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW35	Cpk_And_DI_LW35(AutoRecovered).xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW35	Cpk_And_DI_LW35.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW35	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW35	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW35	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW35	~$Cpk_And_DI_LW35.xlsx	file skipped: no (H)/(J)/(N) in file name; could not read: Zip error: invalid Zip archive: Could not find EOCD
  2026-LW36	Cpk_And_DI_LW36.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW36	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW36	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW36	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW37	Cpk_And_DI_LW37.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW37	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW37	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW37	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW38	Cpk_And_DI_LW38.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW38	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW38	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW38	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW39	CPK0_Carsem_PG-FCBGA.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW39	Cpk_And_DI_LW39.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW39	GAGE _Carsem_PG-FCBGA.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW39	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW39	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW39	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW40	Cpk_And_DI_LW40.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW40	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW40	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW40	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW41	Cpk_And_DI_LW41.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW41	Cpk_And_DI_LW411.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW41	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW41	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW41	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW41	~$Cpk_And_DI_LW41.xlsx	file skipped: no (H)/(J)/(N) in file name; could not read: Zip error: invalid Zip archive: Could not find EOCD
  2026-LW42	Cpk_And_DI_LW42.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW42	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW42	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW42	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW43	Cpk_And_DI_LW43.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW43	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW43	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW43	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW44	Cpk_And_DI_LW44.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW44	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW44	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW44	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW45	Cpk_And_DI_LW45.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW45	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW45	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW45	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW45	Singulation_Fail_DI.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW46	Cpk_And_DI_LW46.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW46	DI_Compare_CY-IFX.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW46	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW46	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW46	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW46	Singulation.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW47	Cpk_And_DI_LW47.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW47	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW47	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW47	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW48	Cpk_And_DI_LW48.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW48	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW48	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW48	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW49	Cpk_And_DI_LW49.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW49	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW49	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW49	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW49	~$Cpk_And_DI_LW49.xlsx	file skipped: no (H)/(J)/(N) in file name; could not read: Zip error: invalid Zip archive: Could not find EOCD
  2026-LW50	Cpk_And_DI_LW50.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW50	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW50	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW50	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW51	Cpk_And_DI_LW51.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW51	EOL.xlsx	file skipped: no (H)/(J)/(N) in file name
  2026-LW51	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW51	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW51	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW52	Cpk_And_DI_LW52.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW52	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW52	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW52	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW53	Cpk_And_DI_LW53.xlsx	file skipped: no (H)/(J)/(N) in file name; first sheet has no ch_id column
  2026-LW53	Pre-Assy(H).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW53	Pre-Assy(J).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
  2026-LW53	Pre-Assy(N).xlsx	process name spelled 'Pre-Assy' (compared as 'pre-assy')
warnings: 210
skipped_unchanged log entries: 0
```
