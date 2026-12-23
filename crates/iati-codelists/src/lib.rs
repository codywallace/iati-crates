// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![doc=include_str!("../README.md")]
#![forbid(unsafe_code)]

/// The version of this crate, for provenance records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

use serde::Deserialize;
use std::marker::PhantomData;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Version {
    V201,
    V202,
    V203,
}
impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "2.01" => Some(Self::V201),
            "2.02" => Some(Self::V202),
            "2.03" => Some(Self::V203),
            _ => None,
        }
    }
}
pub trait Vocabulary {
    const LIST: List;
}
macro_rules! lists{
 ($($v:ident => $name:literal,)+)=>{
 #[derive(Debug,Clone,Copy,PartialEq,Eq,Hash)]
 pub enum List{$($v,)+}
 impl List{
 pub const ALL:&'static [Self]=&[$(Self::$v,)+];
 pub fn name(self)->&'static str{match self{$(Self::$v=>$name,)+}}
 pub fn named(s:&str)->Option<Self>{match s{$($name=>Some(Self::$v),)+_=>None}}
 }
 pub mod vocab{
 $(#[derive(Debug,Clone,Copy,PartialEq,Eq)]
 pub struct $v;
 impl super::Vocabulary for $v{const LIST:super::List=super::List::$v;})+
 }
 }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mapping {
    pub path: &'static str,
    pub list: List,
    pub condition: &'static str,
    pub vocabulary: Option<&'static str>,
    pub default: bool,
    pub parent: bool,
}
#[rustfmt::skip]
mod generated;
use generated::table;
pub use generated::{List, mappings, vocab};

/// A typed source value. Unknown codes retain their spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Code<'a, V: Vocabulary> {
    raw: &'a str,
    version: Version,
    marker: PhantomData<V>,
}
impl<'a, V: Vocabulary> Code<'a, V> {
    pub fn new(raw: &'a str, version: Version) -> Self {
        Self {
            raw,
            version,
            marker: PhantomData,
        }
    }
    pub fn as_str(&self) -> &'a str {
        self.raw
    }
    pub fn entry(&self) -> Option<&'static Entry> {
        V::LIST.lookup(self.version, self.raw)
    }
    pub fn label(&self, lang: &str) -> Option<&'static str> {
        self.entry()?.label(lang)
    }
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Unspecified,
    Active,
    Withdrawn,
    Deprecated,
}
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Core,
    #[serde(rename = "Non-Core")]
    NonCore,
    Replicated,
}
pub type Texts = Vec<(String, String)>;
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub code: String,
    #[serde(default)]
    pub labels: Texts,
    #[serde(default)]
    pub descriptions: Texts,
    pub category: Option<String>,
    pub url: Option<String>,
    #[serde(default)]
    pub status: Status,
    pub activation_date: Option<String>,
    pub withdrawal_date: Option<String>,
    pub public_database: Option<String>,
    #[serde(default)]
    pub extra: Texts,
}
fn localize<'a>(items: &'a Texts, lang: &str) -> Option<&'a str> {
    [lang, lang.split('-').next()?, "en"]
        .into_iter()
        .find_map(|l| items.iter().find(|(k, _)| k.eq_ignore_ascii_case(l)))
        .or_else(|| items.first())
        .map(|(_, v)| v.as_str())
}
impl Entry {
    pub fn label(&self, lang: &str) -> Option<&str> {
        localize(&self.labels, lang)
    }
    pub fn description(&self, lang: &str) -> Option<&str> {
        localize(&self.descriptions, lang)
    }
    pub fn historical(&self) -> bool {
        matches!(self.status, Status::Withdrawn | Status::Deprecated)
    }
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub name: String,
    pub kind: Kind,
    /// Upstream completeness flag. One list omits the flag entirely.
    pub complete: Option<bool>,
    pub embedded: bool,
    pub category_list: Option<String>,
    pub url: Option<String>,
    pub labels: Texts,
    pub descriptions: Texts,
    pub entries: Vec<Entry>,
}
impl Catalog {
    pub fn lookup(&self, code: &str) -> Option<&Entry> {
        let i = self.entries.partition_point(|e| e.code.as_str() < code);
        self.entries.get(i).filter(|e| e.code == code)
    }
    /// Exact reverse lookup. Never choose a winner when multiple entries match.
    pub fn by_label<'a>(
        &'a self,
        lang: &'a str,
        label: &'a str,
    ) -> impl Iterator<Item = &'a Entry> {
        self.entries.iter().filter(move |e| {
            e.labels
                .iter()
                .any(|(l, s)| l.eq_ignore_ascii_case(lang) && s == label)
        })
    }
}
impl List {
    pub fn catalog(self, v: Version) -> Option<&'static Catalog> {
        table(self, v)
    }
    pub fn lookup(self, v: Version, code: &str) -> Option<&'static Entry> {
        self.catalog(v)?.lookup(code)
    }
    pub fn label(self, v: Version, code: &str, lang: &str) -> Option<&'static str> {
        self.lookup(v, code)?.label(lang)
    }
}

