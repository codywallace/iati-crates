// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]

/// The version of this crate, for provenance records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

use std::marker::PhantomData;
mod lexical;
mod reader;
mod syntax;
mod utf16;
pub use reader::{
    Error, Header, Inspected, Inspection, Limits, identifier, inspect, parse, parse_fragment, visit,
};
pub type Result<T> = std::result::Result<T, Error>;

/// Explicit version selection. Only 2.03 is compiled by default.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Version {
    #[cfg(feature = "legacy")]
    V201,
    #[cfg(feature = "legacy")]
    V202,
    V203,
}
impl Version {
    pub fn as_str(self) -> &'static str {
        match self {
            #[cfg(feature = "legacy")]
            Self::V201 => "2.01",
            #[cfg(feature = "legacy")]
            Self::V202 => "2.02",
            Self::V203 => "2.03",
        }
    }
    pub fn parse(input: &str) -> Option<Self> {
        match input {
            #[cfg(feature = "legacy")]
            "2.01" => Some(Self::V201),
            #[cfg(feature = "legacy")]
            "2.02" => Some(Self::V202),
            "2.03" => Some(Self::V203),
            _ => None,
        }
    }
    pub fn rules(self) -> &'static [Rule] {
        match self {
            #[cfg(feature = "legacy")]
            Self::V201 => v201::RULES,
            #[cfg(feature = "legacy")]
            Self::V202 => v202::RULES,
            Self::V203 => v203::RULES,
        }
    }
}

macro_rules! scalars {
    ($($k:ident),+) => {
        /// XSD lexical category. Strings are never coerced into floats.
        #[derive(Debug,Clone,Copy,PartialEq,Eq)]
        pub enum Kind { $($k),+ }
        pub mod kind { $(#[derive(Debug,Clone,Copy,PartialEq,Eq)] pub struct $k;)+ }
    }
}
scalars!(
    Any,
    Text,
    Decimal,
    Date,
    DateTime,
    Boolean,
    Int,
    NonNegativeInteger,
    PositiveInteger,
    NmToken,
    Uri,
    Language
);

/// A typed borrow of the decoded source string, retaining precision, offsets and signs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lexical<'a, T>(&'a str, PhantomData<T>);
impl<'a, T> Lexical<'a, T> {
    pub fn as_str(self) -> &'a str {
        self.0
    }
}
impl Lexical<'_, kind::Boolean> {
    pub fn as_bool(self) -> bool {
        matches!(self.0.trim(), "1" | "true")
    }
}
impl Lexical<'_, kind::Int> {
    pub fn as_i32(self) -> i32 {
        self.0.trim().parse().expect("validated int")
    }
}

