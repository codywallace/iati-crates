// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use crate::{FxError as E, YearMonth};
use iati_types::{CurrencyCode, Decimal, NaiveDate, Transaction, decimal};
use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Read, path::Path};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Direction {
    UnitsPerUsd,
    UsdPerUnit,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Policy {
    #[default]
    ValueDate,
    AllowTransactionDate,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub currency: CurrencyCode,
    pub period: YearMonth,
    pub series: String,
    pub direction: Direction,
    pub rate: String,
}
impl Observation {
    fn fraction(&self) -> Result<BigRational, E> {
        let rate = decimal(&self.rate)?;
        if rate <= Decimal::ZERO {
            return Err(E::InvalidRate);
        }
        let r = ratio(rate);
        Ok(if self.direction == Direction::UnitsPerUsd {
            r
        } else {
            r.recip()
        })
    }
}
pub(crate) fn ratio(d: Decimal) -> BigRational {
    BigRational::new(d.mantissa().into(), BigInt::from(10).pow(d.scale()))
}
fn half_even(n: BigInt, den: &BigInt) -> BigInt {
    let (q, r) = (&n / den, (&n % den).abs() * 2);
    if &r > den || (&r == den && (&q % 2u8) != BigInt::zero()) {
        q + n.signum()
    } else {
        q
    }
}
// Compatibility outputs need a 96-bit coefficient. Round the original
// fraction once at the greatest scale that fits, and never return a spurious zero.
pub(crate) fn as_decimal(v: BigRational) -> Result<Decimal, E> {
    if v.abs() > ratio(Decimal::MAX) {
        return Err(E::Arithmetic);
    }
    for scale in (0..=28).rev() {
        let n = half_even(v.numer() * BigInt::from(10).pow(scale), v.denom());
        if n.is_zero() && !v.is_zero() {
            return Err(E::Arithmetic);
        }
        if let Ok(coefficient) = i128::try_from(n)
            && let Ok(d) = Decimal::try_from_i128_with_scale(coefficient, scale)
        {
            return Ok(d.normalize());
        }
    }
    Err(E::Arithmetic)
}
/// Signed units of 10^-28, summed without a fixed-size coefficient.
#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub struct Units(BigInt);
impl Units {
    fn new(v: BigRational) -> Self {
        Self(half_even(v.numer() * BigInt::from(10).pow(28), v.denom()))
    }
    pub fn add(&mut self, other: &Self) {
        self.0 += &other.0
    }
    pub fn text(&self, places: u32) -> Result<String, E> {
        if places > 28 {
            return Err(E::Arithmetic);
        }
        let n = half_even(self.0.clone(), &BigInt::from(10).pow(28 - places));
        let mut s = format!("{:0width$}", n.abs(), width = places as usize + 1);
        if places > 0 {
            s.insert(s.len() - places as usize, '.')
        }
        if n.is_negative() {
            s.insert(0, '-')
        }
        Ok(s)
    }
    pub fn rounded(&self, places: u32) -> Result<Decimal, E> {
        let text = self.text(places)?;
        decimal(&text).or_else(|_| {
            if places == 0 {
                return Err(E::Arithmetic);
            }
            decimal(text.trim_end_matches('0').trim_end_matches('.')).map_err(|_| E::Arithmetic)
        })
    }
}
#[derive(Debug, Clone)]
pub struct Valuation<'a> {
    pub source: &'a CurrencyCode,
    pub target: &'a CurrencyCode,
    pub native: Decimal,
    pub requested: Option<NaiveDate>,
    pub effective: NaiveDate,
    pub repaired: bool,
    pub from: Option<&'a Observation>,
    pub to: Option<&'a Observation>,
    pub units: Units,
    pub snapshot: &'a str,
    pub policy: Policy,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileV1 {
    format: String,
    provider: String,
    revision: String,
    mapping: String,
    observations: Vec<Observation>,
}
#[derive(Debug, Clone)]
pub struct Snapshot {
    observations: BTreeMap<CurrencyCode, BTreeMap<YearMonth, (Observation, BigRational)>>,
    provider: String,
    revision: String,
    mapping: String,
    digest: String,
}
impl Snapshot {
    pub fn new(
        provider: &str,
        revision: &str,
        mapping: &str,
        rows: impl IntoIterator<Item = Observation>,
    ) -> Result<Self, E> {
        if [provider, revision, mapping]
            .iter()
            .any(|k| k.trim().is_empty())
        {
            return Err(E::Invalid("missing provenance".into()));
        }
        let mut observations = BTreeMap::<_, BTreeMap<_, _>>::new();
        for row in rows {
            row.currency.validate()?;
            YearMonth::new(row.period.year, row.period.month)?;
            if row.series.trim().is_empty() || row.currency.as_str() == "USD" {
                return Err(E::InvalidRate);
            }
            let rate = row.fraction()?;
            if observations
                .entry(row.currency.clone())
                .or_default()
                .insert(row.period, (row, rate))
                .is_some()
            {
                return Err(E::Conflict);
            }
        }
        let mut out = Self {
            provider: provider.into(),
            revision: revision.into(),
            mapping: mapping.into(),
            observations,
            digest: String::new(),
        };
        out.digest = format!("{:x}", Sha256::digest(out.to_bytes()?));
        Ok(out)
    }
    /// Stable valuation identity. A policy change must be visible even if
    /// no row actually required a repair.
    pub fn valuation_id(&self, target: &CurrencyCode, policy: Policy) -> String {
        let policy = match policy {
            Policy::ValueDate => "value-date",
            Policy::AllowTransactionDate => "transaction-date-repair",
        };
        format!(
            "{:x}",
            Sha256::digest(format!(
                "iati-fx/{}/monthly-average/half-even-28/{}/{}/{}",
                env!("CARGO_PKG_VERSION"),
                self.digest,
                target,
                policy
            ))
        )
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
    pub fn provider(&self) -> &str {
        &self.provider
    }
    pub fn revision(&self) -> &str {
        &self.revision
    }
    pub fn mapping(&self) -> &str {
        &self.mapping
    }
    pub fn observations(&self) -> impl Iterator<Item = &Observation> {
        self.observations
            .values()
            .flat_map(|periods| periods.values().map(|(obs, _)| obs))
    }
    pub fn len(&self) -> usize {
        self.observations.values().map(BTreeMap::len).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.observations.is_empty()
    }
    pub fn open(path: impl AsRef<Path>) -> Result<Self, E> {
        Self::read(std::io::BufReader::new(std::fs::File::open(path)?))
    }
    pub fn read(reader: impl Read) -> Result<Self, E> {
        let f: FileV1 = serde_json::from_reader(reader)?;
        if f.format != "iati-fx/monthly-average/v1" {
            return Err(E::Invalid("unsupported precision or format".into()));
        }
        Self::new(&f.provider, &f.revision, &f.mapping, f.observations)
    }
    pub fn to_bytes(&self) -> Result<Vec<u8>, E> {
        #[derive(Serialize)]
        struct Export<'a> {
            format: &'static str,
            provider: &'a str,
            revision: &'a str,
            mapping: &'a str,
            observations: Vec<&'a Observation>,
        }
        Ok(serde_json::to_vec(&Export {
            format: "iati-fx/monthly-average/v1",
            provider: &self.provider,
            revision: &self.revision,
            mapping: &self.mapping,
            observations: self.observations().collect(),
        })?)
    }
    fn leg(
        &self,
        c: &CurrencyCode,
        d: NaiveDate,
    ) -> Result<(BigRational, Option<&Observation>), E> {
        if c.as_str() == "USD" {
            return Ok((BigRational::one(), None));
        }
        let (obs, rate) = self
            .observations
            .get(c)
            .and_then(|periods| periods.get(&YearMonth::from_date(d)))
            .ok_or_else(|| E::MissingRate(c.clone(), d))?;
        Ok((rate.clone(), Some(obs)))
    }
    pub fn value<'a>(
        &'a self,
        t: &'a Transaction,
        default: Option<&'a CurrencyCode>,
        target: &'a CurrencyCode,
        policy: Policy,
    ) -> Result<Valuation<'a>, E> {
        let source = t.value.effective_currency(default)?;
        target.validate()?;
        let requested = t.value.value_date;
        let effective = match (requested, policy) {
            (Some(d), _) => d,
            (None, Policy::AllowTransactionDate) => t.date,
            _ => return Err(E::MissingDate),
        };
        let period = YearMonth::from_date(effective);
        YearMonth::new(period.year, period.month)?;
        let native = t.value.amount;
        let (units, from, to) = if source == target {
            (Units::new(ratio(native)), None, None)
        } else {
            let (s, from) = self.leg(source, effective)?;
            let (r, to) = self.leg(target, effective)?;
            if matches!((from,to), (Some(a), Some(b)) if a.direction != b.direction) {
                return Err(E::Conflict);
            }
            (Units::new(ratio(native) * r / s), from, to)
        };
        Ok(Valuation {
            source,
            target,
            native,
            requested,
            effective,
            repaired: requested.is_none(),
            from,
            to,
            units,
            snapshot: &self.digest,
            policy,
        })
    }
}