fn candidates(version: Version, path: &str) -> &'static [&'static Mapping] {
    type Index = std::collections::HashMap<&'static str, Vec<&'static Mapping>>;
    static INDEX: [std::sync::OnceLock<Index>; 3] = [const { std::sync::OnceLock::new() }; 3];
    let map = INDEX[version as usize].get_or_init(|| {
        let mut index = Index::new();
        for item in mappings(version) {
            index
                .entry(item.path.trim_start_matches('/'))
                .or_default()
                .push(item);
        }
        index
    });
    map.get(path).map_or(&[], Vec::as_slice)
}
/// A schema context, including vocabulary declared on a parent budget container.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub version: Version,
    /// A canonical schema path ending in /@attribute or /text().
    pub path: &'a str,
    pub vocabulary: Option<&'a str>,
    pub parent_vocabulary: Option<&'a str>,
    pub vocabulary_uri: Option<&'a str>,
}
impl<'a> Context<'a> {
    pub fn new(version: Version, path: &'a str) -> Self {
        Self {
            version,
            path,
            vocabulary: None,
            parent_vocabulary: None,
            vocabulary_uri: None,
        }
    }
    pub fn with_vocabulary(mut self, v: &'a str) -> Self {
        self.vocabulary = Some(v);
        self
    }
    pub fn list(self) -> Option<List> {
        let p = self.path.trim_start_matches('/');
        let p = p
            .strip_prefix("iati-activities/")
            .filter(|s| s.starts_with("iati-activity/"))
            .or_else(|| {
                p.strip_prefix("iati-organisations/")
                    .filter(|s| s.starts_with("iati-organisation/"))
            })
            .unwrap_or(p);
        if p.ends_with("/@xml:lang") {
            return Some(List::Language);
        }
        // Supplement omitted budget-line, total-expenditure and expense-line currencies.
        if p.starts_with("iati-organisation/") && p.ends_with("/value/@currency") {
            return Some(List::Currency);
        }
        if p == "iati-activity/location/location-id/@code" && self.vocabulary == Some("A4") {
            return Some(List::Country);
        }
        candidates(self.version, p)
            .iter()
            .find(|m| {
                let v = if m.parent {
                    self.parent_vocabulary
                } else {
                    self.vocabulary
                };
                m.vocabulary.is_none() || m.vocabulary == v || v.is_none() && m.default
            })
            .map(|m| m.list)
    }
    pub fn resolve(self, code: &str) -> Resolution {
        if let Some(l) = self.list() {
            return match l.lookup(self.version, code) {
                Some(e) if e.historical() => Resolution::Historical(l, e),
                Some(e) => Resolution::Known(l, e),
                None => Resolution::Unknown(l),
            };
        }
        if self.path.ends_with("/@code") {
            let budget_item = self.path.ends_with("/budget-item/@code");
            let v = if budget_item {
                self.parent_vocabulary
            } else {
                self.vocabulary
            };
            // BudgetIdentifierVocabulary uses 4 for the reporting organisation.
            // The same token in SectorVocabulary identifies a different authority.
            if matches!(v, Some("99" | "98")) || (budget_item && v == Some("4")) {
                return Resolution::Publisher;
            }
            if v.is_some() {
                return Resolution::External;
            }
        }
        Resolution::Unmapped
    }
    /// A local extension can interpret external or publisher-controlled codes.
    pub fn resolve_with(
        self,
        code: &str,
        provider: &(impl ExternalVocabulary + ?Sized),
    ) -> Resolution {
        match self.resolve(code) {
            original @ (Resolution::External | Resolution::Publisher) => {
                match provider.lookup(self, code) {
                    Some(entry) => Resolution::Supplied(entry),
                    None if provider.authoritative(self) => Resolution::AbsentExternal,
                    None => original,
                }
            }
            other => other,
        }
    }
}
pub trait ExternalVocabulary {
    /// Return true only for contexts covered by a complete, pinned inventory.
    fn authoritative(&self, _context: Context<'_>) -> bool {
        false
    }
    fn lookup(&self, context: Context<'_>, code: &str) -> Option<ExternalEntry>;
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalEntry {
    pub label: String,
    pub source: String,
    pub status: Status,
}
#[derive(Debug)]
pub enum Resolution {
    Known(List, &'static Entry),
    Historical(List, &'static Entry),
    Unknown(List),
    Publisher,
    External,
    Unmapped,
    AbsentExternal,
    Supplied(ExternalEntry),
}
