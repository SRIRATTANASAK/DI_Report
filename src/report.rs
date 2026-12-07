//! `status` and `verify` output (row counting only).
use anyhow::Result;
use rusqlite::Connection;

pub fn status(db: &Connection) -> Result<()> {
    let min: String = db.query_row("SELECT value FROM settings WHERE key='min_samples'", [], |r| r.get(0))?;
    println!("min_samples = {min} (selected when k(tot) > {min})");
    println!("week\traw_rows\tchannels\tselected\texcluded\tH\tJ\tN\tinvalid_ch_id");
    let mut stmt = db.prepare(
        "WITH r AS (SELECT week_id, COUNT(*) n FROM raw_rows GROUP BY week_id),
              c AS (SELECT week_id, COUNT(*) n FROM (SELECT DISTINCT week_id, ch_id, sub_channel FROM raw_rows) GROUP BY week_id),
              s AS (SELECT week_id, COUNT(*) n, SUM(tier='H') h, SUM(tier='J') j, SUM(tier='N') nn FROM v_selected GROUP BY week_id),
              e AS (SELECT week_id, SUM(reason<>'invalid_ch_id') n, SUM(reason='invalid_ch_id') bad FROM excluded GROUP BY week_id)
         SELECT w.week_id, COALESCE(r.n,0), COALESCE(c.n,0), COALESCE(s.n,0), COALESCE(e.n,0),
                COALESCE(s.h,0), COALESCE(s.j,0), COALESCE(s.nn,0), COALESCE(e.bad,0)
         FROM dim_week w LEFT JOIN r USING(week_id) LEFT JOIN c USING(week_id)
         LEFT JOIN s USING(week_id) LEFT JOIN e USING(week_id) ORDER BY w.week_id",
    )?;
    let mut total = [0i64; 8];
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        print!("{}", r.get::<_, String>(0)?);
        for (i, t) in total.iter_mut().enumerate() {
            let v: i64 = r.get(i + 1)?;
            *t += v;
            print!("\t{v}");
        }
        println!();
    }
    println!("TOTAL\t{}", total.map(|v| v.to_string()).join("\t"));

    println!("\nAliases used:");
    let mut stmt = db.prepare("SELECT substr(key,12), value FROM settings WHERE key LIKE 'alias_used:%'")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        println!("  {} -> {}", r.get::<_, String>(0)?, r.get::<_, String>(1)?);
    }

    println!("\nWarnings:");
    let mut stmt = db.prepare(
        "SELECT DISTINCT week_id, src_file, warning FROM import_log
         WHERE warning IS NOT NULL AND warning<>'skipped_unchanged' ORDER BY week_id, src_file, warning",
    )?;
    let mut rows = stmt.query([])?;
    let mut n = 0;
    while let Some(r) = rows.next()? {
        println!("  {}\t{}\t{}", r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?);
        n += 1;
    }
    println!("warnings: {n}");
    let skipped: i64 =
        db.query_row("SELECT COUNT(*) FROM import_log WHERE warning='skipped_unchanged'", [], |r| r.get(0))?;
    println!("skipped_unchanged log entries: {skipped}");
    Ok(())
}

pub fn verify(db: &Connection) -> Result<bool> {
    const MIN: &str = "(SELECT CAST(value AS REAL) FROM settings WHERE key='min_samples')";
    let checks = [
        ("duplicate selected channel",
         "SELECT COUNT(*) FROM (SELECT 1 FROM v_selected GROUP BY week_id,ch_id,sub_channel HAVING COUNT(*)>1)".to_string()),
        ("selected row not above threshold",
         format!("SELECT COUNT(*) FROM v_selected WHERE k_total IS NULL OR k_total <= {MIN}")),
        ("selected tier although a better tier passes",
         format!("SELECT COUNT(*) FROM v_selected s WHERE EXISTS (SELECT 1 FROM raw_rows r WHERE r.week_id=s.week_id AND r.ch_id=s.ch_id AND r.sub_channel=s.sub_channel AND r.tier_rank<s.tier_rank AND r.k_total > {MIN})")),
        ("week where selected + excluded <> channels",
         "WITH s AS (SELECT week_id, COUNT(*) n FROM v_selected GROUP BY week_id),
               e AS (SELECT week_id, COUNT(*) n FROM excluded WHERE reason<>'invalid_ch_id' GROUP BY week_id),
               c AS (SELECT week_id, COUNT(*) n FROM (SELECT DISTINCT week_id,ch_id,sub_channel FROM raw_rows) GROUP BY week_id)
          SELECT COUNT(*) FROM c LEFT JOIN s USING(week_id) LEFT JOIN e USING(week_id)
          WHERE COALESCE(s.n,0)+COALESCE(e.n,0) <> c.n".to_string()),
    ];
    let mut ok = true;
    for (name, sql) in checks {
        let n: i64 = db.query_row(&sql, [], |r| r.get(0))?;
        println!("{}\t{name}: {n}", if n == 0 { "PASS" } else { "FAIL" });
        ok &= n == 0;
    }
    let integrity: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    println!("{}\tintegrity_check: {integrity}", if integrity == "ok" { "PASS" } else { "FAIL" });
    Ok(ok && integrity == "ok")
}
