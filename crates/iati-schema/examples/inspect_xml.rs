// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Stream complete wrappers from stdin. An unsuccessful exit invalidates
//! all previous output. No input data or diagnostic text is echoed.
use iati_schema::{Inspected, Limits, inspect};
use std::io::{self, Write};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    let result = inspect(io::stdin().lock(), Limits::default(), |_, event| {
        let tag = match event {
            Inspected::Record { .. } => b'Y',
            Inspected::Rejected { .. } => b'N',
            Inspected::Extension(_) => return Ok(()),
        };
        out.write_all(&[tag])
            .map_err(|_| iati_schema::Error::new("output failed"))
    })
    .map_err(|_| "fatal input error")?;
    writeln!(out, " {} {}", result.accepted(), result.rejected)?;
    out.flush()?;
    Ok(())
}
