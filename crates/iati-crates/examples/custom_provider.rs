// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Implement a business-specific multiplier. Demonstration rate only.
use iati_crates::{
    CurrencyCode, Decimal, NaiveDate,
    fx::{FxError, FxProvider},
};
struct FixedContract {
    day: NaiveDate,
    usd_per_gbp: Decimal,
}
impl FxProvider for FixedContract {
    fn get_rate(
        &self,
        from: &CurrencyCode,
        to: &CurrencyCode,
        date: NaiveDate,
    ) -> Result<Decimal, FxError> {
        from.validate()?;
        to.validate()?;
        if from == to {
            return Ok(Decimal::ONE);
        }
        if from.as_str() == "GBP" && to.as_str() == "USD" && date == self.day {
            return Ok(self.usd_per_gbp);
        }
        Err(FxError::MissingRate(from.clone(), date))
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let day = "2020-01-01".parse()?;
    let contract = FixedContract {
        day,
        usd_per_gbp: Decimal::new(125, 2),
    };
    let value =
        contract.convert_amount(Decimal::from(-100), &"GBP".parse()?, &"USD".parse()?, day)?;
    assert_eq!(value, Decimal::from(-125));
    println!("USD {value}");
    Ok(())
}
