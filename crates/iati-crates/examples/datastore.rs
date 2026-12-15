// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Set the key in the process environment. Never print the request or the response.
use iati_crates::{
    json::{
        full,
        gateway::{Collection, Error, Pager, Record},
    },
    schema::{Version, v203},
};
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let key =
        std::env::var("IATI_DATASTORE_API_KEY").map_err(|_| "missing Datastore credential")?;
    let mut pager = Pager::new(
        &key,
        Collection::Activity,
        "*:*",
        Some("budget_value:[* TO *] AND transaction_value:[* TO *]"),
        1,
    )?;
    if let Some((tx, budgets)) = pager
        .next_page(|page| {
            let mut counts = (0, 0);
            for row in page.rows {
                let Record::Activity { iati_json } = row.record else {
                    return Err(Error::Envelope);
                };
                let tree = full::datastore(&iati_json, Version::V203, Default::default())
                    .map_err(|_| Error::Rejected)?;
                for a in v203::Activities::get(&tree)
                    .ok_or(Error::Rejected)?
                    .iati_activity()
                {
                    counts.0 += a.transaction().count();
                    counts.1 += a.budget().count();
                }
            }
            Ok(counts)
        })
        .await?
    {
        println!("{tx} transactions and {budgets} budgets");
    }
    Ok(())
}
