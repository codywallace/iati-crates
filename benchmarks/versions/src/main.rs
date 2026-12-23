// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! What one version of the libraries makes of each publication in a directory.
//!
//! `versions.sh` compiles this file twice, against a published version and against this
//! checkout, and compares the two listings. It uses only API that both versions have.
//!
//! ```text
//! versions DIR [legacy]
//! ```
//!
//! Each line names a publication and says `refused`, or `read` with the number of
//! activities and transactions and a digest of its strict and its lenient totals by
//! type, year and currency.
use iati::{transform::Totals, xml};
use std::{fs, io::BufReader, io::Write, path::PathBuf};

fn fnv(h: &mut u64, text: &str) {
    for b in text.as_bytes() {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x100000001b3);
    }
}

fn main() {
    let root = std::env::args().nth(1).expect("directory");
    let legacy = std::env::args().nth(2).as_deref() == Some("legacy");
    let mut files: Vec<PathBuf> = Vec::new();
    for publisher in fs::read_dir(&root).unwrap() {
        let publisher = publisher.unwrap().path();
        if !publisher.is_dir() {
            continue;
        }
        for file in fs::read_dir(&publisher).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_some_and(|e| e == "xml") {
                files.push(file);
            }
        }
    }
    files.sort();
    let out = std::io::stdout();
    let mut out = out.lock();
    for file in files {
        let name = file.strip_prefix(&root).unwrap().display().to_string();
        let reader = BufReader::new(fs::File::open(&file).unwrap());
        let options = xml::Options {
            legacy,
            source: name.clone(),
            ..Default::default()
        };
        let mut items = xml::with_options(reader, options);
        let strict = Totals::new().by_transaction_year();
        let lenient = Totals::new().by_transaction_year().collect_issues();
        let mut a = strict.accumulator().unwrap();
        let mut b = lenient.accumulator().unwrap();
        let mut strict_ok = true;
        let mut lenient_ok = true;
        let mut activities = 0u64;
        let mut transactions = 0u64;
        let mut failed = false;
        for item in &mut items {
            match item {
                Ok(activity) => {
                    activities += 1;
                    transactions += activity.transactions.len() as u64;
                    if strict_ok && a.push(&activity).is_err() {
                        strict_ok = false;
                    }
                    if lenient_ok && b.push(&activity).is_err() {
                        lenient_ok = false;
                    }
                }
                Err(_) => {
                    failed = true;
                    break;
                }
            }
        }
        if failed || !items.document().complete {
            writeln!(out, "{name}\trefused").unwrap();
            continue;
        }
        let digest = |report: Option<iati::transform::Report>| match report {
            None => "error".to_string(),
            Some(r) => {
                let mut h = 0xcbf29ce484222325u64;
                let mut rows = 0;
                for row in r.rows() {
                    fnv(
                        &mut h,
                        &format!(
                            "|{:?}|{}|{}|{}",
                            row.period, row.type_code, row.currency, row.amount
                        ),
                    );
                    rows += 1;
                }
                let c = r.coverage();
                format!("{rows}:{h:016x}:{}:{}", c.seen, c.selected)
            }
        };
        let strict = if strict_ok { a.finish().ok() } else { None };
        let lenient = if lenient_ok { b.finish().ok() } else { None };
        writeln!(
            out,
            "{name}\tread\t{activities}\t{transactions}\t{}\t{}",
            digest(strict),
            digest(lenient)
        )
        .unwrap();
    }
}
