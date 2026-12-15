// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use crate::{FxError, FxProvider};
use iati_types::{Activity, CurrencyCode, Money, NaiveDate};

pub fn resolve_source_currency(m: &Money, default: Option<&CurrencyCode>) -> Option<CurrencyCode> {
    m.effective_currency(default).ok().cloned()
}
/// Legacy multiplier conversion. Prefer `Snapshot::value` for audited calculations.
pub fn convert_money(
    m: &Money,
    default: Option<&CurrencyCode>,
    target: &CurrencyCode,
    explicit: Option<NaiveDate>,
    fx: &impl FxProvider,
) -> Result<Money, FxError> {
    let src = m.effective_currency(default)?;
    target.validate()?;
    if matches!((m.value_date,explicit),(Some(a),Some(b)) if a!=b) {
        return Err(FxError::Conflict);
    }
    let d = m.value_date.or(explicit).ok_or(FxError::MissingDate)?;
    let amount = if src == target {
        m.amount
    } else {
        fx.convert_amount(m.amount, src, target, d)?
    };
    Ok(Money {
        currency: Some(target.clone()),
        amount,
        value_date: Some(d),
    })
}
pub fn convert_activity(
    a: &Activity,
    target: &CurrencyCode,
    fx: &impl FxProvider,
) -> Result<Activity, FxError> {
    target.validate()?;
    let mut b = a.clone();
    for t in &mut b.transactions {
        t.value = convert_money(&t.value, a.default_currency.as_ref(), target, None, fx)?;
        t.currency_hint = None
    }
    for p in &mut b.details.planned {
        if p.value.currency.is_none() {
            p.value.currency = Some(
                p.value
                    .effective_currency(a.default_currency.as_ref())?
                    .clone(),
            );
        }
    }
    b.default_currency = Some(target.clone());
    Ok(b)
}
