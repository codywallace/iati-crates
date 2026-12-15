// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use super::{Attribute, Content, Name, Node, Particle, Result, Rule, Version, lexical};
use quick_xml::{
    NsReader,
    events::{BytesStart, Event},
    name::ResolveResult,
};
use std::{collections::BTreeSet, fmt, io::BufRead};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub depth: usize,
    pub token_bytes: u64,
    pub record_bytes: u64,
    pub text_bytes: usize,
    pub nodes: usize,
    pub attributes: usize,
    pub decoded_bytes: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            depth: 96,
            token_bytes: 4 << 20,
            record_bytes: 64 << 20,
            text_bytes: 2 << 20,
            nodes: 1_500_000,
            attributes: 2048,
            decoded_bytes: 128 << 20,
        }
    }
}
#[derive(Debug)]
pub struct Error {
    pub offset: u64,
    pub path: String,
    pub message: String,
}
impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            offset: 0,
            path: String::new(),
            message: message.into(),
        }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "byte {} at {}: {}", self.offset, self.path, self.message)
    }
}
impl std::error::Error for Error {}

#[derive(Debug)]
pub struct Header {
    pub version: Version,
    pub wrapper: String,
    pub attributes: Vec<Attribute>,
    pub records: usize,
    pub extensions: usize,
}

#[derive(Default)]
struct Budget {
    start: u64,
    nodes: usize,
    bytes: usize,
}
impl Budget {
    fn charge(&mut self, n: usize, l: Limits) -> Result<()> {
        self.bytes = self.bytes.saturating_add(n);
        if self.bytes > l.decoded_bytes {
            return Err(Error::new("decoded byte limit"));
        }
        Ok(())
    }
}

struct Frame {
    node: Node,
    slot: usize,
    seen: bool,
    text_len: usize,
}
impl Frame {
    fn path(&self) -> &'static str {
        self.node.rule.map_or("(extension)", |r| r.path)
    }
    fn select(&mut self, name: &Name) -> Result<Option<&'static Rule>> {
        let Some(r) = self.node.rule else {
            return Ok(None);
        };
        if r.kind == Some(super::Kind::Any) {
            return Ok(None);
        }
        let foreign = name.namespace.is_some();
        while let Some(step) = r.sequence.get(self.slot) {
            match step {
                Particle::Foreign if foreign => return Ok(None),
                Particle::Foreign => {}
                Particle::Child(id) => {
                    let c = &r.version.rules()[*id];
                    if !foreign && c.name == name.qualified && (!self.seen || c.many) {
                        self.seen = true;
                        return Ok(Some(c));
                    }
                    if !self.seen && c.required {
                        return Err(Error::new(format!(
                            "expected {} before {}",
                            c.name, name.qualified
                        )));
                    }
                }
            }
            self.seen = false;
            self.slot += 1;
        }
        Err(Error::new(format!(
            "unexpected, repeated or misplaced child {}",
            name.qualified
        )))
    }
    fn append(&mut self, t: &str, l: Limits, b: &mut Budget) -> Result<()> {
        if t.is_empty() {
            return Ok(());
        }
        if !t.chars().all(lexical::xml_char) {
            return Err(Error::new("forbidden character"));
        }
        if self.node.rule.is_some_and(|r| r.kind.is_none()) {
            return if t.chars().all(lexical::space) {
                Ok(())
            } else {
                Err(Error::new("text in element-only content"))
            };
        }
        self.text_len = self.text_len.saturating_add(t.len());
        if self.text_len > l.text_bytes {
            return Err(Error::new("text size limit"));
        }
        b.charge(t.len(), l)?;
        if let Some(Content::Text(old)) = self.node.parts.last_mut() {
            old.push_str(t)
        } else {
            self.node.push(Content::Text(t.to_string()))
        }
        Ok(())
    }
    #[cfg(feature = "json")]
    fn finish(self) -> Result<Node> {
        self.check()?;
        Ok(self.node)
    }
    fn check(&self) -> Result<()> {
        if let Some(rule) = self.node.rule {
            if let Some(k) = rule.kind
                && !lexical::valid(k, self.node.scalar())
            {
                return Err(Error::new(format!("invalid {k:?} content")));
            }
            for (index, part) in rule.sequence.iter().enumerate().skip(self.slot) {
                if index == self.slot && self.seen {
                    continue;
                }
                if let Particle::Child(i) = part {
                    let c = &rule.version.rules()[*i];
                    if c.required {
                        return Err(Error::new(format!("missing required {}", c.name)));
                    }
                }
            }
        }
        Ok(())
    }
}

