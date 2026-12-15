// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! A deliberately narrow SDMX JSON projection. Derived structs reject
//! duplicate fields. Series and observations need the same check for dynamic keys.
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, Visitor},
};
use serde_json::Value;
use std::{collections::BTreeMap, fmt, marker::PhantomData};

fn unique<'de, D, T>(d: D) -> Result<BTreeMap<String, T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Entries<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Entries<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("unique series or observation keys")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut result = BTreeMap::new();
            while let Some((k, v)) = map.next_entry()? {
                if result.insert(k, v).is_some() {
                    return Err(A::Error::custom("duplicate SDMX key"));
                }
            }
            Ok(result)
        }
    }
    d.deserialize_map(Entries(PhantomData))
}
#[derive(Deserialize)]
pub struct Message {
    pub data: Data,
    pub errors: Option<Value>,
}
#[derive(Deserialize)]
pub struct Data {
    pub structures: [Structure; 1],
    #[serde(rename = "dataSets")]
    pub datasets: [Dataset; 1],
}
#[derive(Deserialize)]
pub struct Structure {
    pub links: Vec<Link>,
    pub dimensions: Dimensions,
    pub attributes: Attributes,
    pub measures: Measures,
}
#[derive(Deserialize)]
pub struct Link {
    pub urn: Option<String>,
}
#[derive(Deserialize)]
pub struct Measures {
    pub observation: [Code; 1],
}
#[derive(Deserialize)]
pub struct Code {
    pub id: String,
}
#[derive(Deserialize)]
pub struct Time {
    pub value: String,
}
#[derive(Deserialize)]
pub struct Dimension<T> {
    pub id: String,
    #[serde(rename = "keyPosition")]
    pub position: usize,
    pub values: Vec<T>,
}
#[derive(Deserialize)]
pub struct Dimensions {
    pub series: [Dimension<Code>; 4],
    pub observation: [Dimension<Time>; 1],
}
#[derive(Deserialize)]
pub struct Attribute {
    pub id: String,
    #[serde(default)]
    pub values: Vec<Code>,
}
#[derive(Deserialize)]
pub struct Attributes {
    pub series: Vec<Attribute>,
    pub observation: Vec<Attribute>,
}
#[derive(Deserialize)]
pub struct Dataset {
    pub structure: usize,
    pub action: String,
    #[serde(deserialize_with = "unique")]
    pub series: BTreeMap<String, Series>,
}
#[derive(Deserialize)]
pub struct Series {
    pub attributes: Vec<Value>,
    #[serde(deserialize_with = "unique")]
    pub observations: BTreeMap<String, Vec<Value>>,
}
