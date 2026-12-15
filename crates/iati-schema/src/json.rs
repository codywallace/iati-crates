// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Ordered, versioned full records and the separate structured Datastore dialect.
//! Every node passes through the XML reader's grammar before typed access.
use super::*;
use serde::{
    Serialize,
    de::{DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor},
};
use std::collections::BTreeMap;

const FORMAT: &str = "iati-tree/1";
#[derive(Serialize)]
struct Document<'a> {
    format: &'static str,
    version: &'static str,
    root: &'a Node,
    language: Option<&'a str>,
}
fn document(n: &Node) -> Result<Document<'_>> {
    let r = n
        .rule
        .ok_or_else(|| Error::new("extension has no standalone schema"))?;
    if root_rule(&n.name, &n.attrs, fragment(&n.name, r.version))?.path != r.path {
        return Err(Error::new("not a record root"));
    }
    Ok(Document {
        format: FORMAT,
        version: r.version.as_str(),
        root: n,
        language: n.inherited_language(),
    })
}
fn fragment(name: &Name, v: Version) -> Option<Version> {
    (!matches!(
        name.qualified.as_str(),
        "iati-activities" | "iati-organisations"
    ))
    .then_some(v)
}
pub fn encode(node: &Node) -> Result<String> {
    serialize(&document(node)?)
}
pub fn encode_array(nodes: &[Node]) -> Result<String> {
    serialize(&nodes.iter().map(document).collect::<Result<Vec<_>>>()?)
}
pub fn encode_map<'a>(items: impl IntoIterator<Item = (&'a str, &'a Node)>) -> Result<String> {
    let mut map = BTreeMap::new();
    for (key, n) in items {
        if key.trim().is_empty() || map.insert(key, document(n)?).is_some() {
            return Err(Error::new("empty or duplicate record key"));
        }
    }
    serialize(&map)
}
fn serialize(t: &impl Serialize) -> Result<String> {
    serde_json::to_string(t).map_err(|_| Error::new("serialization"))
}
type Object = BTreeMap<String, Raw>;
enum Raw {
    Text(String),
    Array(Vec<Raw>),
    Object(Object),
    Null,
}
// Charge the intermediate representation during decoding. A small invalid JSON
// object can otherwise allocate an entire B-tree node for each short property
// list, before the schema's element and attribute limits can be checked.
struct Seed<'a>(&'a mut usize);
impl Seed<'_> {
    fn charge<E: serde::de::Error>(&mut self, cost: usize) -> std::result::Result<(), E> {
        if cost > *self.0 {
            *self.0 = 0;
            return Err(E::custom("JSON allocation limit"));
        }
        *self.0 -= cost;
        Ok(())
    }
}
impl<'de> DeserializeSeed<'de> for Seed<'_> {
    type Value = Raw;
    fn deserialize<D: serde::Deserializer<'de>>(
        mut self,
        d: D,
    ) -> std::result::Result<Raw, D::Error> {
        self.charge(size_of::<Raw>())?;
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Seed<'_> {
    type Value = Raw;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a string, null, array or unambiguous object")
    }
    fn visit_unit<E>(self) -> std::result::Result<Raw, E> {
        Ok(Raw::Null)
    }
    fn visit_str<E: serde::de::Error>(mut self, s: &str) -> std::result::Result<Raw, E> {
        self.charge(s.len())?;
        Ok(Raw::Text(s.to_owned()))
    }
    fn visit_map<A: MapAccess<'de>>(mut self, mut a: A) -> std::result::Result<Raw, A::Error> {
        let mut map = Object::new();
        while let Some(k) = a.next_key::<String>()? {
            if map.contains_key(&k) {
                return Err(A::Error::custom("duplicate key"));
            }
            // Estimate a small map's initial allocation plus incremental entries.
            self.charge(if map.is_empty() { 640 } else { 96 })?;
            self.charge(k.len())?;
            map.insert(k, a.next_value_seed(Seed(self.0))?);
        }
        Ok(Raw::Object(map))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> std::result::Result<Raw, A::Error> {
        let mut v = vec![];
        while let Some(x) = a.next_element_seed(Seed(self.0))? {
            v.push(x);
        }
        Ok(Raw::Array(v))
    }
}
fn read(s: &str, l: Limits) -> Result<Raw> {
    if s.len() as u64 > l.record_bytes {
        return Err(Error::new("JSON input byte limit"));
    }
    let mut scratch = l.decoded_bytes.saturating_mul(2);
    let mut decoder = serde_json::Deserializer::from_str(s);
    Seed(&mut scratch)
        .deserialize(&mut decoder)
        .and_then(|value| {
            decoder.end()?;
            Ok(value)
        })
        .map_err(|e| {
            if scratch == 0 {
                return Error::new("JSON allocation limit");
            }
            Error::new(format!(
                "invalid JSON or duplicate key at line {} column {}",
                e.line(),
                e.column()
            ))
        })
}
impl Raw {
    fn object(self) -> Result<Object> {
        if let Self::Object(o) = self {
            Ok(o)
        } else {
            Err(Error::new("expected object"))
        }
    }
    fn array(self) -> Result<Vec<Raw>> {
        if let Self::Array(a) = self {
            Ok(a)
        } else {
            Err(Error::new("expected array"))
        }
    }
    fn string(self) -> Result<String> {
        if let Self::Text(s) = self {
            Ok(s)
        } else {
            Err(Error::new("expected lexical string"))
        }
    }
    fn name(self) -> Result<Name> {
        let mut o = self.object()?;
        let qualified = take(&mut o, "qualified")?.string()?;
        let namespace = match take(&mut o, "namespace")? {
            Self::Null => None,
            v => Some(v.string()?),
        };
        empty(o)?;
        Ok(Name {
            qualified,
            namespace,
        })
    }
}
fn take(o: &mut Object, k: &str) -> Result<Raw> {
    o.remove(k)
        .ok_or_else(|| Error::new(format!("missing {k}")))
}
fn empty(o: Object) -> Result<()> {
    if o.is_empty() {
        Ok(())
    } else {
        Err(Error::new("unexpected property"))
    }
}
fn tree(v: Raw) -> Result<Node> {
    let mut o = v.object()?;
    let name = take(&mut o, "name")?.name()?;
    let attrs = take(&mut o, "attrs")?
        .array()?
        .into_iter()
        .map(|a| {
            let mut x = a.object()?;
            let name = take(&mut x, "name")?.name()?;
            let value = take(&mut x, "value")?.string()?;
            empty(x)?;
            Ok(Attribute { name, value })
        })
        .collect::<Result<Vec<_>>>()?;
    let parts = take(&mut o, "parts")?
        .array()?
        .into_iter()
        .map(|p| match p {
            Raw::Text(s) => Ok(Content::Text(s)),
            other => tree(other).map(Content::Child),
        })
        .collect::<Result<Vec<_>>>()?;
    empty(o)?;
    Ok(Node {
        offset: None,
        inherited_language: None,
        rule: None,
        name,
        attrs,
        parts,
    })
}
fn check_name(n: &Name, attr: bool, scope: &BTreeMap<String, String>) -> Result<()> {
    let key = &n.qualified;
    let prefix = key.split_once(':').map(|p| p.0);
    let uri = n.namespace.as_deref();
    let declaration = attr && (key == "xmlns" || prefix == Some("xmlns"));
    let invalid = if declaration {
        uri != Some(XMLNS)
    } else if prefix == Some("xml") {
        uri != Some(XML)
    } else {
        let binding = scope.get(prefix.unwrap_or(""));
        prefix == Some("xmlns")
            || matches!(uri, Some(XML | XMLNS | ""))
            || prefix.is_some() && uri.is_none()
            || attr && prefix.is_none() && uri.is_some()
            || (!attr || prefix.is_some())
                && binding.is_some_and(|s| Some(s.as_str()).filter(|s| !s.is_empty()) != uri)
    };
    if invalid
        || !lexical::qname(key)
        || uri.is_some_and(|s| s.len() > 4096 || !s.chars().all(lexical::xml_char))
    {
        return Err(Error::new("invalid expanded name"));
    }
    Ok(())
}
fn validate(
    mut n: Node,
    l: Limits,
    b: &mut Budget,
    depth: usize,
    scope: &mut BTreeMap<String, String>,
) -> Result<Node> {
    b.nodes += 1;
    if depth >= l.depth || b.nodes > l.nodes || n.attrs.len() > l.attributes {
        return Err(Error::new("JSON tree limit"));
    }
    let mut restore = Vec::new();
    let mut keys = BTreeSet::new();
    let mut expanded = BTreeSet::new();
    for a in &n.attrs {
        let k = &a.name.qualified;
        if !keys.insert(k)
            || !expanded.insert((&a.name.namespace, a.name.local()))
            || a.value.len() > l.text_bytes
            || !a.value.chars().all(lexical::xml_char)
        {
            return Err(Error::new("invalid or duplicate attribute"));
        }
        if k == "xmlns" || k.starts_with("xmlns:") {
            if !valid_declaration(k, &a.value) {
                return Err(Error::new("namespace declaration"));
            }
            let prefix = k.strip_prefix("xmlns:").unwrap_or("").to_string();
            let prior = scope.insert(prefix.clone(), a.value.clone());
            restore.push((prefix, prior));
        }
        b.charge(
            k.len() + a.value.len() + a.name.namespace.as_ref().map_or(0, String::len),
            l,
        )?;
    }
    b.charge(
        n.name.qualified.len() + n.name.namespace.as_ref().map_or(0, String::len),
        l,
    )?;
    check_name(&n.name, false, scope)?;
    for a in &n.attrs {
        check_name(&a.name, true, scope)?;
    }
    validate_attrs(&n)?;
    let parts = std::mem::take(&mut n.parts);
    let mut f = Frame {
        node: n,
        slot: 0,
        seen: false,
        text_len: 0,
    };
    for part in parts {
        match part {
            Content::Text(s) => f.append(&s, l, b)?,
            Content::Child(mut child) => {
                child.rule = f.select(&child.name)?;
                if depth == 0
                    && matches!(
                        f.node.name.qualified.as_str(),
                        "iati-activities" | "iati-organisations"
                    )
                {
                    child.inherited_language = f.node.attribute("xml:lang").map(Box::from);
                }
                let path = child.rule.map_or("(extension)", |r| r.path);
                let child = validate(child, l, b, depth + 1, scope).map_err(|mut e| {
                    if e.path.is_empty() {
                        e.path = path.into();
                    }
                    e
                })?;
                f.node.push(Content::Child(child));
            }
        }
    }
    for (prefix, prior) in restore {
        if let Some(parent) = prior {
            scope.insert(prefix, parent);
        } else {
            scope.remove(&prefix);
        }
    }
    f.finish()
}
fn checked(mut node: Node, v: Version, l: Limits) -> Result<Node> {
    let rule = root_rule(&node.name, &node.attrs, fragment(&node.name, v))?;
    if rule.version != v {
        return Err(Error::new("conflicting versions"));
    }
    node.rule = Some(rule);
    validate(node, l, &mut Budget::default(), 0, &mut BTreeMap::new()).map_err(|mut e| {
        if e.path.is_empty() {
            e.path = rule.path.into();
        }
        e
    })
}
fn parse_doc(raw: Raw, l: Limits) -> Result<Node> {
    let mut o = raw.object()?;
    if take(&mut o, "format")?.string()? != FORMAT {
        return Err(Error::new("unsupported interchange format"));
    }
    let v = Version::parse(&take(&mut o, "version")?.string()?)
        .ok_or_else(|| Error::new("unsupported version"))?;
    let mut n = tree(take(&mut o, "root")?)?;
    if let Some(language) = o.remove("language")
        && !matches!(language, Raw::Null)
    {
        let language = language.string()?;
        if !lexical::valid(crate::Kind::Language, &language) || language.len() > l.text_bytes {
            return Err(Error::new("invalid inherited language"));
        }
        n.inherited_language = Some(language.into_boxed_str());
    }
    empty(o)?;
    checked(n, v, l)
}
pub fn decode(s: &str, l: Limits) -> Result<Node> {
    parse_doc(read(s, l)?, l)
}
pub fn decode_array(s: &str, l: Limits) -> Result<Vec<Node>> {
    read(s, l)?
        .array()?
        .into_iter()
        .map(|v| parse_doc(v, l))
        .collect()
}
pub fn decode_map(s: &str, l: Limits) -> Result<BTreeMap<String, Node>> {
    read(s, l)?
        .object()?
        .into_iter()
        .map(|(k, v)| {
            if k.trim().is_empty() {
                return Err(Error::new("empty key"));
            }
            Ok((k, parse_doc(v, l)?))
        })
        .collect()
}
fn grouped(rule: &'static Rule, v: Raw) -> Result<Node> {
    let mut o = v.object()?;
    let mut attrs = vec![];
    let mut parts = vec![];
    if let Some(s) = o.remove("text()") {
        parts.push(Content::Text(s.string()?));
    }
    for p in rule.sequence {
        if let Particle::Child(i) = p {
            let c = &rule.version.rules()[*i];
            if let Some(children) = o.remove(c.name) {
                let arr = children.array()?;
                if arr.is_empty() {
                    return Err(Error::new("empty child array"));
                }
                for child in arr {
                    parts.push(Content::Child(grouped(c, child)?));
                }
            }
        }
    }
    for (k, v) in o {
        let q = k
            .strip_prefix('@')
            .ok_or_else(|| Error::new(format!("{}: unknown or flattened field", rule.path)))?;
        let ns = if q.starts_with("xml:") {
            Some(XML.into())
        } else {
            None
        };
        attrs.push(Attribute {
            name: Name {
                qualified: q.into(),
                namespace: ns,
            },
            value: v.string()?,
        });
    }
    Ok(Node {
        offset: None,
        inherited_language: None,
        rule: Some(rule),
        name: Name {
            qualified: rule.name.into(),
            namespace: None,
        },
        attrs,
        parts,
    })
}
/// Decode the value of iati_json, after unwrapping the Solr cell. Missing source
/// versions must be supplied explicitly. Grouped children use XSD order.
pub fn datastore(s: &str, version: Version, l: Limits) -> Result<Node> {
    let mut o = read(s, l)?.object()?;
    let key = if o.contains_key("iati-activity") {
        "iati-activities"
    } else {
        "iati-organisations"
    };
    let root = version
        .rules()
        .iter()
        .find(|r| r.name == key)
        .ok_or_else(|| Error::new("unsupported root"))?;
    if let Some(value) = o.get("@version")
        && !matches!(value, Raw::Text(v) if v == version.as_str())
    {
        return Err(Error::new("conflicting or invalid Datastore version"));
    }
    o.entry("@version".into())
        .or_insert_with(|| Raw::Text(version.as_str().into()));
    checked(grouped(root, Raw::Object(o))?, version, l)
}

