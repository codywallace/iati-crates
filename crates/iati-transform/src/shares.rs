// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Divide one transaction among its recipients or sectors exactly once.
//!
//! Joining a transaction to every country or sector it mentions multiplies the
//! money. [`divide`] instead applies one explicit policy and reports what it did:
//!
//! 1. A recipient or sector declared on the transaction takes the whole amount.
//! 2. Otherwise the activity's declarations apply. One declaration, at 100 per cent
//!    or without a percentage, takes the whole amount. Several are applied only when
//!    their percentages total exactly 100, or lie within a tolerance the caller chose.
//! 3. Anything else is left whole and labelled [`Basis::Undeclared`] or
//!    [`Basis::Unresolved`]. Nothing is guessed, split evenly or dropped. That
//!    includes a classification without a code or with a percentage outside 0 to
//!    100, which a lenient reader keeps as the publisher wrote it.
//!
//! The parts of a division always add up to the original amount. Read the publication
//! with extended options, because the default projection omits these classifications.
use crate::Codes;
use crate::TransformError;
use iati_types::{Activity, Allocation, Transaction};
use num_bigint::BigInt;
use rust_decimal::Decimal;

/// The classification to divide by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Dimension {
    /// Recipient countries together with the regions of one vocabulary.
    Recipient,
    /// Sectors of one vocabulary.
    Sector,
}
impl Dimension {
    fn contains(self, a: &Allocation) -> bool {
        match self {
            Dimension::Recipient => {
                matches!(
                    a.dimension.as_str(),
                    "recipient-country" | "recipient-region"
                )
            }
            Dimension::Sector => a.dimension == "sector",
        }
    }
    /// Countries carry no vocabulary and belong to every recipient group.
    fn vocabulary(self, a: &Allocation, codes: Codes) -> Option<&str> {
        if a.dimension == "recipient-country" {
            return None;
        }
        Some(
            a.vocabulary
                .as_deref()
                .map(|v| codes.read(v))
                .filter(|v| !v.is_empty())
                .unwrap_or("1"),
        )
    }
}

/// How one transaction was attributed along a dimension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Basis {
    /// The transaction names its own single recipient or sector.
    Transaction,
    /// The activity names exactly one, at 100 per cent or without a percentage.
    Activity,
    /// Activity percentages total exactly 100.
    ActivityPercentage,
    /// Activity percentages are within the caller's tolerance of 100 and were rescaled.
    ActivityNormalised,
    /// Neither the transaction nor the activity declares the dimension.
    Undeclared,
    /// A declaration exists and cannot be applied without guessing.
    Unresolved,
}
impl Basis {
    pub const ALL: [Basis; 6] = [
        Basis::Transaction,
        Basis::Activity,
        Basis::ActivityPercentage,
        Basis::ActivityNormalised,
        Basis::Undeclared,
        Basis::Unresolved,
    ];
    pub fn as_str(self) -> &'static str {
        match self {
            Basis::Transaction => "transaction",
            Basis::Activity => "activity",
            Basis::ActivityPercentage => "activity-percentage",
            Basis::ActivityNormalised => "activity-normalised",
            Basis::Undeclared => "undeclared",
            Basis::Unresolved => "unresolved",
        }
    }
    /// True when the whole amount carries a code.
    pub fn attributed(self) -> bool {
        !matches!(self, Basis::Undeclared | Basis::Unresolved)
    }
}
impl std::fmt::Display for Basis {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One declaration that receives part of the amount.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part<'a> {
    pub allocation: &'a Allocation,
    /// The published percentage, or 100 for a sole declaration.
    pub percentage: Decimal,
}

/// The attribution of one transaction along one dimension.
#[derive(Clone, Debug, PartialEq)]
pub struct Division<'a> {
    pub basis: Basis,
    /// Why an unresolved amount was left whole.
    pub reason: Option<&'static str>,
    /// Declarations with a positive share, in published order.
    /// Empty when the amount is undeclared or unresolved.
    pub parts: Vec<Part<'a>>,
}

const HUNDRED: Decimal = Decimal::ONE_HUNDRED;
/// A lenient reader keeps a classification that names nothing. It is never applied.
const NO_CODE: &str = "a classification has no code";

/// Distinct vocabularies in preference order: the default vocabulary, then ascending.
fn vocabularies<'a>(
    dimension: Dimension,
    items: &[&'a Allocation],
    codes: Codes,
) -> Vec<Option<&'a str>> {
    let mut found: Vec<&str> = items
        .iter()
        .filter_map(|a| dimension.vocabulary(a, codes))
        .collect();
    found.sort_unstable_by_key(|v| (*v != "1", *v));
    found.dedup();
    if found.is_empty() {
        vec![None]
    } else {
        found.into_iter().map(Some).collect()
    }
}

