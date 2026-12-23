// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Print one row per record. Useful for checking a local file against another reader.
use iati_xml::{Options, Record};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    for path in std::env::args().skip(1) {
        let opts = Options {
            source: path.clone(),
            strict: true,
            legacy: true,
            extended: std::env::var_os("EXTENDED").is_some(),
            ..Default::default()
        };
        let rows = iati_xml::records(std::io::BufReader::new(std::fs::File::open(&path)?), opts);
        for r in rows {
            match r? {
                Record::Activity(a) => println!("{}", serde_json::to_string(&a)?),
                Record::Organisation(o) => println!("{}", serde_json::to_string(&o)?),
                // Only reported when `Options::recover` is set, which it is not here.
                Record::Omitted(o) => eprintln!("omitted: {}", o.error),
            }
        }
    }
    Ok(())
}