// Decode only declared ISO-8859-1 as Latin-1. Do not let an optional
// downstream encoding feature reinterpret these bytes using Windows-1252.
fn decode(raw: &[u8], latin: bool) -> Result<std::borrow::Cow<'_, str>> {
    if latin && !raw.is_ascii() {
        Ok(std::borrow::Cow::Owned(
            raw.iter().copied().map(char::from).collect(),
        ))
    } else {
        std::str::from_utf8(raw)
            .map(std::borrow::Cow::Borrowed)
            .map_err(|_| Error::new("invalid UTF-8"))
    }
}
fn characters(raw: &[u8], latin: bool) -> Result<std::borrow::Cow<'_, str>> {
    let s = decode(raw, latin)?;
    if s.contains('\r') {
        Ok(std::borrow::Cow::Owned(
            s.replace("\r\n", "\n").replace('\r', "\n"),
        ))
    } else {
        Ok(s)
    }
}
fn namespace(ns: ResolveResult<'_>, latin: bool) -> Result<Option<String>> {
    match ns {
        ResolveResult::Unbound => Ok(None),
        ResolveResult::Bound(uri) => {
            let raw = decode(uri.as_ref(), latin)?;
            Ok(Some(
                syntax::attribute(&raw)
                    .map_err(|_| Error::new("invalid namespace"))?
                    .into_owned(),
            ))
        }
        ResolveResult::Unknown(_) => Err(Error::new("unbound prefix")),
    }
}
fn name(raw: &[u8], ns: ResolveResult<'_>, latin: bool) -> Result<Name> {
    let q = decode(raw, latin)?;
    if !lexical::qname(&q) {
        return Err(Error::new("invalid QName"));
    }
    Ok(Name {
        qualified: q.into_owned(),
        namespace: namespace(ns, latin)?,
    })
}
fn attributes<R: BufRead>(
    e: &BytesStart<'_>,
    reader: &NsReader<R>,
    latin: bool,
    limits: Limits,
    b: &mut Budget,
) -> Result<Vec<Attribute>> {
    if !syntax::attributes(e.attributes_raw(), false) {
        return Err(Error::new("invalid attribute syntax"));
    }
    let mut keys = BTreeSet::new();
    let mut attrs = Vec::new();
    let mut expanded = BTreeSet::new();
    for (i, a) in e.attributes().with_checks(false).enumerate() {
        if i >= limits.attributes {
            return Err(Error::new("attribute count limit"));
        }
        let a = a.map_err(|_| Error::new("malformed attribute"))?;
        if !keys.insert(a.key.as_ref().to_vec()) {
            return Err(Error::new("duplicate attribute"));
        }
        let decoded = decode(a.key.as_ref(), latin)?;
        let k = decoded.as_ref();
        if !lexical::qname(k) || a.value.contains(&b'<') {
            return Err(Error::new("invalid attribute"));
        }
        let declaration = k == "xmlns" || k.starts_with("xmlns:");
        let n = if declaration {
            Name {
                qualified: k.to_owned(),
                namespace: Some("http://www.w3.org/2000/xmlns/".into()),
            }
        } else {
            name(a.key.as_ref(), reader.resolve_attribute(a.key).0, latin)?
        };
        let data = decode(&a.value, latin)?;
        let value = syntax::attribute(&data)
            .map_err(|_| Error::new("attribute reference"))?
            .into_owned();
        if !value.chars().all(lexical::xml_char) || value.len() > limits.text_bytes {
            return Err(Error::new("invalid or oversized attribute"));
        }
        if declaration && !valid_declaration(k, &value) {
            return Err(Error::new(
                "invalid namespace declaration or URI size limit",
            ));
        }
        b.charge(
            value.len() + k.len() + n.namespace.as_ref().map_or(0, String::len),
            limits,
        )?;
        if !expanded.insert((n.namespace.clone(), n.local().to_string())) {
            return Err(Error::new("duplicate expanded attribute"));
        }
        if attrs.is_empty() {
            attrs.reserve_exact(1);
        }
        attrs.push(Attribute { name: n, value });
    }
    Ok(attrs)
}
fn validate_attrs(node: &Node) -> Result<()> {
    let Some(r) = node.rule else { return Ok(()) };
    if r.kind == Some(super::Kind::Any) {
        return Ok(());
    }
    for (key, kind, required) in r.attrs {
        match node.attribute(key) {
            Some(v) if !lexical::valid(*kind, v) => {
                return Err(Error::new(format!("invalid {kind:?} @{key}")));
            }
            None if *required => return Err(Error::new(format!("missing @{key}"))),
            _ => {}
        }
    }
    for a in &node.attrs {
        let n = &a.name;
        if n.namespace.as_deref() == Some("http://www.w3.org/2000/xmlns/")
            || (n.namespace.is_some() && r.other_attrs)
            || r.attrs.iter().any(|(k, _, _)| *k == n.qualified)
        {
            continue;
        }
        if n.namespace.as_deref() == Some("http://www.w3.org/2001/XMLSchema-instance")
            && matches!(n.local(), "schemaLocation" | "noNamespaceSchemaLocation")
        {
            continue;
        }
        return Err(Error::new(format!("unexpected @{}", n.qualified)));
    }
    Ok(())
}
fn root_rule(n: &Name, attrs: &[Attribute], fragment: Option<Version>) -> Result<&'static Rule> {
    let tag = n.qualified.as_str();
    let version = match fragment {
        Some(v)
            if matches!(
                tag,
                "iati-activity" | "iati-organisation" | "transaction" | "budget"
            ) =>
        {
            v
        }
        None if matches!(tag, "iati-activities" | "iati-organisations") => attrs
            .iter()
            .find(|a| a.name.qualified == "version")
            .and_then(|a| Version::parse(&a.value))
            .ok_or_else(|| Error::new("unsupported, disabled or absent version"))?,
        _ => return Err(Error::new("wrong document or fragment root")),
    };
    if n.namespace.is_some() {
        return Err(Error::new("namespaced standard root"));
    }
    version
        .rules()
        .iter()
        .find(|r| r.name == tag)
        .ok_or_else(|| Error::new("unsupported root"))
}
fn text(
    stack: &mut [Frame],
    s: &str,
    limits: Limits,
    b: &mut Budget,
    delivery: &mut Delivery<'_, '_>,
    start: u64,
) -> Result<()> {
    if delivery.inspect
        && stack.len() >= 2
        && let Some(f) = stack.last_mut()
        && f.node.rule.is_some_and(|r| r.kind.is_none())
        && s.chars().all(lexical::xml_char)
        && !s.chars().all(lexical::space)
    {
        b.charge(s.len(), limits)?;
        f.text_len = f.text_len.saturating_add(s.len());
        if f.text_len > limits.text_bytes {
            return Err(Error::new("text size limit"));
        }
        delivery.structural::<()>(
            Err(Error::new("text in element-only content")),
            true,
            f.path(),
            start,
        )?;
        return Ok(());
    }
    match stack.last_mut() {
        Some(f) => f.append(s, limits, b),
        None if s.chars().all(lexical::space) => Ok(()),
        None => Err(Error::new("unexpected content outside document")),
    }
}

