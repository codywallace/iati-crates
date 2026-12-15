// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use crate::{FxError, FxProvider};
use chrono::Datelike;
use iati_types::{CurrencyCode, Decimal, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct YearMonth {
    pub year: i32,
    pub month: u32,
}
impl YearMonth {
    pub fn new(year: i32, month: u32) -> Result<Self, FxError> {
        if !(1..=12).contains(&month) || !(1..=9999).contains(&year) {
            return Err(FxError::InvalidRate);
        }
        Ok(Self { year, month })
    }
    pub fn from_date(d: NaiveDate) -> Self {
        Self {
            year: d.year(),
            month: d.month(),
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct FxTable {
    /// Legacy mutable interface. All quotes are validated on lookup.
    pub ncu_per_usd: BTreeMap<(CurrencyCode, YearMonth), Decimal>,
}
impl FxTable {
    pub fn new() -> Self {
        Self::default()
    }
    /// Insert one validated, unambiguous units-per-USD observation.
    pub fn insert(
        &mut self,
        currency: CurrencyCode,
        period: YearMonth,
        rate: Decimal,
    ) -> Result<(), FxError> {
        currency.validate()?;
        YearMonth::new(period.year, period.month)?;
        if rate <= Decimal::ZERO || (currency.as_str() == "USD" && rate != Decimal::ONE) {
            return Err(FxError::InvalidRate);
        }
        let std::collections::btree_map::Entry::Vacant(slot) =
            self.ncu_per_usd.entry((currency, period))
        else {
            return Err(FxError::Conflict);
        };
        slot.insert(rate);
        Ok(())
    }
    fn leg(&self, c: &CurrencyCode, d: NaiveDate) -> Result<Decimal, FxError> {
        if c.as_str() == "USD" {
            return Ok(Decimal::ONE);
        }
        let q = *self
            .ncu_per_usd
            .get(&(c.clone(), YearMonth::from_date(d)))
            .ok_or_else(|| FxError::MissingRate(c.clone(), d))?;
        if q <= Decimal::ZERO {
            return Err(FxError::InvalidRate);
        }
        Ok(q)
    }
}
impl FxProvider for FxTable {
    fn convert_amount(
        &self,
        amount: Decimal,
        from: &CurrencyCode,
        to: &CurrencyCode,
        date: NaiveDate,
    ) -> Result<Decimal, FxError> {
        use crate::snapshot::{as_decimal, ratio};
        from.validate()?;
        to.validate()?;
        YearMonth::new(date.year(), date.month())?;
        if from == to {
            return Ok(amount);
        }
        as_decimal(ratio(amount) * ratio(self.leg(to, date)?) / ratio(self.leg(from, date)?))
    }
    fn get_rate(
        &self,
        s: &CurrencyCode,
        t: &CurrencyCode,
        d: NaiveDate,
    ) -> Result<Decimal, FxError> {
        s.validate()?;
        t.validate()?;
        YearMonth::new(d.year(), d.month())?;
        if s == t {
            return Ok(Decimal::ONE);
        }
        self.leg(t, d)?
            .checked_div(self.leg(s, d)?)
            .filter(|v| v.is_sign_positive() && !v.is_zero())
            .ok_or(FxError::Arithmetic)
    }
}
