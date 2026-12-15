// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use iati_types::{CurrencyCode, Decimal, FieldError, NaiveDate};
use thiserror::Error;
#[derive(Debug, Error)]
pub enum FxError {
    #[error(transparent)]
    Field(#[from] FieldError),
    #[error("no monthly rate for {0} on {1}")]
    MissingRate(CurrencyCode, NaiveDate),
    #[error("missing value date")]
    MissingDate,
    #[error("conflicting dates or observations")]
    Conflict,
    #[error("invalid quote or period")]
    InvalidRate,
    #[error("amount outside representable range")]
    Arithmetic,
    #[error("invalid snapshot: {0}")]
    Invalid(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[cfg(feature = "imf")]
    #[error(transparent)]
    Http(#[from] reqwest::Error),
}
pub trait FxProvider {
    /// Convert using the original quote legs when available. Simple multiplier
    /// implementations can keep providing just get_rate.
    fn convert_amount(
        &self,
        amount: Decimal,
        from: &CurrencyCode,
        to: &CurrencyCode,
        date: NaiveDate,
    ) -> Result<Decimal, FxError> {
        let rate = self.get_rate(from, to, date)?;
        if rate <= Decimal::ZERO {
            return Err(FxError::InvalidRate);
        }
        crate::snapshot::as_decimal(crate::snapshot::ratio(amount) * crate::snapshot::ratio(rate))
    }

    fn get_rate(
        &self,
        from: &CurrencyCode,
        to: &CurrencyCode,
        date: NaiveDate,
    ) -> Result<Decimal, FxError>;
}
