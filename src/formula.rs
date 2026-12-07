//! Safe expression evaluator & formula registry (REQ-F01..F05).

use anyhow::{bail, Result};
use rusqlite::{params, Connection};
use std::collections::HashMap;

pub const MAX_EXPR_LEN: usize = 500;
pub const MAX_AST_DEPTH: usize = 32;

/// Allowed variables -> DB column mapping (REQ-F04).
pub const ALLOWED_VARS: &[(&str, &str)] = &[
    ("ucl_current", "current_ucl_mean"),
    ("cl_current", "current_cl_mean"),
    ("lcl_current", "current_lcl_mean"),
    ("ucl_new", "suggest_ucl_mean"),
    ("cl_new", "suggest_cl_mean"),
    ("lcl_new", "suggest_lcl_mean"),
    ("sigma_means", "sigma_means"),
    ("sigma_all", "sigma_all"),
    ("wol", "wol"),
    ("col", "col"),
    ("ilimit", "cypress_ilimit"),
    ("itarget", "cypress_itarget"),
    ("di", "di_legacy"),
    ("cpk", "cpk_jedec"),
    ("cp", "cpk_aiag"),
    ("usl", "usl"),
    ("lsl", "lsl"),
    ("target", "spec_target"),
    ("xbar", "x_bar"),
    ("rbar", "r_bar"),
];

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
    Comma,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

fn tokenize(input: &str) -> Result<Vec<(Tok, usize)>> {
    if input.len() > MAX_EXPR_LEN {
        bail!("นิพจน์ยาวเกิน {} ตัวอักษร (ยาว {} ตัวอักษร)", MAX_EXPR_LEN, input.len());
    }
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let pos = i;
        if b.is_ascii_digit() || b == b'.' {
            let start = i;
            let mut dot = b == b'.';
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || (bytes[i] == b'.' && !dot)) {
                if bytes[i] == b'.' {
                    dot = true;
                }
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                i += 1;
                if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                    i += 1;
                }
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let s = &input[start..i];
            let v: f64 = s.parse().map_err(|_| anyhow::anyhow!("ตัวเลขไม่ถูกต้อง '{}' ที่ตำแหน่ง {}", s, pos))?;
            out.push((Tok::Num(v), pos));
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            out.push((Tok::Ident(input[start..i].to_lowercase()), pos));
            continue;
        }
        let two = if i + 1 < bytes.len() { &input[i..i + 2] } else { "" };
        match two {
            "<=" => { out.push((Tok::Le, pos)); i += 2; continue; }
            ">=" => { out.push((Tok::Ge, pos)); i += 2; continue; }
            "==" => { out.push((Tok::Eq, pos)); i += 2; continue; }
            "!=" => { out.push((Tok::Ne, pos)); i += 2; continue; }
            _ => {}
        }
        let tok = match b {
            b'+' => Tok::Plus,
            b'-' => Tok::Minus,
            b'*' => Tok::Star,
            b'/' => Tok::Slash,
            b'^' => Tok::Caret,
            b'(' => Tok::LParen,
            b')' => Tok::RParen,
            b',' => Tok::Comma,
            b'<' => Tok::Lt,
            b'>' => Tok::Gt,
            _ => bail!("อักขระไม่รู้จัก '{}' ที่ตำแหน่ง {}", b as char, pos),
        };
        out.push((tok, pos));
        i += 1;
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    Var(String),
    Neg(Box<Expr>),
    BinOp(BinOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone, Copy)]
pub enum BinOp {
    Add, Sub, Mul, Div, Pow,
    Lt, Le, Gt, Ge, Eq, Ne,
}

struct Parser {
    toks: Vec<(Tok, usize)>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&(Tok, usize)> {
        self.toks.get(self.pos)
    }

