// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use super::*;
use num_bigint::BigInt;

/// A fixed 28-place coefficient allows cancellation even when partial sums
/// or scale alignment would overflow Decimal. Narrow only at the report edge.
#[derive(Default)]
pub(super) struct Native {
    units: BigInt,
    scale: u32,
}
impl Native {
    pub(super) fn add(&mut self, amount: Decimal) {
        self.scale = self.scale.max(amount.scale());
        self.units += BigInt::from(amount.mantissa()) * 10u128.pow(28 - amount.scale());
    }
    fn merge(&mut self, other: Self) {
        self.units += other.units;
        self.scale = self.scale.max(other.scale);
    }
    fn finish(self) -> Result<Decimal> {
        let mut n = self.units / 10u128.pow(28 - self.scale);
        for scale in (0..=self.scale).rev() {
            if let Ok(i) = i128::try_from(&n)
                && let Ok(v) = Decimal::try_from_i128_with_scale(i, scale)
            {
                return Ok(v);
            }
            if &n % 10 != BigInt::ZERO {
                break;
            }
            n /= 10;
        }
        Err(TransformError::Overflow)
    }
}

/// Fold one activity at a time. A strict row error poisons the partial result.
/// Merge partitions in encounter order to preserve sample and repair ordinals.
pub struct Accumulator<'a, 'rates> {
    pub(super) query: &'a Totals<'rates>,
    pub(super) report: Report,
    pub(super) groups: BTreeMap<Key, Native>,
    pub(super) uncovered: BTreeMap<Option<CurrencyCode>, Native>,
    pub(super) failed: bool,
}

impl Accumulator<'_, '_> {
    pub fn push(&mut self, activity: &Activity) -> Result<()> {
        if self.failed {
            return Err(TransformError::Incomplete);
        }
        self.failed = true;
        self.query.append(self, activity)?;
        self.failed = false;
        Ok(())
    }

    pub fn merge(&mut self, other: Self) -> Result<()> {
        if self.failed || other.failed {
            self.failed = true;
            return Err(TransformError::Incomplete);
        }
        let a = &mut self.report;
        let b = other.report;
        if self.query.period != other.query.period
            || self.query.only != other.query.only
            || self.query.limit != other.query.limit
            || self.query.codes != other.query.codes
            || a.valuation_id != b.valuation_id
        {
            self.failed = true;
            return Err(TransformError::InvalidGroup);
        }
        self.failed = true;
        for (key, n) in other.groups {
            self.groups.entry(key).or_default().merge(n);
        }
        for (key, n) in other.uncovered {
            self.uncovered.entry(key).or_default().merge(n);
        }
        #[cfg(feature = "fx")]
        for (key, n) in b.groups {
            a.add_converted(key, n)?;
        }
        for (reason, n) in b.counts {
            *a.counts.entry(reason).or_default() += n;
        }
        for (key, n) in b.tally {
            *a.tally.entry(key).or_default() += n;
        }
        let available = self.query.limit.unwrap_or(0).saturating_sub(a.issues.len());
        a.issues.extend(b.issues.into_iter().take(available));
        a.repaired_rows
            .extend(b.repaired_rows.into_iter().map(|n| n + a.coverage.seen));
        a.padded_codes += b.padded_codes;
        a.coverage.seen += b.coverage.seen;
        a.coverage.selected += b.coverage.selected;
        a.coverage.identity += b.coverage.identity;
        a.coverage.out_of_scope += b.coverage.out_of_scope;
        a.coverage.excluded += b.coverage.excluded;
        a.coverage.unclassifiable += b.coverage.unclassifiable;
        a.coverage.converted += b.coverage.converted;
        a.coverage.repaired += b.coverage.repaired;
        self.failed = false;
        Ok(())
    }

    pub fn finish(mut self) -> Result<Report> {
        if self.failed {
            return Err(TransformError::Incomplete);
        }
        for (key, n) in self.groups {
            self.report.groups.insert(key, Amount::Native(n.finish()?));
        }
        for (key, n) in self.uncovered {
            self.report.uncovered.insert(key, n.finish()?);
        }
        Ok(self.report)
    }
}
