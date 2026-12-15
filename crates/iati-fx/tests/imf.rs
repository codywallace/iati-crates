// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(feature = "imf")]
use iati_fx::{imf::*, *};
const RAW: &[u8] = include_bytes!("data/imf-63.json");
fn mapping() -> Vec<Mapping> {
    [("CHN", "CNY"), ("GBR", "GBP"), ("NGA", "NGN")]
        .map(|(a, c)| Mapping {
            area: a.into(),
            currency: c.into(),
            start: YearMonth::new(2016, 1).unwrap(),
            end: YearMonth::new(2021, 3).unwrap(),
        })
        .into()
}
#[test]
fn replay_filter_and_reject() {
    let mut m = mapping();
    let snap = decode(RAW, &m, "v1").unwrap();
    assert_eq!(snap.len(), 189);
    assert_ne!(snap.digest(), decode(RAW, &m, "v2").unwrap().digest());
    let obs = Snapshot::read(snap.to_bytes().unwrap().as_slice()).unwrap();
    assert_eq!(obs.digest(), snap.digest());
    m[0].start.month = 2;
    assert_eq!(decode(RAW, &m, "v1").unwrap().len(), 188);
    m[0].end.month = 4;
    assert!(decode(RAW, &m, "v1").is_err());
    let s = std::str::from_utf8(RAW).unwrap();
    for bad in [
        s.replace("\"id\":\"0\"", "\"id\":\"4\""),
        s.replace("7\",null,0,null", "7\",null,0,5"),
        s.replace("NGA", "XXX"),
        s.replace("PA_RT", "EP_RT"),
    ] {
        assert!(decode(bad.as_bytes(), &mapping(), "v1").is_err())
    }
    assert!(decode(b"{}", &mapping(), "v1").is_err());
}
#[test]
fn explicit_area_and_transition() {
    let mut m = mapping();
    m[0].area = "G163".into();
    m[0].currency = "EUR".into();
    let mut early = m[0].clone();
    early.end = YearMonth::new(2016, 12).unwrap();
    early.currency = "DEM".into();
    m[0].start = YearMonth::new(2017, 1).unwrap();
    m.push(early);
    // Synthetic series replacement tests mechanics only, not a historical cutover.
    let raw = std::str::from_utf8(RAW)
        .unwrap()
        .replace("CHN", "G163")
        .replace("XDC_USD", "USD_XDC");
    let snapshot = decode(raw.as_bytes(), &m, "synthetic").unwrap();
    assert_eq!(snapshot.len(), 189);
}
#[tokio::test]
#[ignore = "live IMF endpoint"]
async fn live() {
    assert_eq!(fetch(&mapping(), "v1").await.unwrap().snapshot.len(), 189)
}

#[test]
fn duplicate_observations_truncated_attributes_and_unexpected_measures_fail() {
    let raw = std::str::from_utf8(RAW).unwrap();
    let first = r#""0":["7",null,0,null]"#;
    assert!(raw.contains(first));
    for bad in [
        raw.replacen(first, &format!("{first},{first}"), 1),
        raw.replacen(first, r#""0":["1.25"]"#, 1),
        raw.replacen(first, r#""0":[1.25,null,0,null]"#, 1),
        raw.replace("2016-M01", "2016-M1"),
        raw.replace("OBS_VALUE", "OTHER_VALUE"),
        raw.replace("\"keyPosition\":0", "\"keyPosition\":3"),
        raw.replacen("{", r#"{"errors":[{"code":123}],"#, 1),
    ] {
        assert_ne!(raw, bad);
        assert!(decode(bad.as_bytes(), &mapping(), "v1").is_err());
    }
}

#[test]
fn batch_count_tracks_areas_and_revision_is_replayable() {
    let plan = batches(&(0..1000).flat_map(|_| mapping()).collect::<Vec<_>>()).unwrap();
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].len(), 3);
    let mut maps = mapping();
    let original = replay(&maps, "v1", vec![RAW.to_vec()]).unwrap();
    assert_eq!(
        original.snapshot.digest(),
        decode(RAW, &maps, "v1").unwrap().digest()
    );
    assert!(replay(&maps, "v1", vec![]).is_err());
    let mut revision = RAW.to_vec();
    revision.push(b' ');
    assert_ne!(
        original.snapshot.digest(),
        decode(&revision, &maps, "v1").unwrap().digest()
    );
    for n in 0..30 {
        maps.push(Mapping {
            area: format!("X{n}"),
            currency: "EUR".into(),
            start: YearMonth::new(1900 + n, 1).unwrap(),
            end: YearMonth::new(1900 + n, 1).unwrap(),
        });
    }
    assert_eq!(batches(&maps).unwrap().len(), 2);
    assert!(replay(&maps, "v1", vec![RAW.to_vec(), b"{}".to_vec()]).is_err());
    maps.push(Mapping {
        currency: "DKK".into(),
        ..maps[0].clone()
    });
    assert!(batches(&maps).is_err());
}

#[test]
fn march_2024_example_forward_inverse_and_euro_series() {
    let march = YearMonth::new(2024, 3).unwrap();
    for (area, currency, raw, direction, observed) in [
        (
            "DNK",
            "DKK",
            &include_bytes!("data/DNK.XDC_USD.json")[..],
            Direction::UnitsPerUsd,
            "8",
        ),
        (
            "DNK",
            "DKK",
            &include_bytes!("data/DNK.USD_XDC.json")[..],
            Direction::UsdPerUnit,
            "0.125",
        ),
        (
            "G163",
            "EUR",
            &include_bytes!("data/G163.XDC_USD.json")[..],
            Direction::UnitsPerUsd,
            "0.9",
        ),
    ] {
        let map = Mapping {
            area: area.into(),
            currency: currency.into(),
            start: march,
            end: march,
        };
        let rates = decode(raw, &[map], "march-2024").unwrap();
        assert_eq!(rates.len(), 1);
        let quote = rates.observations().next().unwrap();
        assert_eq!(quote.currency.as_str(), currency);
        assert_eq!(quote.direction, direction);
        assert_eq!(quote.rate, observed);
        assert_eq!(quote.period, march);
    }
}
