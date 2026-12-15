// SPDX-License-Identifier: AGPL-3.0-only
use iati_validator::{
    DatastoreRow, Decision, Detail, Error, LookupBudget, Policy, Selector, Session, ValidateQuery,
};
fn main() {
    let raw = include_bytes!("../data/published.json");
    let rows: Vec<DatastoreRow> =
        serde_json::from_slice(include_bytes!("../data/rows.json")).unwrap();
    let mut s = Session::new(
        |_: Selector<'_>, _: Detail| Ok(raw.to_vec()),
        Detail::Full,
        LookupBudget::default(),
    );
    let mut count = 0;
    for row in rows.into_iter().map(Ok::<_, Error>).with_validation(&mut s) {
        let row = row.unwrap();
        assert_eq!(row.file_decision(Policy::NoCritical), Decision::Pass);
        assert_eq!(row.file_decision(Policy::NoErrors), Decision::Fail);
        count += 1;
    }
    assert_eq!(count, 3);
    assert_eq!(s.stats().lookups, 1);
    assert_eq!(s.stats().cache_hits, 2);
    println!("Caller with JSON arbitrary_precision and raw_value passed");
}