#[derive(Debug)]
pub enum Particle {
    Child(usize),
    Foreign,
}
/// One declaration in context. Equal names under different parents have independent rules.
#[derive(Debug)]
pub struct Rule {
    pub version: Version,
    pub path: &'static str,
    pub name: &'static str,
    pub required: bool,
    pub many: bool,
    pub kind: Option<Kind>,
    /// XML attribute name, XSD lexical category, required flag.
    pub attrs: &'static [(&'static str, Kind, bool)],
    pub other_attrs: bool,
    pub sequence: &'static [Particle],
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json", derive(serde::Serialize))]
pub struct Name {
    /// Lexical qualified name, including the original prefix if present.
    pub qualified: String,
    /// Resolved namespace URI, absent for unqualified names.
    pub namespace: Option<String>,
}
impl Name {
    pub fn local(&self) -> &str {
        self.qualified.rsplit(':').next().unwrap_or_default()
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json", derive(serde::Serialize))]
pub struct Attribute {
    pub name: Name,
    pub value: String,
}

#[derive(Debug, Clone)]
#[cfg_attr(feature = "json", derive(serde::Serialize))]
#[cfg_attr(feature = "json", serde(untagged))]
pub enum Content {
    Text(String),
    Child(Node),
}
/// An immutable, owned source subtree. Extensions keep names, attributes and mixed content.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "json", derive(serde::Serialize))]
pub struct Node {
    #[cfg_attr(feature = "json", serde(skip))]
    offset: Option<std::num::NonZeroU64>,
    #[cfg_attr(feature = "json", serde(skip))]
    inherited_language: Option<Box<str>>,
    #[cfg_attr(feature = "json", serde(skip))]
    rule: Option<&'static Rule>,
    name: Name,
    attrs: Vec<Attribute>,
    parts: Vec<Content>,
}
impl Node {
    // Most simple-content records contain exactly one text item. Vec's default
    // initial capacity would reserve several full Node slots at every leaf.
    fn push(&mut self, part: Content) {
        if self.parts.is_empty()
            && (matches!(part, Content::Text(_))
                || self.rule.is_some_and(|r| r.sequence.len() <= 2))
        {
            self.parts.reserve_exact(1);
        }
        self.parts.push(part);
    }
    /// Wrapper language for a detached record. Explicit xml:lang has priority.
    pub fn inherited_language(&self) -> Option<&str> {
        self.inherited_language.as_deref()
    }
    /// Byte position of this start tag, if read from XML.
    pub fn offset(&self) -> Option<u64> {
        self.offset.map(|n| n.get() - 1)
    }
    /// Scalar text without trimming. Mixed content remains available in content().
    pub fn text(&self) -> Option<&str> {
        if self.children().next().is_some() || self.rule.is_some_and(|r| r.kind.is_none()) {
            None
        } else {
            Some(self.scalar())
        }
    }
    /// Standard children only. A foreign name can never satisfy a standard relationship.
    pub fn named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Self> {
        self.children()
            .filter(move |n| n.rule.is_some_and(|r| r.name == name))
    }
    pub fn child(&self, name: &str) -> Option<&Self> {
        self.children()
            .find(|n| n.rule.is_some_and(|r| r.name == name))
    }
    pub fn walk<'a>(&'a self, mut visit: impl FnMut(&'a Self, Inherited<'a>)) {
        fn rec<'a>(
            n: &'a Node,
            parent: Inherited<'a>,
            f: &mut impl FnMut(&'a Node, Inherited<'a>),
        ) {
            let here = parent.at(n);
            f(n, here);
            for c in n.children() {
                rec(c, here, f);
            }
        }
        rec(self, Inherited::default(), &mut visit)
    }
    pub fn rule(&self) -> Option<&'static Rule> {
        self.rule
    }
    pub fn name(&self) -> &Name {
        &self.name
    }
    pub fn attributes(&self) -> &[Attribute] {
        &self.attrs
    }
    pub fn content(&self) -> &[Content] {
        &self.parts
    }
    pub fn children(&self) -> impl Iterator<Item = &Node> {
        self.parts.iter().filter_map(|p| match p {
            Content::Child(n) => Some(n),
            _ => None,
        })
    }
    pub fn extensions(&self) -> impl Iterator<Item = &Node> {
        self.children().filter(|n| n.rule.is_none())
    }
    pub fn attribute(&self, qualified: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|a| a.name.qualified == qualified)
            .map(|a| a.value.as_str())
    }
    fn scalar(&self) -> &str {
        match self.parts.first() {
            Some(Content::Text(t)) => t,
            _ => "",
        }
    }
    fn at(&self, rule: &'static Rule) -> bool {
        self.rule
            .is_some_and(|r| r.version == rule.version && r.path == rule.path)
    }
}
macro_rules! view {
    ($name:ident,$id:literal,$path:literal,{$($body:tt)*}) => {
        #[derive(Debug, Clone, Copy)]
        #[doc=concat!("Typed view of `", $path,"`. See `spec()` for occurrence and lexical constraints.")]
        pub struct $name<'a>(&'a Node);
        impl<'a> $name<'a> {
            pub fn get(node:&'a Node)->Option<Self>{node.at(Self::spec()).then_some(Self(node))}
            pub fn spec()->&'static Rule {&RULES[$id]}
            pub fn node(self)->&'a Node {self.0}
            $($body)*
        }
    }
}
macro_rules! scalar {
    (Any) => {
        pub fn text(self) -> Option<Lexical<'a, kind::Text>> {
            if self.0.children().next().is_some() {
                None
            } else {
                Some(Lexical(self.0.scalar(), PhantomData))
            }
        }
    };
    ($kind:ident) => {
        pub fn text(self) -> Lexical<'a, kind::$kind> {
            Lexical(self.0.scalar(), PhantomData)
        }
    };
}
macro_rules! attribute {
    ($method:ident,$key:literal,$kind:ident,required) => {
        #[doc=concat!("Required XML attribute `@", $key,"`.")]
        pub fn $method(self) -> Lexical<'a, kind::$kind> {
            Lexical(
                self.0.attribute($key).expect("required attribute"),
                PhantomData,
            )
        }
    };
    ($method:ident,$key:literal,$kind:ident,optional) => {
        #[doc=concat!("Optional XML attribute `@", $key,"`.")]
        pub fn $method(self) -> Option<Lexical<'a, kind::$kind>> {
            self.0.attribute($key).map(|v| Lexical(v, PhantomData))
        }
    };
}
macro_rules! element {
    ($method:ident,$ty:ident,$id:literal,many) => {
        #[doc=concat!("Repeated child. See ",stringify!($ty)," for its path.")]
        pub fn $method(self) -> impl Iterator<Item = $ty<'a>> {
            self.0.children().filter_map($ty::get)
        }
    };
    ($method:ident,$ty:ident,$id:literal,optional) => {
        #[doc=concat!("Optional child. See ",stringify!($ty)," for its path.")]
        pub fn $method(self) -> Option<$ty<'a>> {
            self.0.children().find_map($ty::get)
        }
    };
    ($method:ident,$ty:ident,$id:literal,required) => {
        #[doc=concat!("Required child. See ",stringify!($ty)," for its path.")]
        pub fn $method(self) -> $ty<'a> {
            self.0
                .children()
                .find_map($ty::get)
                .expect("required element")
        }
    };
}
#[cfg(feature="legacy")]
#[rustfmt::skip]
pub mod v201;
#[cfg(feature="legacy")]
#[rustfmt::skip]
pub mod v202;
#[rustfmt::skip]
pub mod v203;

