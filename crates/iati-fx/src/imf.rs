// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Narrow SDMX 3.0 ER importer. Time bounds and historical mappings are explicit.
mod wire;
use crate::{Direction, FxError as E, Observation, Snapshot, YearMonth};
use iati_types::CurrencyCode;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd)]
pub struct Mapping {
    pub area: String,
    pub currency: CurrencyCode,
    pub start: YearMonth,
    pub end: YearMonth,
}

fn invalid(s: &str) -> E {
    E::Invalid(s.into())
}
fn string(v: &Value) -> Result<&str, E> {
    v.as_str().ok_or_else(|| invalid("expected string"))
}
fn month(p: &str) -> Result<YearMonth, E> {
    let (a, b) = p.split_once("-M").ok_or_else(|| invalid("period"))?;
    if a.len() != 4 || b.len() != 2 || !a.bytes().chain(b.bytes()).all(|n| n.is_ascii_digit()) {
        return Err(invalid("period"));
    }
    YearMonth::new(
        a.parse().map_err(|_| invalid("year"))?,
        b.parse().map_err(|_| invalid("month"))?,
    )
}
fn label(p: YearMonth) -> String {
    format!("{:04}-M{:02}", p.year, p.month)
}
fn expected(maps: &[Mapping]) -> Result<BTreeMap<(&str, YearMonth), &CurrencyCode>, E> {
    let mut want = BTreeMap::new();
    let mut keys = BTreeSet::new();
    for m in maps {
        m.currency.validate()?;
        if m.currency.as_str() == "USD"
            || m.area.is_empty()
            || !m
                .area
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            || m.start > m.end
            || m.end.year.checked_sub(m.start.year).is_none_or(|n| n > 200)
        {
            return Err(invalid("mapping range or area"));
        }
        for p in [m.start, m.end] {
            YearMonth::new(p.year, p.month)?;
        }
        for year in m.start.year..=m.end.year {
            for n in 1..=12 {
                let p = YearMonth::new(year, n)?;
                if p >= m.start
                    && p <= m.end
                    && (want.insert((m.area.as_str(), p), &m.currency).is_some()
                        || !keys.insert((&m.currency, p)))
                {
                    return Err(E::Conflict);
                }
            }
        }
    }
    if want.is_empty() {
        return Err(invalid("no series requested"));
    }
    Ok(want)
}
fn attribute<'a>(
    defs: &'a [wire::Attribute],
    attrs: &[Value],
    name: &str,
    offset: usize,
) -> Result<Option<&'a str>, E> {
    let mut matching = defs.iter().enumerate().filter(|(_, d)| d.id == name);
    let (i, def) = matching
        .next()
        .ok_or_else(|| invalid("attribute definition"))?;
    if matching.next().is_some() || attrs.len() != offset + defs.len() {
        return Err(invalid("ambiguous or incomplete SDMX attributes"));
    }
    let value = &attrs[i + offset];
    if value.is_null() {
        return Ok(None);
    }
    let index = value
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| invalid("attribute index"))?;
    let code = def
        .values
        .get(index)
        .ok_or_else(|| invalid("attribute value"))?;
    Ok(Some(&code.id))
}
fn index(key: &str) -> Result<usize, E> {
    if key.len() > 1 && key.starts_with('0') || !key.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid("noncanonical SDMX index"));
    }
    key.parse().map_err(|_| invalid("SDMX index"))
}
fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
/// Decode original string observations. Missing periods and partial responses
/// are fatal. A mapping can change currency at a month boundary.
pub fn decode(bytes: &[u8], maps: &[Mapping], mapping_version: &str) -> Result<Snapshot, E> {
    let mut want = expected(maps)?;
    let message: wire::Message = serde_json::from_slice(bytes)?;
    let [s] = message.data.structures;
    let [ds] = message.data.datasets;
    let flow = s
        .links
        .iter()
        .filter_map(|l| l.urn.as_deref())
        .find(|u| {
            u.starts_with("urn:sdmx:org.sdmx.infomodel.datastructure.Dataflow=IMF.STA:ER(")
                && u.ends_with(')')
        })
        .ok_or_else(|| invalid("IMF ER dataflow"))?;
    if ds.structure != 0 || ds.action != "Replace" || message.errors.is_some() {
        return Err(invalid("incomplete SDMX dataset"));
    }
    let dimensions = &s.dimensions.series;
    let times = &s.dimensions.observation[0];
    if times.id != "TIME_PERIOD"
        || times.position != 4
        || s.measures.observation[0].id != "OBS_VALUE"
        || dimensions.iter().enumerate().any(|(i, d)| i != d.position)
    {
        return Err(invalid("unsupported dimensions or measure"));
    }
    let mut rows = Vec::new();
    let mut observed = BTreeSet::new();
    let mut direction_seen = None;
    for (key, entry) in &ds.series {
        let parts: Vec<_> = key.split(':').collect();
        if parts.len() != dimensions.len() {
            return Err(invalid("series index"));
        }
        let mut values = BTreeMap::new();
        for (dim, ix) in dimensions.iter().zip(parts) {
            let item = dim
                .values
                .get(index(ix)?)
                .ok_or_else(|| invalid("dimension value"))?;
            values.insert(dim.id.as_str(), item.id.as_str());
        }
        let code = |k: &str| {
            values
                .get(k)
                .copied()
                .ok_or_else(|| invalid("dimension ID"))
        };
        let area = code("COUNTRY")?;
        let indicator = code("INDICATOR")?;
        let dir = match indicator {
            "XDC_USD" => Direction::UnitsPerUsd,
            "USD_XDC" => Direction::UsdPerUnit,
            _ => return Err(invalid("quote direction")),
        };
        if direction_seen.replace(dir).is_some_and(|d| d != dir) {
            return Err(invalid("mixed direction"));
        }
        if code("FREQUENCY")? != "M"
            || code("TYPE_OF_TRANSFORMATION")? != "PA_RT"
            || attribute(&s.attributes.series, &entry.attributes, "SCALE", 0)? != Some("0")
        {
            return Err(invalid("frequency, transformation or scale"));
        }
        for (k, v) in &entry.observations {
            let p = times
                .values
                .get(index(k)?)
                .ok_or_else(|| invalid("time index"))?;
            let period = month(&p.value)?;
            if !observed.insert((area, period)) {
                return Err(E::Conflict);
            }
            let Some(currency) = want.remove(&(area, period)) else {
                continue;
            };
            if attribute(&s.attributes.observation, v, "STATUS", 1)?.is_some_and(|s| s != "A") {
                return Err(invalid("unsupported status"));
            }
            rows.push(Observation {
                currency: currency.clone(),
                period,
                series: format!("{area}.{indicator}.PA_RT.M"),
                direction: dir,
                rate: string(&v[0])?.into(),
            });
        }
    }
    if !want.is_empty() {
        return Err(invalid("missing required area or month"));
    }
    Snapshot::new(flow, &digest(bytes), mapping_version, rows)
}
/// Request a bounded group of series once. Store `raw` with the snapshot for replay.
pub struct Capture {
    pub raw: Vec<u8>,
    pub snapshot: Snapshot,
}
pub async fn fetch(maps: &[Mapping], mapping_version: &str) -> Result<Capture, E> {
    if mapping_version.trim().is_empty() {
        return Err(invalid("missing mapping version"));
    }
    let wanted = expected(maps)?;
    let areas = wanted
        .keys()
        .map(|(a, _)| *a)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    if areas.len() > 30 {
        return Err(invalid("split requests into batches of at most 30 areas"));
    }
    let first = maps
        .iter()
        .map(|m| m.start)
        .min()
        .ok_or_else(|| invalid("start"))?;
    let last = maps
        .iter()
        .map(|m| m.end)
        .max()
        .ok_or_else(|| invalid("end"))?;
    let url = format!(
        "https://api.imf.org/external/SDMX/3.0/data/dataflow/IMF.STA/ER/+/{0}.XDC_USD.PA_RT.M?dimensionAtObservation=TIME_PERIOD&c%5BTIME_PERIOD%5D=ge%3A{1}%2Ble%3A{2}",
        areas.join("+"),
        label(first),
        label(last)
    );
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(90))
        .build()?;
    let mut res = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await?
        .error_for_status()?;
    let mut raw = Vec::new();
    while let Some(b) = res.chunk().await? {
        if raw.len() + b.len() > 16 << 20 {
            return Err(invalid("response limit"));
        }
        raw.extend_from_slice(&b);
    }
    let snapshot = decode(&raw, maps, mapping_version)?;
    if snapshot
        .observations()
        .any(|o| o.direction != Direction::UnitsPerUsd)
    {
        return Err(invalid("response direction differs from request"));
    }
    Ok(Capture { raw, snapshot })
}

