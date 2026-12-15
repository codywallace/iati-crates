// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Offline throughput control. Repeat parent hits from a 1,000-record source.
use iati_validator::*;
use serde_json::json;
use std::time::Instant;

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let hits = std::env::args().nth(1).ok_or("hits")?.parse::<usize>()?;
    if !(1000..=10_000_000).contains(&hits) || !hits.is_multiple_of(1000) {
        return Err("a multiple of 1000 up to ten million is required".into());
    }
    let ids = (0..1000).map(|i| format!("ACT-{i:06}")).collect::<Vec<_>>();
    let meta = ids
        .iter()
        .enumerate()
        .map(|(i, id)| json!({"index":i,"identifier":id,"valid":i>=15}))
        .collect::<Vec<_>>();
    let groups=ids.iter().enumerate().map(|(i,id)|json!({"identifier":id,"errors":[{"category":"demo","errors":[{"id":"demo","severity":if i<15{"critical"}else{"warning"},"message":"check","context":[{"text":"location"}]}]}]})).collect::<Vec<_>>();
    let body = serde_json::to_vec(
        &json!({"registry_id":"source","registry_hash":"revision","document_url":"https://example.org/control","valid":false,
        "report":{"fileType":"iati-activities","iatiVersion":"2.03","valid":false,"summary":{"critical":15,"error":0,"warning":985,"advisory":0},"errors":groups,"iati-activities":meta}}),
    )?;
    for _ in 0..5 {
        let start = Instant::now();
        let src = Source {
            version: Some("2.03"),
            ..Source::activity("source", "revision", None)
        };
        let inv = Inventory::from_complete(src, ids.iter().map(Some))?;
        let mut reports = Session::new(
            |_: Selector<'_>, _: Detail| Ok(body.clone()),
            Detail::Full,
            Default::default(),
        );
        let mut linked = None;
        let mut kept = 0;
        for i in 0..hits {
            let source = Source {
                identifier: Some(&ids[i % 1000]),
                ..src
            };
            let a = reports.assess(source)?;
            if linked.is_none() {
                linked = Some(inv.link(&a)?);
            }
            let check = linked.as_ref().unwrap().for_source(source)?;
            kept +=
                usize::from(check.decide(Scope::Activity, Policy::NoCritical) == Decision::Pass);
        }
        assert_eq!(kept, hits / 1000 * 985);
        let stats = reports.stats();
        assert_eq!((stats.lookups, stats.cache_hits), (1, hits - 1));
        println!(
            "{} {hits} {kept} {}",
            start.elapsed().as_micros(),
            stats.retained_bytes
        )
    }
    Ok(())
}