fn group<'a>(
    dimension: Dimension,
    items: &[&'a Allocation],
    vocabulary: Option<&str>,
    codes: Codes,
) -> Vec<&'a Allocation> {
    items
        .iter()
        .copied()
        .filter(|a| {
            let own = dimension.vocabulary(a, codes);
            own.is_none() || own == vocabulary
        })
        .collect()
}

fn whole(allocation: &Allocation, basis: Basis) -> Division<'_> {
    Division {
        basis,
        reason: None,
        parts: vec![Part {
            allocation,
            percentage: HUNDRED,
        }],
    }
}

fn shares<'a>(
    items: Vec<&'a Allocation>,
    tolerance: Decimal,
) -> Result<Division<'a>, &'static str> {
    if items.iter().any(|a| a.code.trim().is_empty()) {
        return Err(NO_CODE);
    }
    if items.iter().any(|a| {
        a.percentage
            .is_some_and(|p| p < Decimal::ZERO || p > HUNDRED)
    }) {
        return Err("a percentage lies outside 0 to 100");
    }
    let near = |total: Decimal| total > Decimal::ZERO && (total - HUNDRED).abs() <= tolerance;
    if let [only] = items[..] {
        return match only.percentage {
            None => Ok(whole(only, Basis::Activity)),
            Some(p) if p == HUNDRED => Ok(whole(only, Basis::Activity)),
            Some(p) if near(p) => Ok(whole(only, Basis::ActivityNormalised)),
            Some(_) => Err("a single classification is not 100 per cent"),
        };
    }
    let mut total = Decimal::ZERO;
    for a in &items {
        let p = a
            .percentage
            .ok_or("a repeated classification has no percentage")?;
        // Each term is at most 100, so the sum is far inside the decimal range.
        total += p;
    }
    let basis = if total == HUNDRED {
        Basis::ActivityPercentage
    } else if near(total) {
        Basis::ActivityNormalised
    } else {
        return Err("percentages do not total 100");
    };
    Ok(Division {
        basis,
        reason: None,
        // A zero share receives nothing and is not a part.
        parts: items
            .into_iter()
            .filter_map(|allocation| {
                let percentage = allocation.percentage?;
                (percentage > Decimal::ZERO).then_some(Part {
                    allocation,
                    percentage,
                })
            })
            .collect(),
    })
}

/// Attribute one transaction of an activity along a dimension.
///
/// `tolerance` is the largest accepted distance between the percentage total and
/// 100. Zero requires exactly 100, as the standard does. A total inside a positive
/// tolerance is rescaled and labelled [`Basis::ActivityNormalised`].
///
/// ```
/// use iati_transform::shares::{Basis, Dimension, divide};
/// use iati_types::{Activity, Allocation, Decimal, Money, Transaction, TxType};
/// let mut activity = Activity::new("XM-DEMO-1");
/// for (code, percentage) in [("KE", 60), ("TZ", 40)] {
///     activity.details.allocations.push(Allocation {
///         dimension: "recipient-country".into(),
///         code: code.into(),
///         vocabulary: None,
///         percentage: Some(percentage.into()),
///     });
/// }
/// let day = "2024-02-29".parse()?;
/// let payment = Transaction::new(TxType::Disbursement, day, Money::new(Decimal::new(-1001, 2)));
/// let division = divide(Dimension::Recipient, &activity, &payment, Decimal::ZERO);
/// assert_eq!(division.basis, Basis::ActivityPercentage);
/// let parts = division.amounts(payment.value.amount)?;
/// assert_eq!(parts, [Decimal::new(-6006, 3), Decimal::new(-4004, 3)]);
/// assert_eq!(parts.iter().sum::<Decimal>(), payment.value.amount);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn divide<'a>(
    dimension: Dimension,
    activity: &'a Activity,
    transaction: &'a Transaction,
    tolerance: Decimal,
) -> Division<'a> {
    Rules {
        tolerance,
        codes: Codes::AsPublished,
    }
    .divide(dimension, activity, transaction)
}

/// The choices a caller makes before dividing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// The largest accepted distance between a percentage total and 100.
    pub tolerance: Decimal,
    /// How a published vocabulary is read before two are compared. A code is
    /// never compared with another, so only the vocabulary matters here. The
    /// parts still point at the declarations as published.
    pub codes: Codes,
}
impl Rules {
    /// Attribute one transaction of an activity along a dimension. See [`divide`].
    pub fn divide<'a>(
        self,
        dimension: Dimension,
        activity: &'a Activity,
        transaction: &'a Transaction,
    ) -> Division<'a> {
        apply(self, dimension, activity, transaction)
    }
}