/// Plan deterministic batches of up to 30 areas. Repeated identical requests
/// coalesce. Conflicting assignments fail before starting any HTTP requests.
pub fn batches(maps: &[Mapping]) -> Result<Vec<Vec<Mapping>>, E> {
    let unique: Vec<_> = maps
        .iter()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    expected(&unique)?;
    let mut plan = Vec::new();
    let mut batch = Vec::new();
    for group in unique
        .chunk_by(|a, b| a.area == b.area)
        .collect::<Vec<_>>()
        .chunks(30)
    {
        for intervals in group {
            batch.extend_from_slice(intervals);
        }
        plan.push(std::mem::take(&mut batch));
    }
    Ok(plan)
}

/// Raw batches in request order plus one combined, replayable snapshot.
pub struct BatchedCapture {
    pub raw: Vec<Vec<u8>>,
    pub snapshot: Snapshot,
}

/// All-or-error acquisition. No partial snapshot escapes a failed batch.
pub async fn fetch_all(maps: &[Mapping], mapping_version: &str) -> Result<BatchedCapture, E> {
    let mut parts = Vec::new();
    for batch in batches(maps)? {
        parts.push(fetch(&batch, mapping_version).await?);
    }
    combine(parts, mapping_version)
}

/// Rebuild a multi-request capture offline from the original ordered bodies.
pub fn replay(
    maps: &[Mapping],
    mapping_version: &str,
    raw: Vec<Vec<u8>>,
) -> Result<BatchedCapture, E> {
    let plan = batches(maps)?;
    if raw.len() != plan.len() {
        return Err(invalid("missing or unexpected batch"));
    }
    let mut parts = Vec::new();
    for (batch, raw) in plan.into_iter().zip(raw) {
        let snapshot = decode(&raw, &batch, mapping_version)?;
        parts.push(Capture { raw, snapshot });
    }
    combine(parts, mapping_version)
}

fn combine(parts: Vec<Capture>, mapping_version: &str) -> Result<BatchedCapture, E> {
    let first = parts.first().ok_or_else(|| invalid("missing batch"))?;
    let provider = first.snapshot.provider();
    let mut revision = String::new();
    for part in &parts {
        if part.snapshot.provider() != provider
            || part
                .snapshot
                .observations()
                .any(|o| o.direction != Direction::UnitsPerUsd)
        {
            return Err(invalid("inconsistent batch provenance or direction"));
        }
        revision.push_str(part.snapshot.revision());
    }
    if parts.len() > 1 {
        revision = digest(revision.as_bytes());
    }
    let snapshot = Snapshot::new(
        provider,
        &revision,
        mapping_version,
        parts
            .iter()
            .flat_map(|p| p.snapshot.observations().cloned()),
    )?;
    Ok(BatchedCapture {
        raw: parts.into_iter().map(|p| p.raw).collect(),
        snapshot,
    })
}