/// Inherited context is separate from explicit attributes, including an empty language reset.
#[derive(Debug, Clone, Copy, Default)]
pub struct Inherited<'a> {
    pub language: Option<&'a str>,
    pub default_currency: Option<&'a str>,
}
impl<'a> Inherited<'a> {
    pub fn at(self, n: &'a Node) -> Self {
        Self {
            language: n
                .attribute("xml:lang")
                .or(n.inherited_language())
                .or(self.language),
            default_currency: if n
                .rule()
                .is_some_and(|r| matches!(r.name, "iati-activity" | "iati-organisation"))
            {
                n.attribute("default-currency")
            } else {
                self.default_currency
            },
        }
    }
    pub fn currency(self, n: &'a Node) -> Option<&'a str> {
        n.attribute("currency").or(self.default_currency)
    }
}

#[cfg(feature = "json")]
pub use reader::json;
#[cfg(feature = "validation")]
pub mod validation;

// Keep query helpers separate from the generated schema views.
impl<'a> v203::Organisation<'a> {
    /// Country budget headers matching both published period boundaries exactly.
    /// Returns the one-based position among all recipient-country budgets on this
    /// occurrence, including separate matches for repeated or overlapping reports.
    /// Compare lexical IATI dates. No allocation, currency conversion or summation.
    pub fn country_budgets_for<'q>(
        self,
        country: &'q str,
        start: &'q str,
        end: &'q str,
    ) -> impl Iterator<Item = (usize, v203::OrganisationRecipientCountryBudget<'a>)> + 'q
    where
        'a: 'q,
    {
        self.recipient_country_budget()
            .enumerate()
            .filter_map(move |(index, b)| {
                (b.recipient_country().attr_code().as_str() == country
                    && b.period_start().attr_iso_date().as_str() == start
                    && b.period_end().attr_iso_date().as_str() == end)
                    .then_some((index + 1, b))
            })
    }
}

impl<'a> v203::OrganisationRecipientCountryBudget<'a> {
    /// An absent status means indicative in 2.03. `attr_status` preserves
    /// omission, and an explicit unrecognised code survives unchanged.
    pub fn effective_status(self) -> &'a str {
        self.attr_status().map_or("1", |status| status.as_str())
    }
}