/// A rejected record is never exposed as a typed node. The ordinal includes
/// earlier rejected records but excludes foreign wrapper children.
#[derive(Debug)]
pub enum Inspected {
    Record {
        ordinal: usize,
        node: Node,
    },
    Rejected {
        ordinal: usize,
        identifier: Option<String>,
        error: Error,
    },
    Extension(Node),
}
#[derive(Debug)]
#[must_use = "Check rejected before accepting any inspected publication"]
pub struct Inspection {
    /// Counts all records encountered, including rejected ones.
    pub header: Header,
    pub rejected: usize,
}
impl Inspection {
    pub fn accepted(&self) -> usize {
        self.header.records - self.rejected
    }
}

/// Return only a single direct, unqualified scalar identifier.
pub fn identifier(node: &Node) -> Option<&str> {
    let name = match node.rule()?.name {
        "iati-activity" => "iati-identifier",
        "iati-organisation" => "organisation-identifier",
        _ => return None,
    };
    let mut children = node
        .children()
        .filter(|c| c.name.namespace.is_none() && c.name.qualified == name);
    let value = children.next()?.text()?;
    children.next().is_none().then_some(value)
}

type Visitor<'a> = dyn FnMut(&[Attribute], Inspected) -> Result<()> + 'a;
struct Delivery<'a, 'b> {
    visitor: Option<&'a mut Visitor<'b>>,
    inspect: bool,
    violation: Option<Error>,
}
impl Delivery<'_, '_> {
    // Only called for XSD content violations inside an identified record.
    // XML decoding, namespaces, wrapper grammar and every limit remain fatal.
    fn structural<T>(
        &mut self,
        result: Result<T>,
        inside: bool,
        path: &str,
        start: u64,
    ) -> Result<Option<T>> {
        match result {
            Ok(v) => Ok(Some(v)),
            Err(mut e) if self.inspect && inside => {
                if self.violation.is_none() {
                    e.path = path.to_owned();
                    e.offset = start;
                    self.violation = Some(e)
                }
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }
}

fn run(
    mut input: impl BufRead,
    l: Limits,
    fragment: Option<Version>,
    delivery: Delivery<'_, '_>,
) -> Result<(Node, usize, usize)> {
    let io_error = |e| Error::new(format!("XML input: {e}"));
    if matches!(
        input.fill_buf().map_err(io_error)?.first(),
        Some(0xfe | 0xff)
    ) {
        let mut bom = [0; 2];
        input.read_exact(&mut bom).map_err(io_error)?;
        let (be, encoding) = match bom {
            [0xfe, 0xff] => (true, b"UTF-16BE"),
            [0xff, 0xfe] => (false, b"UTF-16LE"),
            _ => return Err(Error::new("invalid byte order mark")),
        };
        return read_xml(
            super::utf16::Utf16::new(input, be),
            l,
            fragment,
            delivery,
            Some(encoding),
        );
    }
    read_xml(input, l, fragment, delivery, None)
}
fn read_xml(
    input: impl BufRead,
    l: Limits,
    fragment: Option<Version>,
    mut delivery: Delivery<'_, '_>,
    transcoded: Option<&[u8]>,
) -> Result<(Node, usize, usize)> {
    let mut reader = NsReader::from_reader(input.take(u64::MAX));
    reader.config_mut().expand_empty_elements = true;
    reader.config_mut().check_comments = true;
    let mut buf = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut root = None;
    let mut decl = false;
    let mut latin = false;
    let (mut records, mut extensions) = (0usize, 0usize);
    let mut b = Budget::default();
    loop {
        let start = reader.buffer_position();
        let mut path = stack.last().map_or("/", Frame::path);
        let bounded = fragment.is_some() || stack.len() >= 2;
        let remaining = if bounded {
            l.record_bytes.saturating_sub(start - b.start)
        } else {
            u64::MAX
        };
        let cap = remaining.min(l.token_bytes);
        reader.get_mut().set_limit(cap.saturating_add(1));
        buf.clear();
        let step = (|| -> Result<bool> {
            let ev = reader
                .read_event_into(&mut buf)
                .map_err(|e| Error::new(format!("XML: {e}")))?;
            if reader.buffer_position() - start > cap {
                return Err(Error::new("record or token byte limit"));
            }
            match ev {
                Event::Empty(_) => return Err(Error::new("unexpanded empty element")),
                Event::Decl(e) => {
                    if decl || start != 0 || !stack.is_empty() || root.is_some() {
                        return Err(Error::new("misplaced declaration"));
                    }
                    if !syntax::attributes(&e[3..], true) {
                        return Err(Error::new("malformed XML declaration"));
                    }
                    if e.version().map_err(|_| Error::new("declaration"))?.as_ref() != b"1.0" {
                        return Err(Error::new("XML 1.0 required"));
                    }
                    if let Some(enc) = e.encoding() {
                        let enc = enc.map_err(|_| Error::new("invalid encoding declaration"))?;
                        if let Some(order) = transcoded {
                            if !enc.eq_ignore_ascii_case(order)
                                && !enc.eq_ignore_ascii_case(b"UTF-16")
                            {
                                return Err(Error::new(
                                    "encoding conflicts with UTF-16 byte order mark",
                                ));
                            }
                        } else {
                            latin = enc.eq_ignore_ascii_case(b"iso-8859-1");
                            if !latin
                                && !enc.eq_ignore_ascii_case(b"utf-8")
                                && !enc.eq_ignore_ascii_case(b"utf8")
                            {
                                return Err(Error::new("unsupported encoding"));
                            }
                        }
                    }
                    decl = true;
                }
                Event::Start(e) => {
                    if root.is_some() {
                        return Err(Error::new("multiple roots"));
                    }
                    if stack.len() >= l.depth {
                        return Err(Error::new("nesting limit"));
                    }
                    if stack.len() == 1 && fragment.is_none() {
                        b = Budget {
                            start,
                            ..Default::default()
                        };
                        if reader.buffer_position() - start > l.record_bytes {
                            return Err(Error::new("record byte limit"));
                        }
                    }
                    b.nodes += 1;
                    if b.nodes > l.nodes {
                        return Err(Error::new("record node limit"));
                    }
                    let n = name(e.name().as_ref(), reader.resolve_element(e.name()).0, latin)?;
                    b.charge(
                        n.qualified.len() + n.namespace.as_ref().map_or(0, String::len),
                        l,
                    )?;
                    let attrs = attributes(&e, &reader, latin, l, &mut b)?;
                    let nested = stack.len() >= 2;
                    let rule = if let Some(parent) = stack.last_mut() {
                        delivery
                            .structural(parent.select(&n), nested, path, start)?
                            .flatten()
                    } else {
                        Some(root_rule(&n, &attrs, fragment)?)
                    };
                    if let Some(r) = rule {
                        path = r.path
                    }
                    let node = Node {
                        offset: std::num::NonZeroU64::new(start.saturating_add(1)),
                        inherited_language: if stack.len() == 1 && fragment.is_none() {
                            stack[0].node.attribute("xml:lang").map(Box::from)
                        } else {
                            None
                        },
                        rule,
                        name: n,
                        attrs,
                        parts: Vec::new(),
                    };
                    delivery.structural(validate_attrs(&node), !stack.is_empty(), path, start)?;
                    stack.push(Frame {
                        node,
                        slot: 0,
                        seen: false,
                        text_len: 0,
                    });
                }
                Event::Text(t) => {
                    if t.as_ref().windows(3).any(|x| x == b"]]>") {
                        return Err(Error::new("unescaped CDATA terminator"));
                    }
                    text(
                        &mut stack,
                        &characters(t.as_ref(), latin)?,
                        l,
                        &mut b,
                        &mut delivery,
                        start,
                    )?
                }
                Event::CData(t) => {
                    if stack.is_empty() {
                        return Err(Error::new("CDATA outside root"));
                    }
                    text(
                        &mut stack,
                        &characters(t.as_ref(), latin)?,
                        l,
                        &mut b,
                        &mut delivery,
                        start,
                    )?
                }
                Event::GeneralRef(r) => {
                    if stack.is_empty() {
                        return Err(Error::new("reference outside root"));
                    }
                    if let Some(c) = r
                        .resolve_char_ref()
                        .map_err(|_| Error::new("bad character reference"))?
                    {
                        text(&mut stack, &c.to_string(), l, &mut b, &mut delivery, start)?
                    } else {
                        let key = r.decode().map_err(|_| Error::new("entity"))?;
                        text(
                            &mut stack,
                            quick_xml::escape::resolve_xml_entity(&key)
                                .ok_or_else(|| Error::new("unknown entity"))?,
                            l,
                            &mut b,
                            &mut delivery,
                            start,
                        )?
                    }
                }
                Event::End(_) => {
                    let frame = stack.pop().ok_or_else(|| Error::new("unexpected close"))?;
                    delivery.structural(frame.check(), !stack.is_empty(), path, start)?;
                    let item = frame.node;
                    if stack.len() == 1 && fragment.is_none() {
                        if item.rule.is_some() {
                            records += 1
                        } else {
                            extensions += 1
                        }
                        if let Some(f) = delivery.visitor.as_mut() {
                            let event = if let Some(error) = delivery.violation.take() {
                                Inspected::Rejected {
                                    ordinal: records,
                                    identifier: identifier(&item).map(str::to_owned),
                                    error,
                                }
                            } else if item.rule.is_some() {
                                Inspected::Record {
                                    ordinal: records,
                                    node: item,
                                }
                            } else {
                                Inspected::Extension(item)
                            };
                            f(&stack[0].node.attrs, event)?;
                            return Ok(false);
                        }
                    }
                    if let Some(parent) = stack.last_mut() {
                        parent.node.push(Content::Child(item))
                    } else {
                        root = Some(item)
                    }
                }
                Event::DocType(_) => return Err(Error::new("DOCTYPE forbidden")),
                Event::PI(p) => {
                    let target = decode(p.target(), latin)?;
                    if !lexical::qname(&target)
                        || target.eq_ignore_ascii_case("xml")
                        || !decode(p.content(), latin)?.chars().all(lexical::xml_char)
                    {
                        return Err(Error::new("invalid processing instruction"));
                    }
                }
                Event::Comment(c) => {
                    if !decode(c.as_ref(), latin)?.chars().all(lexical::xml_char) {
                        return Err(Error::new("invalid comment"));
                    }
                }
                Event::Eof => {
                    if !stack.is_empty() || root.is_none() {
                        return Err(Error::new("unexpected EOF"));
                    }
                    return Ok(true);
                }
            }
            Ok(false)
        })();
        match step {
            Ok(true) => return Ok((root.expect("completed root"), records, extensions)),
            Ok(false) => {}
            Err(mut e) => {
                e.path = path.to_owned();
                e.offset = start;
                return Err(e);
            }
        }
    }
}
/// Collect a complete wrapper document. Use `visit` for large files.
pub fn parse(input: impl BufRead, limits: Limits) -> Result<Node> {
    run(
        input,
        limits,
        None,
        Delivery {
            visitor: None,
            inspect: false,
            violation: None,
        },
    )
    .map(|v| v.0)
}
/// Accept a standalone activity, organisation, transaction or activity budget with explicit schema version.
pub fn parse_fragment(input: impl BufRead, version: Version, limits: Limits) -> Result<Node> {
    run(
        input,
        limits,
        Some(version),
        Delivery {
            visitor: None,
            inspect: false,
            violation: None,
        },
    )
    .map(|v| v.0)
}
/// Deliver each direct record or foreign child once. A successful return certifies clean EOF.
/// A callback can stage data. Commit it only after this call and integrity verification succeed.
pub fn visit(
    input: impl BufRead,
    limits: Limits,
    mut visitor: impl FnMut(&[Attribute], Node) -> Result<()>,
) -> Result<Header> {
    let mut deliver = |attrs: &[Attribute], item| match item {
        Inspected::Record { node, .. } | Inspected::Extension(node) => visitor(attrs, node),
        Inspected::Rejected { error, .. } => Err(error),
    };
    let (node, records, extensions) = run(
        input,
        limits,
        None,
        Delivery {
            visitor: Some(&mut deliver),
            inspect: false,
            violation: None,
        },
    )?;
    Ok(Header {
        version: node.rule.expect("document").version,
        wrapper: node.name.qualified,
        attributes: node.attrs,
        records,
        extensions,
    })
}

use crate::syntax::{self, valid_declaration};
#[cfg(feature = "json")]
use crate::syntax::{XML, XMLNS};
#[cfg(feature = "json")]
#[path = "json.rs"]
pub mod json;

/// Opt in to record-level inspection. Continue only across well-formed but
/// structurally invalid records. A fatal error invalidates the entire scan,
/// including prior callbacks. Retain the source and stage effects until EOF.
pub fn inspect(
    input: impl BufRead,
    limits: Limits,
    mut visitor: impl FnMut(&[Attribute], Inspected) -> Result<()>,
) -> Result<Inspection> {
    let mut rejected = 0;
    let mut deliver = |attrs: &[Attribute], item| {
        rejected += usize::from(matches!(item, Inspected::Rejected { .. }));
        visitor(attrs, item)
    };
    let (node, records, extensions) = run(
        input,
        limits,
        None,
        Delivery {
            visitor: Some(&mut deliver),
            inspect: true,
            violation: None,
        },
    )?;
    Ok(Inspection {
        header: Header {
            version: node.rule.expect("document").version,
            wrapper: node.name.qualified,
            attributes: node.attrs,
            records,
            extensions,
        },
        rejected,
    })
}
