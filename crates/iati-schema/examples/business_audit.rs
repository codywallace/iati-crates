// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Report distinct business rule IDs for an offline directory of differential cases.
use iati_schema::{
    parse,
    validation::{Layer, Validator},
};
use std::{collections::BTreeSet, fs::File, io::BufReader};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let validator = Validator {
        as_of: Some(args.next().ok_or("as-of day")?.parse()?),
        limit: 100_000,
        ..Default::default()
    };
    for file in args {
        let root = parse(BufReader::new(File::open(&file)?), Default::default())?;
        let r = validator.check(&root);
        if r.omitted != 0 {
            return Err("diagnostics truncated".into());
        }
        let ids = r
            .issues
            .iter()
            .filter(|i| i.layer == Layer::Business)
            .map(|i| i.code)
            .collect::<BTreeSet<_>>();
        println!("{}", serde_json::to_string(&ids)?);
    }
    Ok(())
}