/// Borrow each encoded record from the source array. Only the current decoded
/// record is materialized. Keep downstream writes provisional until clean EOF.
/// The byte limit applies to each record independently.
pub fn visit_array(
    input: &str,
    limits: Limits,
    mut receive: impl FnMut(Node) -> Result<()>,
) -> Result<usize> {
    struct Array<'a, F> {
        limits: Limits,
        receive: &'a mut F,
        error: &'a mut Option<Error>,
    }
    impl<'de, F: FnMut(Node) -> Result<()>> Visitor<'de> for Array<'_, F> {
        type Value = usize;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an array of full records")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<usize, A::Error> {
            let mut count = 0;
            while let Some(raw) = seq.next_element::<&serde_json::value::RawValue>()? {
                if let Err(e) = decode(raw.get(), self.limits).and_then(&mut *self.receive) {
                    *self.error = Some(e);
                    return Err(A::Error::custom("record rejected"));
                }
                count += 1;
            }
            Ok(count)
        }
    }
    let mut reader = serde_json::Deserializer::from_str(input);
    let mut error = None;
    let result = serde::Deserializer::deserialize_seq(
        &mut reader,
        Array {
            limits,
            receive: &mut receive,
            error: &mut error,
        },
    );
    let count = result.map_err(|e| {
        error.unwrap_or_else(|| {
            Error::new(format!(
                "array syntax at line {} column {}",
                e.line(),
                e.column()
            ))
        })
    })?;
    reader.end().map_err(|_| Error::new("trailing JSON"))?;
    Ok(count)
}
