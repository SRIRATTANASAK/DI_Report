//! Excel (.xlsx) reader helpers using calamine.

use anyhow::{Context, Result};
use calamine::{open_workbook_auto, Data, Reader};
use std::path::Path;

pub fn read_sheet_rows(path: &Path, sheet_name: Option<&str>) -> Result<Vec<Vec<Data>>> {
    let mut wb = open_workbook_auto(path).with_context(|| format!("เปิดไฟล์ Excel ไม่ได้: {}", path.display()))?;
    let name = match sheet_name {
        Some(s) => s.to_string(),
        None => wb
            .sheet_names()
            .first()
            .cloned()
            .context("ไม่พบชีตในไฟล์ Excel")?,
    };
    let range = wb.worksheet_range(&name)?;
    Ok(range.rows().map(|r| r.to_vec()).collect())
}

pub fn cell_str(c: &Data) -> String {
    match c {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Float(f) => {
            if f.fract() == 0.0 {
                format!("{}", *f as i64)
            } else {
                f.to_string()
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => dt.to_string(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("{:?}", e),
    }
}

pub fn cell_opt_f64(c: &Data) -> Option<f64> {
    match c {
        Data::Float(f) => Some(*f),
        Data::Int(i) => Some(*i as f64),
        Data::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

pub fn cell_opt_i64(c: &Data) -> Option<i64> {
    match c {
        Data::Int(i) => Some(*i),
        Data::Float(f) => Some(f.round() as i64),
        Data::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

pub fn cell_i64(c: &Data, default: i64) -> i64 {
    cell_opt_i64(c).unwrap_or(default)
}
