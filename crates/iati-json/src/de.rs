// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Pass the caller's per-activity limit into the sequence decoder. A derived
//! Vec would materialise every transaction before checking the count.
use super::{Activity, Tx};
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeSeed, Error, MapAccess, SeqAccess, Visitor, value::MapAccessDeserializer},
};
use std::fmt;

pub(super) fn object<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Object<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Object<T> {
        type Value = T;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a JSON object")
        }
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }
    d.deserialize_map(Object(std::marker::PhantomData))
}

pub(super) struct ActivitySeed(pub usize);
impl<'de> DeserializeSeed<'de> for ActivitySeed {
    type Value = Activity;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Activity, D::Error> {
        d.deserialize_map(self)
    }
}
impl<'de> Visitor<'de> for ActivitySeed {
    type Value = Activity;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a v1 activity object")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Activity, A::Error> {
        #[derive(Deserialize)]
        #[serde(field_identifier, rename_all = "snake_case")]
        enum Field {
            IatiIdentifier,
            DefaultCurrency,
            Transactions,
        }
        let (mut id, mut default, mut transactions) = (None, None, None);
        while let Some(key) = map.next_key::<Field>()? {
            match key {
                Field::IatiIdentifier if id.is_none() => id = Some(map.next_value::<String>()?),
                Field::DefaultCurrency if default.is_none() => default = Some(map.next_value()?),
                Field::Transactions if transactions.is_none() => {
                    transactions = Some(map.next_value_seed(Transactions(self.0))?)
                }
                _ => return Err(A::Error::custom("duplicate activity field")),
            }
        }
        let id = id.ok_or_else(|| A::Error::missing_field("iati_identifier"))?;
        if id.trim().is_empty() {
            return Err(A::Error::custom("empty identifier"));
        }
        let mut activity = Activity::new(id.trim());
        activity.default_currency = default.flatten();
        activity.transactions = transactions.unwrap_or_default();
        Ok(activity)
    }
}

struct Transactions(usize);
impl<'de> DeserializeSeed<'de> for Transactions {
    type Value = Vec<iati_types::Transaction>;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
        d.deserialize_seq(self)
    }
}
impl<'de> Visitor<'de> for Transactions {
    type Value = Vec<iati_types::Transaction>;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a transaction array")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut out = Vec::new();
        while let Some(tx) = seq.next_element_seed(Next(out.len() < self.0))? {
            out.push(tx.build().map_err(A::Error::custom)?);
        }
        Ok(out)
    }
}
struct Next(bool);
impl<'de> DeserializeSeed<'de> for Next {
    type Value = Tx;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Tx, D::Error> {
        if !self.0 {
            return Err(D::Error::custom("transaction limit"));
        }
        object(d)
    }
}