fn apply<'a>(
    rules: Rules,
    dimension: Dimension,
    activity: &'a Activity,
    transaction: &'a Transaction,
) -> Division<'a> {
    let Rules { tolerance, codes } = rules;
    let unresolved = |reason| Division {
        basis: Basis::Unresolved,
        reason: Some(reason),
        parts: vec![],
    };
    let own: Vec<_> = transaction
        .details
        .allocations
        .iter()
        .filter(|a| dimension.contains(a))
        .collect();
    if !own.is_empty() {
        // A transaction carries no percentages. More than one code in the
        // preferred vocabulary cannot be divided without guessing.
        let preferred = match dimension {
            Dimension::Recipient => own,
            Dimension::Sector => {
                let first = vocabularies(dimension, &own, codes)[0];
                group(dimension, &own, first, codes)
            }
        };
        return match preferred[..] {
            [only] if only.code.trim().is_empty() => unresolved(NO_CODE),
            [only] => whole(only, Basis::Transaction),
            _ => unresolved("the transaction declares more than one"),
        };
    }
    let declared: Vec<_> = activity
        .details
        .allocations
        .iter()
        .filter(|a| dimension.contains(a))
        .collect();
    if declared.is_empty() {
        return Division {
            basis: Basis::Undeclared,
            reason: None,
            parts: vec![],
        };
    }
    let mut first = None;
    for vocabulary in vocabularies(dimension, &declared, codes) {
        match shares(
            group(dimension, &declared, vocabulary, codes),
            tolerance.abs(),
        ) {
            Ok(division) => return division,
            Err(reason) => {
                first.get_or_insert(reason);
            }
        }
    }
    unresolved(first.unwrap_or("percentages do not total 100"))
}

/// Twelve decimal places, the scale shared with the Arrow and Parquet exports.
const SCALE: u32 = 12;

