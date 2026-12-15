// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Project a saved Existing Report to JSON Lines for local display or analysis.
//! Outputs only the summary unless --messages is explicitly provided.
use iati_validator::{Detail, Evidence, Filter, MAX_BYTES, Severity};
use serde_json::json;
use std::io::{self, Read};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let mut iter = args.iter().map(String::as_str);
    let mut f = Filter {
        include_file: true,
        ..Default::default()
    };
    let mut messages = false;
    while let Some(flag) = iter.next() {
        match flag {
            "--messages" => messages = true,
            "--identifier" => f.identifier = Some(iter.next().ok_or("missing identifier")?),
            "--category" => f.category = Some(iter.next().ok_or("missing category")?),
            "--rule" => f.rule = Some(iter.next().ok_or("missing rule")?),
            "--severity" => {
                f.severity = Some(match iter.next() {
                    Some("critical") => Severity::Critical,
                    Some("error") => Severity::Error,
                    Some("warning") => Severity::Warning,
                    Some("advisory") => Severity::Advisory,
                    Some("unknown") => Severity::Unknown,
                    _ => return Err("invalid severity".into()),
                })
            }
            "--record-only" => f.include_file = false,
            _ => return Err("unknown option".into()),
        }
    }
    if !messages
        && (f.identifier.is_some()
            || f.severity.is_some()
            || f.category.is_some()
            || f.rule.is_some())
    {
        return Err("filters require --messages".into());
    }
    let mut bytes = Vec::new();
    io::stdin()
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    let ev = Evidence::parse(&bytes)?;
    let p = ev.published();
    let report = &p.report;
    let sha: String = ev
        .response_sha256()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    println!(
        "{}",
        json!({"kind":"document","report_sha256":sha,"registry_id":p.registry_id,"registry_hash":p.registry_hash,
        "valid":p.valid,"report_valid":report.valid,"summary":report.summary,"status":format!("{:?}",ev.status()),
        "integrity":format!("{:?}",ev.integrity()),"details_present":report.detail()==Detail::Full,
        "file_type":report.file_type,"iati_version":report.iati_version,"api_version":report.api_version,
        "ruleset":report.ruleset_commit_sha,"codelists":report.codelist_commit_sha})
    );
    if messages {
        for (i, x) in report.findings()?.enumerate().filter(|(_, x)| f.matches(x)) {
            println!(
                "{}",
                json!({"kind":"finding","report_sha256":sha,"ordinal":i+1,"scope":if x.is_file(){"file"}else{"identifier"},
                "identifier":x.identifier,"category":x.category,"issue":x.issue})
            );
        }
    }
    Ok(())
}
