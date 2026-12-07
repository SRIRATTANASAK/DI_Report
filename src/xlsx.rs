//! Read-only .xlsx access.
use anyhow::{Context, Result};
use calamine::{Data, Reader, Xlsx};
use sha2::{Digest, Sha256};
use std::io::Cursor;
use std::path::Path;

pub struct Sheet {
    pub headers: Vec<String>,
    /// (Excel row number, cells)
    pub rows: Vec<(u32, Vec<Data>)>,
}

/// The file is loaded into memory so the source is only ever opened for reading.
pub fn load(path: &Path) -> Result<(Vec<u8>, String)> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let sha = hex(&Sha256::digest(&bytes));
    Ok((bytes, sha))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Reads the named sheet, or the first sheet when `name` is None.
pub fn sheet(bytes: &[u8], name: Option<&str>) -> Result<Sheet> {
    let mut wb: Xlsx<_> = Xlsx::new(Cursor::new(bytes))?;
    let name = match name {
        Some(n) => n.to_string(),
        None => wb.sheet_names().first().cloned().context("workbook has no sheet")?,
    };
    let range = wb.worksheet_range(&name).with_context(|| format!("sheet {name}"))?;
    let first_row = range.start().map(|s| s.0).unwrap_or(0);
    let mut it = range.rows().enumerate();
    let headers = match it.next() {
        Some((_, r)) => r.iter().map(|c| text(c).unwrap_or_default().trim().to_string()).collect(),
        None => Vec::new(),
    };
    let rows = it
        .filter(|(_, r)| r.iter().any(|c| text(c).is_some()))
        .map(|(i, r)| (first_row + i as u32 + 1, r.to_vec()))
        .collect();
    Ok(Sheet { headers, rows })
}

/// Cell as text; None when empty.
pub fn text(c: &Data) -> Option<String> {
    let s = match c {
        Data::Empty => return None,
        Data::String(s) => s.clone(),
        Data::DateTime(d) => d.as_f64().to_string(),
        other => other.to_string(),
    };
    (!s.trim().is_empty()).then_some(s)
}

/// Cell as number; None when empty or not numeric.
pub fn number(c: &Data) -> Option<f64> {
    match c {
        Data::Float(f) => Some(*f),
        Data::Int(i) => Some(*i as f64),
        Data::String(s) => s.trim().parse::<f64>().ok(),
        Data::DateTime(d) => Some(d.as_f64()),
        _ => None,
    }
    .filter(|f| f.is_finite())
}

pub fn integer(c: &Data) -> Option<i64> {
    number(c).filter(|f| f.fract() == 0.0).map(|f| f as i64)
}