impl Division<'_> {
    /// Number of rows this division produces: one for each part, or a single
    /// unattributed row.
    pub fn len(&self) -> usize {
        self.parts.len().max(1)
    }
    /// A division always has at least one row.
    pub fn is_empty(&self) -> bool {
        false
    }
    /// Divide integer units among the parts. Each part is truncated towards zero
    /// and the exact remainder goes to the last part, so the result always adds up
    /// to `units`. An unattributed amount is returned whole.
    pub fn units(&self, units: i128) -> Vec<i128> {
        if self.parts.len() < 2 {
            return vec![units];
        }
        self.narrow(units).unwrap_or_else(|| self.wide(units))
    }
    /// The division in 128-bit integers, or `None` when a product would not fit.
    /// Percentages are brought to their own largest scale first. The quotient is
    /// the same rational number as in [`Self::wide`], so truncation agrees.
    fn narrow(&self, units: i128) -> Option<Vec<i128>> {
        let scale = self.parts.iter().map(|p| p.percentage.scale()).max()?;
        let weight = |p: &Part<'_>| {
            let lift = 10i128.checked_pow(scale - p.percentage.scale())?;
            p.percentage.mantissa().checked_mul(lift)
        };
        let mut total = 0i128;
        for part in &self.parts {
            total = total.checked_add(weight(part)?)?;
        }
        if total <= 0 {
            return None;
        }
        let last = self.parts.len() - 1;
        let mut remaining = units;
        let mut out = Vec::with_capacity(self.parts.len());
        for (i, p) in self.parts.iter().enumerate() {
            let part = if i == last {
                remaining
            } else {
                units.checked_mul(weight(p)?)? / total
            };
            remaining -= part;
            out.push(part);
        }
        Some(out)
    }
    /// The same division without a size limit, for amounts and percentages whose
    /// product exceeds 128 bits.
    fn wide(&self, units: i128) -> Vec<i128> {
        let wide = |p: &Part<'_>| {
            BigInt::from(p.percentage.mantissa())
                * BigInt::from(10u8).pow(28 - p.percentage.scale())
        };
        let total: BigInt = self.parts.iter().map(wide).sum();
        let nothing = total == BigInt::from(0u8);
        let last = self.parts.len() - 1;
        let mut remaining = units;
        self.parts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let part = if i == last {
                    remaining
                } else if nothing {
                    // Parts built by hand with no weight at all: keep the amount whole.
                    0
                } else {
                    // No part exceeds the whole, so narrowing cannot fail.
                    i128::try_from(BigInt::from(units) * wide(p) / &total).unwrap_or(0)
                };
                remaining -= part;
                part
            })
            .collect()
    }
    /// Divide an amount at twelve decimal places. An amount with more places, or
    /// outside 38 digits at that scale, is refused rather than rounded.
    pub fn amounts(&self, amount: Decimal) -> Result<Vec<Decimal>, TransformError> {
        let n = amount.normalize();
        let units = (n.scale() <= SCALE)
            .then(|| n.mantissa().checked_mul(10i128.pow(SCALE - n.scale())))
            .flatten()
            .filter(|u| u.unsigned_abs() < 10u128.pow(38))
            .ok_or(TransformError::Overflow)?;
        self.units(units)
            .into_iter()
            .map(|mut part| {
                // Drop trailing zeros first. A large whole amount fits the
                // decimal type only at a smaller scale.
                let mut scale = SCALE;
                while scale > 0 && part % 10 == 0 {
                    part /= 10;
                    scale -= 1;
                }
                Decimal::try_from_i128_with_scale(part, scale).map_err(|_| TransformError::Overflow)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn division<'a>(items: &'a [Allocation], shares: &[Decimal]) -> Division<'a> {
        Division {
            basis: Basis::Activity,
            reason: None,
            parts: items
                .iter()
                .zip(shares)
                .map(|(allocation, percentage)| Part {
                    allocation,
                    percentage: *percentage,
                })
                .collect(),
        }
    }
    fn items(n: usize) -> Vec<Allocation> {
        (0..n)
            .map(|i| Allocation {
                dimension: "recipient-country".into(),
                code: format!("C{i}"),
                vocabulary: None,
                percentage: None,
            })
            .collect()
    }
    /// A small fixed generator, so the cases are the same on every run.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 11
        }
    }

    #[test]
    fn the_128_bit_division_matches_the_unbounded_one() {
        let mut random = Lcg(7);
        let (mut narrow, mut fallback) = (0, 0);
        for case in 0..20_000 {
            let n = 2 + (random.next() % 5) as usize;
            let allocations = items(n);
            let shares: Vec<Decimal> = (0..n)
                .map(|_| {
                    let scale = (random.next() % 7) as u32;
                    Decimal::new(1 + (random.next() % 1_000_000) as i64, scale)
                })
                .collect();
            let division = division(&allocations, &shares);
            // From single units to the 38-digit limit, both signs.
            let digits = (random.next() % 38) as u32;
            let raw = ((random.next() as i128) << 73)
                ^ ((random.next() as i128) << 22)
                ^ random.next() as i128;
            let size = raw % 10i128.pow(digits + 1);
            let units = if case % 2 == 0 { size } else { -size };
            let wide = division.wide(units);
            assert_eq!(wide.iter().sum::<i128>(), units, "parts add up");
            match division.narrow(units) {
                Some(parts) => {
                    assert_eq!(parts, wide, "{units} over {shares:?}");
                    narrow += 1;
                }
                None => fallback += 1,
            }
            assert_eq!(division.units(units), wide);
        }
        // Ordinary amounts stay in 128 bits. Only the largest need the fallback.
        assert!(
            narrow > 15_000 && fallback > 100,
            "{narrow} narrow, {fallback} fallback"
        );
    }

    #[test]
    fn published_percentages_divide_as_before() {
        let allocations = items(3);
        let shares = ["33.33", "33.33", "33.34"].map(|p| p.parse().unwrap());
        let division = division(&allocations, &shares);
        // 100.00 at twelve places. The remainder of the truncation goes to the last part.
        let units = 100 * 10i128.pow(12);
        assert_eq!(
            division.units(units),
            [33_330_000_000_000, 33_330_000_000_000, 33_340_000_000_000]
        );
        assert_eq!(
            division.units(-1),
            [0, 0, -1],
            "a part is truncated towards zero"
        );
        // A product beyond 128 bits takes the unbounded path and still adds up.
        let huge = 10i128.pow(38) - 1;
        assert_eq!(division.narrow(huge), None);
        assert_eq!(division.units(huge).iter().sum::<i128>(), huge);
        // Different scales are brought together before dividing.
        let mixed = ["60", "39.5", "0.5"].map(|p| p.parse().unwrap());
        let division = super::tests::division(&allocations, &mixed);
        assert_eq!(division.units(1_000), [600, 395, 5]);
    }

    #[test]
    fn parts_without_weight_leave_the_amount_whole() {
        let allocations = items(2);
        let division = division(&allocations, &[Decimal::ZERO, Decimal::ZERO]);
        assert_eq!(division.units(250), [0, 250]);
    }
}
