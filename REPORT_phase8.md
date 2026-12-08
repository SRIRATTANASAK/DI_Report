# REPORT Phase 8 — P8 Layout (Weekly Summary)

- **Repo:** `D:\OpenBot\_Team\tasks\1cebde17-940e-45b9-af2c-d269d325adb2\repo`
- **Build:** `cargo build --release` — exit 0, **0 warnings**, `CpkDiReport.exe` = **10,214,912 B** (9.74 MiB, limit 40 MB)
- **Tests:** `cargo test --quiet` — **4 passed, 0 failed**

## Changes Implemented (per Spec Rev 2 / Appendix C)

### 1. `src/report.rs`
- **C.1 Filter split:** Split `csharp_cat_filter` into:
  - `csharp_summary_cat_filter`: excludes `LASERG`, `TAPE`, `''` (used by Pivots 1–6, KPI, and Trend CTE `s`).
  - `csharp_ooc_cat_filter`: excludes `LASERG`, `CLEAN`, `FlipChip`, `FOLPSM1`, `TAPE`, `''` (used by Pivot 7 OOC and Trend CTE `o`).
- **C.2 d2 / d3 3-band columns:**
  - `5. d2 Status`: `Control Limis too wide`, `Control limits too tight`, `Control Limits OK` (from `[Control Limits Condition]`), `% Pass` kept from `[d2 Status]`.
  - `6. d3 Status`: `Process average Shift Down`, `Process average Shift up`, `Process Average Center` (from `[Process Average Status]`), `% Pass` kept from `[d3 Status]`.
  - Fixed `query_kpis` index for `d2_pass_pct` and `d3_pass_pct` from `5` to `6`.

### 2. `src/gui.rs`
- **C.7 Fixed-slot `refresh_all`:** Replaced `filter_map(.. .ok())` with `Vec<Result<PivotTable, String>>` so a failed pivot never shifts subsequent slots.
- **C.4 Visuals & KPI cards:**
  - 5 KPI cards on top (combined `7-Days %OOC / %Comment` in card 5), 5px coloured left bar, fixed width/height, 2 decimals for `%`.
  - Box title bar `#1E293B` with white bold text + target; column headers `#F1F5F9` with dark text; centred numbers; every `%` cell in every row coloured by its target (`#0B6B2F` / `#B00020`); no `✔`/`✖` in table cells.
- **C.5 / C.6 Layout & TableBuilder:**
  - Width `w` read before outer `ScrollArea`; `two_col = w >= 1200.0`; `ui.columns(2)` per pair `(1|2, 3|4, 5|6)`; Table 7 full width below; no `SidePanel`, no nested vertical `ScrollArea`.
  - `egui_extras::TableBuilder` with `vscroll(false)`, one `push_id` per table, `Column::exact`, Area blanking at render time only, `<Area> Total` (`#EAF1FB`) and `Grand Total` (`#E2E8F0` + thick top line), jump buttons `1..7` working in both columns.

## Verification Gates
- `verify`: **PASS** (`v_selected_dups=0`, `vw_summary_report_cols=69`, `dim_parameters=1479`, `ch_id_2694=1`, `fact_spc_raw=255774`, `integrity_check=ok`, `v_export_summary=21920`, `v_export_kpi_weekly=56`, `v_export_comparison=89722`).
- `pivot` filter-off (2026-LW01): `d2` Grand Total `71 | 51 | 267 | 389 | 69.2%`, `d3` Grand Total `37 | 36 | 316 | 389 | 81.2%` (unchanged % Pass).
- `trend --year 2026 --from LW01 --to LW52`:
  - `LW01`: `389 | 93.32✔ | 99.74✔ | 93.32✔ | 98.97✔ | 69.15✖ | 81.23✖ | 0.641✔ | 99.805✔`
  - `LW52`: `400 | 92.50✔ | 99.25✔ | 95.25✔ | 99.50✔ | 70.25✖ | 78.50✖ | 0.083✔ | 99.962✔`
