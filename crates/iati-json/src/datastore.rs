// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Financial fields from the nested `iati_json` value. The API transport
//! (authentication, response headers and paging) is outside this adapter.
use super::{Error, Limits, Result, Tx, V1, Value};
use iati_types::{Activity, CurrencyCode};
use serde::Deserialize;

// A flattened map forces Serde to deserialize a named map, including for
// a one-field child. Ignore unrelated extensions, never competing flat fields.
fn extensions<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<(), D::Error> {
    let extra = std::collections::BTreeMap::<String, serde::de::IgnoredAny>::deserialize(d)?;
    if extra
        .keys()
        .any(|k| k.starts_with("transaction") || k == "datasets")
    {
        return Err(serde::de::Error::custom("ambiguous financial fields"));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    #[serde(default, rename = "@version", deserialize_with = "version")]
    version: Option<String>,
    #[serde(rename = "@generated-datetime")]
    _generated: Option<String>,
    #[serde(rename = "iati-activity")]
    activities: Vec<Item>,
}
#[derive(Deserialize)]
struct Item {
    #[serde(rename = "iati-identifier")]
    id: [Text; 1],
    #[serde(rename = "@default-currency")]
    default: Option<CurrencyCode>,
    #[serde(default)]
    transaction: Vec<Entry>,

    #[serde(flatten, deserialize_with = "extensions")]
    _extensions: (),
}
#[derive(Deserialize)]
struct Text {
    #[serde(rename = "text()")]
    text: String,
    #[serde(flatten, deserialize_with = "extensions")]
    _extensions: (),
}
#[derive(Deserialize)]
struct Code {
    #[serde(rename = "@code")]
    code: String,
    #[serde(flatten, deserialize_with = "extensions")]
    _extensions: (),
}
#[derive(Deserialize)]
struct Date {
    #[serde(rename = "@iso-date")]
    day: String,
    #[serde(flatten, deserialize_with = "extensions")]
    _extensions: (),
}
#[derive(Deserialize)]
struct Money {
    #[serde(rename = "@currency")]
    currency: Option<CurrencyCode>,
    #[serde(rename = "@value-date")]
    date: Option<String>,
    #[serde(rename = "text()")]
    amount: String,
    #[serde(flatten, deserialize_with = "extensions")]
    _extensions: (),
}
#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "transaction-date")]
    date: [Date; 1],
    #[serde(rename = "transaction-type")]
    kind: [Code; 1],
    #[serde(rename = "@ref")]
    reference: Option<String>,
    value: [Money; 1],
    #[serde(flatten, deserialize_with = "extensions")]
    _extensions: (),
}
fn version<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<String>, D::Error> {
    let v = String::deserialize(d)?;
    if v.trim().is_empty() {
        return Err(serde::de::Error::custom("empty version"));
    }
    Ok(Some(v))
}

// The hosted envelope also carries legacy records. Validate the nested shape
// before handing anything to a callback, without applying financial eligibility.
pub(super) fn identity(input: &str) -> Result<(String, Option<String>)> {
    let mut d = serde_json::Deserializer::from_str(input);
    let p: Payload = super::de::object(&mut d)?;
    d.end()?;
    let [item]: [Item; 1] = p
        .activities
        .try_into()
        .map_err(|_| Error::Invalid("expected one activity"))?;
    let [id] = item.id;
    Ok((id.text, p.version))
}
/// Decode an explicitly selected nested value. Unrelated nonfinancial fields
/// are outside the projection. Never reconstruct transactions from flat arrays.
pub fn projected(input: &str) -> Result<Vec<Activity>> {
    let mut d = serde_json::Deserializer::from_str(input);
    let p: Payload = super::de::object(&mut d)?;
    d.end()?;
    if p.version.as_deref().is_some_and(|v| v != "2.03") {
        return Err(Error::Invalid("unsupported activity version"));
    }
    if p.activities.is_empty() {
        return Err(Error::Invalid("empty structured activity payload"));
    }
    p.activities
        .into_iter()
        .map(|a| {
            let [id] = a.id;
            let transactions = a
                .transaction
                .into_iter()
                .map(|t| {
                    let [v] = t.value;
                    let [date] = t.date;
                    let [kind] = t.kind;
                    Tx {
                        reference: t.reference,
                        date: date.day,
                        type_code: kind.code,
                        value: Value {
                            amount: v.amount,
                            currency: v.currency,
                            value_date: v.date,
                        },
                    }
                })
                .collect();
            V1 {
                iati_identifier: id.text,
                default_currency: a.default,
                transactions,
            }
            .build(Limits::default().max_transactions)
        })
        .collect()
}
