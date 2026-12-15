// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Offline replay of an already verified, trusted BDS archive and its matching inventory.
//! Only aggregate diagnostics are printed. No ZIP entry is extracted.
use iati_schema::{Limits, visit};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{self, BufReader},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
// One digest per distinct nonblank identifier. Never print raw identifiers.
#[derive(Default)]
struct Ids(BTreeSet<[u8; 32]>);
impl std::fmt::Debug for Ids {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.len().fmt(f)
    }
}
#[derive(Debug, Default)]
struct Totals {
    accepted: usize,
    rejected: usize,
    activities: usize,
    organisations: usize,
    transactions: usize,
    budgets: usize,
    plans: usize,
    results: usize,
    org_files: usize,
    distinct_org_ids: Ids,
    blank_org_ids: usize,
    budget_lines: usize,
    expense_lines: usize,
    org_budgets: usize,
    org_expenditure: usize,
    with_errors: usize,
    unchecked: usize,
    errors: usize,
    findings: usize,
    counts: BTreeMap<&'static str, usize>,
}
impl Totals {
    fn merge(&mut self, r: Self) {
        self.accepted += r.accepted;
        self.rejected += r.rejected;
        self.activities += r.activities;
        self.organisations += r.organisations;
        self.transactions += r.transactions;
        self.budgets += r.budgets;
        self.plans += r.plans;
        self.results += r.results;
        self.org_files += r.org_files;
        self.distinct_org_ids.0.extend(r.distinct_org_ids.0);
        self.blank_org_ids += r.blank_org_ids;
        self.budget_lines += r.budget_lines;
        self.expense_lines += r.expense_lines;
        self.org_budgets += r.org_budgets;
        self.org_expenditure += r.org_expenditure;
        self.with_errors += r.with_errors;
        self.unchecked += r.unchecked;
        self.errors += r.errors;
        self.findings += r.findings;
        for (key, count) in r.counts {
            *self.counts.entry(key).or_default() += count;
        }
    }
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let zip = args.next().ok_or("expected local ZIP")?;
    let inventory = args.next().ok_or("expected mirror JSON")?;
    let workers = args.next().unwrap_or("1".into()).parse::<usize>()?;
    if !(1..=8).contains(&workers) {
        return Err("choose 1 to 8 workers".into());
    }
    let manifest: Value = serde_json::from_reader(BufReader::new(File::open(inventory)?))?;
    let mut digest = Sha256::new();
    io::copy(&mut File::open(&zip)?, &mut digest)?;
    if manifest[0]["archive_sha256"] != format!("{:x}", digest.finalize()) {
        return Err("archive mismatch".into());
    }
    let output = args.next();
    #[cfg(feature = "validation")]
    let as_of = args.next().map(|s| s.parse()).transpose()?;
    let mut sources = vec![];
    let mut other = BTreeMap::new();
    for item in manifest[0]["outcomes"]
        .as_array()
        .ok_or("missing outcomes")?
    {
        let status = item["status"].as_str().ok_or("missing status")?;
        let version = item["version"].as_str().unwrap_or("absent");
        if status == "Verified" && matches!(version, "2.01" | "2.02" | "2.03") {
            sources.push((
                version,
                item["member"].as_str().ok_or("missing name")?,
                item["bytes"].as_u64().ok_or("missing size")?,
            ));
        } else {
            *other
                .entry(if status == "Verified" {
                    "outside version selection"
                } else {
                    status
                })
                .or_insert(0usize) += 1;
        }
    }
    sources.sort_by_key(|row| std::cmp::Reverse(row.2));
    let at = AtomicUsize::new(0);
    let worker = || -> Result<_> {
        let mut rows = BTreeMap::new();
        let mut archive = zip::ZipArchive::new(BufReader::new(File::open(&zip)?))?;
        let mut groups = BTreeMap::<&str, Totals>::new();
        let mut errors = BTreeMap::<String, usize>::new();
        while let Some(&(v, member, size)) = sources.get(at.fetch_add(1, Ordering::Relaxed)) {
            let entry = archive.by_name(member)?;
            if entry.size() != size || size > 512 << 20 {
                return Err("inventory member size mismatch".into());
            }
            let mut local = Totals::default();
            let outcome = visit(
                BufReader::with_capacity(65536, entry),
                Limits::default(),
                |_, n| {
                    let Some(r) = n.rule() else { return Ok(()) };
                    #[cfg(feature = "validation")]
                    if as_of.is_some() {
                        let validator = iati_schema::validation::Validator {
                            as_of,
                            limit: 0,
                            external: None,
                        };
                        let report = validator.check(&n);
                        local.errors += report.errors;
                        local.with_errors += usize::from(report.errors > 0);
                        local.unchecked += usize::from(report.unchecked > 0);
                        local.findings += report.omitted;
                        for ((code, msg), count) in report.counts {
                            let k = if code == "unknown" { msg } else { code };
                            *local.counts.entry(k).or_default() += count;
                        }
                    }
                    if r.name == "iati-activity" {
                        local.activities += 1
                    } else {
                        local.organisations += 1;
                        let id = n
                            .child("organisation-identifier")
                            .and_then(|v| v.text())
                            .unwrap_or("")
                            .trim();
                        if id.is_empty() {
                            local.blank_org_ids += 1;
                        } else {
                            local
                                .distinct_org_ids
                                .0
                                .insert(Sha256::digest(id.as_bytes()).into());
                        }
                        for header in n.children().filter(|c| c.rule().is_some()) {
                            local.budget_lines += header.named("budget-line").count();
                            local.expense_lines += header.named("expense-line").count();
                        }
                    }
                    for c in n.children().filter_map(|c| c.rule()) {
                        match c.name {
                            "transaction" => local.transactions += 1,
                            "budget" => local.budgets += 1,
                            "planned-disbursement" => local.plans += 1,
                            "result" => local.results += 1,
                            "total-budget"
                            | "recipient-org-budget"
                            | "recipient-country-budget"
                            | "recipient-region-budget" => local.org_budgets += 1,
                            "total-expenditure" => local.org_expenditure += 1,
                            _ => {}
                        }
                    }
                    Ok(())
                },
            );
            let total = groups.entry(v).or_default();
            if output.is_some() {
                let key = format!("{:x}", Sha256::digest(member.as_bytes()));
                let reason = match &outcome {
                    Ok(_) => "accepted",
                    Err(e) if e.message.contains("limit") => "limit",
                    Err(_) => "rejected",
                };
                if rows.insert(key, (v, reason)).is_some() {
                    return Err("duplicate inventory path".into());
                }
            }
            match outcome {
                Ok(h) => {
                    if h.records != local.activities + local.organisations
                        || iati_schema::Version::parse(v) != Some(h.version)
                    {
                        return Err("inconsistent record count or version".into());
                    }
                    local.org_files = usize::from(h.wrapper == "iati-organisations");
                    local.accepted = 1;
                    total.merge(local);
                }
                Err(e) => {
                    total.rejected += 1;
                    *errors
                        .entry(if e.message.contains("limit") {
                            "limit".into()
                        } else {
                            "other".into()
                        })
                        .or_insert(0) += 1;
                }
            };
        }
        Ok((groups, errors, rows))
    };
    let mut groups = BTreeMap::<&str, Totals>::new();
    let mut errors = BTreeMap::<String, usize>::new();
    let mut all_rows = BTreeMap::new();
    thread::scope(|scope| -> Result<()> {
        let tasks = (0..workers)
            .map(|_| scope.spawn(worker))
            .collect::<Vec<_>>();
        for task in tasks {
            let (part, counts, rows) = task.join().map_err(|_| "worker failed")??;
            all_rows.extend(rows);
            for (v, t) in part {
                groups.entry(v).or_default().merge(t)
            }
            for (reason, count) in counts {
                *errors.entry(reason).or_default() += count
            }
        }
        Ok(())
    })?;
    let mut all = Totals::default();
    for (version, c) in groups {
        println!("{version} {c:?}");
        all.merge(c)
    }
    if all.accepted + all.rejected != sources.len() {
        return Err("incomplete replay".into());
    }
    if let Some(path) = output {
        if all_rows.len() != sources.len() {
            return Err("incomplete outcomes".into());
        }
        let bytes = serde_json::to_vec(&all_rows)?;
        io::Write::write_all(&mut File::create_new(path)?, &bytes)?;
    }
    println!("All {all:?}\nOther {other:?}");
    println!(
        "Files rejected at resource limits {}",
        errors
            .iter()
            .filter(|(s, _)| s.contains("limit"))
            .map(|(_, n)| n)
            .sum::<usize>()
    );
    Ok(())
}