    fn next(&mut self) -> Option<(Tok, usize)> {
        if self.pos < self.toks.len() {
            let t = self.toks[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn parse_cmp(&mut self, depth: usize) -> Result<Expr> {
        if depth > MAX_AST_DEPTH {
            bail!("นิพจน์ซับซ้อนเกิน {} ชั้น", MAX_AST_DEPTH);
        }
        let mut lhs = self.parse_add(depth)?;
        while let Some((tok, _)) = self.peek() {
            let op = match tok {
                Tok::Lt => BinOp::Lt,
                Tok::Le => BinOp::Le,
                Tok::Gt => BinOp::Gt,
                Tok::Ge => BinOp::Ge,
                Tok::Eq => BinOp::Eq,
                Tok::Ne => BinOp::Ne,
                _ => break,
            };
            self.next();
            let rhs = self.parse_add(depth)?;
            lhs = Expr::BinOp(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_add(&mut self, depth: usize) -> Result<Expr> {
        let mut lhs = self.parse_mul(depth)?;
        while let Some((tok, _)) = self.peek() {
            let op = match tok {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => break,
            };
            self.next();
            let rhs = self.parse_mul(depth)?;
            lhs = Expr::BinOp(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self, depth: usize) -> Result<Expr> {
        let mut lhs = self.parse_pow(depth)?;
        while let Some((tok, _)) = self.peek() {
            let op = match tok {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                _ => break,
            };
            self.next();
            let rhs = self.parse_pow(depth)?;
            lhs = Expr::BinOp(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_pow(&mut self, depth: usize) -> Result<Expr> {
        let lhs = self.parse_unary(depth)?;
        if let Some((Tok::Caret, _)) = self.peek() {
            self.next();
            let rhs = self.parse_pow(depth)?;
            return Ok(Expr::BinOp(BinOp::Pow, Box::new(lhs), Box::new(rhs)));
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self, depth: usize) -> Result<Expr> {
        match self.peek() {
            Some((Tok::Minus, _)) => {
                self.next();
                Ok(Expr::Neg(Box::new(self.parse_unary(depth + 1)?)))
            }
            Some((Tok::Plus, _)) => {
                self.next();
                self.parse_unary(depth)
            }
            _ => self.parse_primary(depth),
        }
    }

    fn parse_primary(&mut self, depth: usize) -> Result<Expr> {
        if depth > MAX_AST_DEPTH {
            bail!("นิพจน์ซับซ้อนเกิน {} ชั้น", MAX_AST_DEPTH);
        }
        match self.next() {
            Some((Tok::Num(v), _)) => Ok(Expr::Num(v)),
            Some((Tok::LParen, p)) => {
                let inner = self.parse_cmp(depth + 1)?;
                match self.next() {
                    Some((Tok::RParen, _)) => Ok(inner),
                    _ => bail!("วงเล็บเปิดที่ตำแหน่ง {} ไม่มีวงเล็บปิด", p),
                }
            }
            Some((Tok::Ident(name), p)) => {
                if let Some((Tok::LParen, _)) = self.peek() {
                    self.next();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some((Tok::RParen, _))) {
                        loop {
                            args.push(self.parse_cmp(depth + 1)?);
                            match self.peek() {
                                Some((Tok::Comma, _)) => { self.next(); }
                                Some((Tok::RParen, _)) => break,
                                Some((_, q)) => bail!("คาดหวัง ',' หรือ ')' ที่ตำแหน่ง {}", q),
                                None => bail!("วงเล็บฟังก์ชัน '{}' ที่ตำแหน่ง {} ไม่ปิด", name, p),
                            }
                        }
                    }
                    self.next(); // consume ')'
                    validate_func(&name, args.len(), p)?;
                    Ok(Expr::Call(name, args))
                } else {
                    if !ALLOWED_VARS.iter().any(|(v, _)| *v == name) {
                        bail!("ตัวแปร '{}' ที่ตำแหน่ง {} ไม่อยู่ในรายการที่อนุญาต", name, p);
                    }
                    Ok(Expr::Var(name))
                }
            }
            Some((tok, p)) => bail!("พบสัญลักษณ์ที่ไม่คาดคิด {:?} ที่ตำแหน่ง {}", tok, p),
            None => bail!("นิพจน์ไม่สมบูรณ์ (จบก่อนกำหนด)"),
        }
    }
}

fn validate_func(name: &str, argc: usize, pos: usize) -> Result<()> {
    match (name, argc) {
        ("abs" | "sqrt" | "atan" | "exp" | "ln" | "log", 1) => Ok(()),
        ("min" | "max", 2) => Ok(()),
        ("round", 1 | 2) => Ok(()),
        ("if", 3) => Ok(()),
        ("abs" | "sqrt" | "atan" | "exp" | "ln" | "log" | "min" | "max" | "round" | "if", _) => {
            bail!("ฟังก์ชัน '{}' ที่ตำแหน่ง {} รับจำนวนอาร์กิวเมนต์ไม่ถูกต้อง ({} ตัว)", name, pos, argc)
        }
        _ => bail!("ฟังก์ชัน '{}' ที่ตำแหน่ง {} ไม่รู้จัก", name, pos),
    }
}

pub fn parse_expr(input: &str) -> Result<Expr> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        bail!("นิพจน์ว่างเปล่า");
    }
    let toks = tokenize(trimmed)?;
    let mut p = Parser { toks, pos: 0 };
    let expr = p.parse_cmp(0)?;
    if let Some((tok, pos)) = p.peek() {
        bail!("พบสัญลักษณ์เกินมา {:?} ที่ตำแหน่ง {}", tok, pos);
    }
    Ok(expr)
}

pub fn eval_expr(expr: &Expr, vars: &HashMap<&str, f64>) -> Result<f64> {
    let val = match expr {
        Expr::Num(v) => *v,
        Expr::Var(name) => *vars
            .get(name.as_str())
            .ok_or_else(|| anyhow::anyhow!("ไม่มีค่าตัวแปร '{}'", name))?,
        Expr::Neg(e) => -eval_expr(e, vars)?,
        Expr::BinOp(op, l, r) => {
            let a = eval_expr(l, vars)?;
            let b = eval_expr(r, vars)?;
            match op {
                BinOp::Add => a + b,
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                BinOp::Div => {
                    if b == 0.0 {
                        bail!("หารด้วยศูนย์");
                    }
                    a / b
                }
                BinOp::Pow => a.powf(b),
                BinOp::Lt => if a < b { 1.0 } else { 0.0 },
                BinOp::Le => if a <= b { 1.0 } else { 0.0 },
                BinOp::Gt => if a > b { 1.0 } else { 0.0 },
                BinOp::Ge => if a >= b { 1.0 } else { 0.0 },
                BinOp::Eq => if (a - b).abs() < 1e-12 { 1.0 } else { 0.0 },
                BinOp::Ne => if (a - b).abs() >= 1e-12 { 1.0 } else { 0.0 },
            }
        }
        Expr::Call(name, args) => match name.as_str() {
            "abs" => eval_expr(&args[0], vars)?.abs(),
            "sqrt" => {
                let x = eval_expr(&args[0], vars)?;
                if x < 0.0 {
                    bail!("ไม่สามารถหาค่ารากที่สองของค่าลบ (sqrt({}))", x);
                }
                x.sqrt()
            }
            "atan" => eval_expr(&args[0], vars)?.atan(),
            "exp" => eval_expr(&args[0], vars)?.exp(),
            "ln" | "log" => {
                let x = eval_expr(&args[0], vars)?;
                if x <= 0.0 {
                    bail!("ไม่สามารถหาค่า ln/log ของค่า <= 0 ({})", x);
                }
                x.ln()
            }
            "min" => eval_expr(&args[0], vars)?.min(eval_expr(&args[1], vars)?),
            "max" => eval_expr(&args[0], vars)?.max(eval_expr(&args[1], vars)?),
            "round" => {
                let x = eval_expr(&args[0], vars)?;
                let n = if args.len() == 2 {
                    let nf = eval_expr(&args[1], vars)?;
                    if !nf.is_finite() || nf < 0.0 || nf > 12.0 {
                        bail!("จำนวนทศนิยมใน round() ต้องอยู่ระหว่าง 0..12");
                    }
                    nf.round() as i32
                } else {
                    0
                };
                let factor = 10_f64.powi(n);
                (x * factor).round() / factor
            }
            "if" => {
                let cond = eval_expr(&args[0], vars)?;
                if cond != 0.0 {
                    eval_expr(&args[1], vars)?
                } else {
                    eval_expr(&args[2], vars)?
                }
            }
            _ => bail!("ฟังก์ชัน '{}' ไม่รู้จัก", name),
        },
    };
    if !val.is_finite() {
        bail!("ผลลัพธ์เป็นค่าไม่จำกัด (NaN หรือ Infinity)");
    }
    Ok(val)
}

pub fn seed_system_formulas(conn: &Connection) -> Result<()> {
    let seeds = [
        (
            "Cypress_Ilimit",
            "Cypress",
            "if(wol < 3, max(min((-atan(10 * (3 - wol) - 16) * 0.4) + 0.4, 1), 0), max(min((-atan(2.45 * wol - 16) * 0.6) + 0.155, 1), 0))",
            "Cypress Ilimit formula",
        ),
        (
            "Cypress_Itarget",
            "Cypress",
            "max(min((-atan((col * 1.5) - 2.5) * 0.55) + 0.4, 1), 0)",
            "Cypress Itarget formula",
        ),
        (
            "IFX_Ilimit",
            "IFX",
            "if(wol <= 1, max(-0.38 + 1.38 * wol, 0), max(2 - wol, 0))",
            "IFX Ilimit formula",
        ),
        (
            "IFX_Itarget",
            "IFX",
            "max(1 - 0.357 * col, 0)",
            "IFX Itarget formula",
        ),
        (
            "BKK_Ilimit",
            "BKK",
            "max(min(min(1 / (1 + (1 / 0.7 - 1) * exp(max(min(-4 * (wol - 1.5), 700), -700))), 1 / (1 + (1 / 0.7 - 1) * exp(max(min(2.5 * (wol - 5.5), 700), -700)))), 1), 0)",
            "BKK Ilimit formula",
        ),
        (
            "BKK_Itarget",
            "BKK",
            "if(col / 1.25 > 10, 0, max(min(exp(-ln(1 / 0.7) * ((col / 1.25) ^ 4)), 1), 0))",
            "BKK Itarget formula",
        ),
    ];
    for (name, model, expr, desc) in seeds {
        parse_expr(expr)?;
        conn.execute(
            "INSERT OR IGNORE INTO formula_registry (name, model, expression, description, is_active, version, is_system)
             VALUES (?1, ?2, ?3, ?4, 1, 1, 1)",
            params![name, model, expr, desc],
        )?;
    }
    Ok(())
}

pub fn add_formula(conn: &Connection, name: &str, expr: &str, model: Option<&str>, desc: Option<&str>) -> Result<()> {
    parse_expr(expr)?;
    conn.execute(
        "INSERT INTO formula_registry (name, model, expression, description, is_active, version, is_system)
         VALUES (?1, ?2, ?3, ?4, 1, 1, 0)",
        params![name, model.unwrap_or("Custom"), expr, desc.unwrap_or("")],
    )?;
    Ok(())
}

pub fn set_formula(conn: &mut Connection, name: &str, new_expr: &str) -> Result<()> {
    parse_expr(new_expr)?;
    let tx = conn.transaction()?;
    let (fid, model, old_expr, ver): (i64, Option<String>, String, i64) = tx
        .query_row(
            "SELECT formula_id, model, expression, version FROM formula_registry WHERE name = ?1",
            params![name],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| anyhow::anyhow!("ไม่พบสูตร '{}'", name))?;
    tx.execute(
        "INSERT INTO formula_history (formula_id, name, model, expression, version) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![fid, name, model, old_expr, ver],
    )?;
    tx.execute(
        "UPDATE formula_registry SET expression = ?1, version = version + 1, updated_at = datetime('now', 'localtime') WHERE formula_id = ?2",
        params![new_expr, fid],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn set_formula_active(conn: &Connection, name: &str, active: bool) -> Result<()> {
    let n = conn.execute(
        "UPDATE formula_registry SET is_active = ?1, updated_at = datetime('now', 'localtime') WHERE name = ?2",
        params![if active { 1 } else { 0 }, name],
    )?;
    if n == 0 {
        bail!("ไม่พบสูตร '{}'", name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_vars() -> HashMap<&'static str, f64> {
        HashMap::from([("wol", 2.0), ("col", 1.0), ("ucl_current", 10.0), ("cl_current", 5.0)])
    }

    #[test]
    fn valid_5_cases() {
        let v = sample_vars();
        assert!((eval_expr(&parse_expr("10 * (3 - wol) - 16").unwrap(), &v).unwrap() - (-6.0)).abs() < 1e-9);
        assert!((eval_expr(&parse_expr("max(min(2 - wol, 1), 0)").unwrap(), &v).unwrap() - 0.0).abs() < 1e-9);
        assert!((eval_expr(&parse_expr("if(wol < 3, abs(-5.5), 0)").unwrap(), &v).unwrap() - 5.5).abs() < 1e-9);
        assert!((eval_expr(&parse_expr("round(sqrt(2), 2)").unwrap(), &v).unwrap() - 1.41).abs() < 1e-9);
        assert!((eval_expr(&parse_expr("exp(0) + ln(1) + atan(0)").unwrap(), &v).unwrap() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn invalid_5_cases_plus_nan() {
        let v = sample_vars();
        assert!(parse_expr("(1 + wol").is_err()); // missing paren
        assert!(parse_expr("unknown_var + 1").is_err()); // unknown var
        assert!(eval_expr(&parse_expr("10 / (wol - 2)").unwrap(), &v).is_err()); // div by zero
        assert!(parse_expr("evil_fn(1)").is_err()); // unknown func
        assert!(parse_expr(&"1+".repeat(260)).is_err()); // > 500 chars
        assert!(eval_expr(&parse_expr("sqrt(-1)").unwrap(), &v).is_err()); // sqrt(-1)
        assert!(parse_expr(&format!("{}1{}", "(".repeat(35), ")".repeat(35))).is_err()); // depth > 32
    }
}
