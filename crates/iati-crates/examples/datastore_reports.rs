// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Explicit GETs only. Supply a shared gateway key via a secret manager on stdin.
//! Retrieve one bounded page. Print aggregate counts, never raw responses.
use iati_crates::{
    Datastore,
    validator::{Client, Detail, LookupBudget},
};
use std::io::Read;
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut key = String::new();
    std::io::stdin().take(4097).read_to_string(&mut key)?;
    let key = key.trim_end();
    let iati = Datastore::new(key);
    let mut reports = Client::new(key)?.session(Detail::Full, LookupBudget::default());
    let mut pager = iati
        .activities()
        .country("ZM")
        .page_size(4)
        .with_validation(&mut reports)
        .pager()?;
    if let Some(page) = pager.next_page(Ok).await? {
        println!("{:?}", page.coverage);
        for hit in page.rows {
            match hit.validation() {
                Ok(a) => println!(
                    "attribution {:?} identifier summary {:?}",
                    a.attribution(),
                    a.summary()
                ),
                Err(e) => println!("unavailable {e}"),
            }
        }
    }
    println!("{:?}", reports.stats());
    Ok(())
}
