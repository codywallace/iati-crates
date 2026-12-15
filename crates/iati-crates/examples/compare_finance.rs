// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Compare the complete financial projection on every jointly accepted activity file.
use iati_crates::{schema, xml};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, BufReader},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let archive = args.next().ok_or("ZIP")?;
    let input: Value =
        serde_json::from_reader(BufReader::new(File::open(args.next().ok_or("inventory")?)?))?;
    let mut digest = Sha256::new();
    io::copy(&mut File::open(&archive)?, &mut digest)?;
    if input[0]["archive_sha256"] != format!("{:x}", digest.finalize()) {
        return Err("different ZIP".into());
    }
    let open = || zip::ZipArchive::new(BufReader::new(File::open(&archive)?));
    let (mut left, mut right) = (open()?, open()?);
    let opts = xml::Options {
        legacy: true,
        strict: true,
        ..Default::default()
    };
    let mut totals = BTreeMap::<(bool, bool), usize>::new();
    let (mut records, mut tx, mut diffs, mut metadata) = (0usize, 0usize, 0usize, 0usize);
    let mut discrepancies = BTreeMap::new();
    for row in input[0]["outcomes"].as_array().ok_or("no inventory")? {
        if row["status"] != "Verified"
            || row["version"]
                .as_str()
                .and_then(schema::Version::parse)
                .is_none()
        {
            continue;
        }
        let member = row["member"].as_str().ok_or("member")?;
        let key = format!("{:x}", Sha256::digest(member.as_bytes()));
        let prev = &input[1][row["id"].as_str().ok_or("id")?];
        let financial = prev[3].is_null();
        let mut other = xml::with_options(
            BufReader::with_capacity(65536, right.by_name(member)?),
            opts.clone(),
        );
        let mut n = 0;
        let mut count = 0;
        let mut changed = 0;
        let mut fields = 0;
        let status = schema::visit(
            BufReader::with_capacity(65536, left.by_name(member)?),
            schema::Limits::default(),
            |_, root| {
                if root.rule().is_none_or(|r| r.name != "iati-activity") || !financial {
                    return Ok(());
                }
                n += 1;
                match (xml::from_schema(&root), other.next()) {
                    (Ok(a), Some(Ok(b))) => {
                        count += a.transactions.len();
                        if a.iati_identifier != b.iati_identifier
                            || a.default_currency != b.default_currency
                            || a.transactions.len() != b.transactions.len()
                            || a.transactions.iter().zip(&b.transactions).any(|(x, y)| {
                                x.date != y.date
                                    || x.value != y.value
                                    || x.code_text() != y.code_text()
                            })
                        {
                            changed += 1;
                        }
                        if a != b {
                            fields += 1;
                        }
                    }
                    _ => changed += 1,
                }
                Ok(())
            },
        );
        *totals.entry((financial, status.is_ok())).or_default() += 1;
        if financial && status.is_ok() && row["root"] == "iati-activities" {
            if prev[0] != n || prev[1] != count || other.next().is_some() {
                changed += 1;
            }
            records += n;
            tx += count;
            diffs += changed;
            metadata += fields;
            if changed != 0 || fields != 0 {
                println!("difference {key} amounts {changed} all fields {fields}");
            }
        }
        if financial != status.is_ok() {
            let reason = if let Err(e) = status {
                let kind = if e.message.contains("limit") {
                    "limit"
                } else if e.message.starts_with("missing") {
                    "required"
                } else if e.message.starts_with("invalid") {
                    "lexical"
                } else if e.message.starts_with("expected") || e.message.starts_with("unexpected") {
                    "content"
                } else {
                    "XML"
                };
                format!("{kind} {}", e.path)
            } else {
                let s = prev[3].as_str().ok_or("missing rejection reason")?;
                let why = [
                    "currency",
                    "missing code",
                    "transaction type",
                    "decimal",
                    "identifier",
                    "date",
                    "encoding",
                    "name",
                    "limit",
                    "reporting-org",
                    "percentage",
                    "XML",
                ]
                .into_iter()
                .find(|k| s.contains(k))
                .unwrap_or("other financial constraint");
                format!("projection {why}")
            };
            discrepancies.insert(key, reason);
        }
    }
    println!(
        "(financial, structure) {totals:?} records {records} transactions {tx} financial differences {diffs} all-field differences {metadata}"
    );
    if let Some(path) = args.next() {
        serde_json::to_writer_pretty(File::create_new(path)?, &discrepancies)?;
    }
    if diffs != 0 || metadata != 0 {
        return Err("financial differences".into());
    }
    Ok(())
}
