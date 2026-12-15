// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_codelists::{Version::*, *};
#[test]
fn every_row() {
    for (v, n, rows, m) in [
        (V201, 69, 5640, 81),
        (V202, 70, 5643, 98),
        (V203, 70, 5645, 124),
    ] {
        assert_eq!(mappings(v).len(), m);
        let mut total = 0;
        let mut tables = 0;
        for &list in List::ALL {
            assert_eq!(Some(list), List::named(list.name()));
            if let Some(c) = list.catalog(v) {
                tables += 1;
                assert_eq!(c.name, list.name());
                for e in &c.entries {
                    total += 1;
                    assert_eq!(list.lookup(v, &e.code).unwrap().code, e.code);
                    for (lang, label) in &e.labels {
                        assert!(c.by_label(lang, label).any(|x| x.code == e.code));
                    }
                }
            }
        }
        assert_eq!((tables, total), (n, rows));
        for map in mappings(v) {
            let mut c = Context::new(v, map.path);
            if map.parent {
                c.parent_vocabulary = map.vocabulary
            } else {
                c.vocabulary = map.vocabulary
            }
            assert_eq!(c.list(), Some(map.list), "{}", map.path);
        }
    }
}
#[test]
fn sectors_and_history() {
    let c = Context::new(
        V203,
        "/iati-activities/iati-activity/transaction/sector/@code",
    );
    assert_eq!(c.list(), Some(List::Sector));
    for (v, raw, list) in [
        ("1", "11110", List::Sector),
        ("2", "111", List::SectorCategory),
        ("7", "1", List::UnsdgGoals),
        ("8", "1.1", List::UnsdgTargets),
    ] {
        assert!(matches!(c.with_vocabulary(v).resolve(raw),Resolution::Known(l,_) if l==list));
    }
    assert!(matches!(
        c.with_vocabulary("99").resolve("11110"),
        Resolution::Publisher
    ));
    assert!(matches!(
        c.with_vocabulary("3").resolve("11110"),
        Resolution::External
    ));
    assert!(matches!(
        c.with_vocabulary("7").resolve("11110"),
        Resolution::Unknown(_)
    ));
    assert!(List::Currency.lookup(V203, "BYR").unwrap().historical());
    assert_ne!(
        List::Sector.label(V203, "11110", "fr-CA"),
        List::Sector.label(V203, "11110", "en")
    );
    assert_eq!(
        Code::<vocab::Sector>::new("999-opaque", V202).as_str(),
        "999-opaque"
    );
    assert!(List::BudgetStatus.catalog(V201).is_none());
}

#[test]
fn external_coverage_is_explicit() {
    let mut item = Context::new(V203, "iati-activity/country-budget-items/budget-item/@code");
    item.parent_vocabulary = Some("4");
    assert!(matches!(item.resolve("1844"), Resolution::Publisher));
    item.parent_vocabulary = Some("2");
    assert!(matches!(item.resolve("1844"), Resolution::External));
    assert!(matches!(
        Context::new(V203, "iati-activity/sector/@code")
            .with_vocabulary("4")
            .resolve("1844"),
        Resolution::External
    ));
    struct Local;
    impl ExternalVocabulary for Local {
        fn authoritative(&self, c: Context<'_>) -> bool {
            c.vocabulary_uri == Some("urn:local:2026")
        }
        fn lookup(&self, c: Context<'_>, s: &str) -> Option<ExternalEntry> {
            (self.authoritative(c) && s == "X").then(|| ExternalEntry {
                label: "Local".into(),
                source: "2026".into(),
                status: Status::Active,
            })
        }
    }
    let mut ctx = Context::new(V203, "iati-activity/sector/@code").with_vocabulary("99");
    assert!(matches!(
        ctx.resolve_with("X", &Local),
        Resolution::Publisher
    ));
    ctx.vocabulary_uri = Some("urn:local:2026");
    assert!(matches!(ctx.resolve_with("X",&Local),Resolution::Supplied(e) if e.label=="Local"));
    assert!(matches!(
        ctx.resolve_with("Y", &Local),
        Resolution::AbsentExternal
    ));
    assert_eq!(
        Context::new(V203, "iati-activity/location/location-id/@code")
            .with_vocabulary("A4")
            .list(),
        Some(List::Country)
    );
    assert_eq!(
        Context::new(
            V203,
            "iati-organisation/total-budget/budget-line/value/@currency"
        )
        .list(),
        Some(List::Currency)
    );
    assert_eq!(
        List::FileFormat
            .catalog(V203)
            .unwrap()
            .entries
            .iter()
            .filter(|e| e.code == "application/activemessage")
            .count(),
        2
    );
}
