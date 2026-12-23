// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![doc=include_str!("../README.md")]

/// The version of this crate, for provenance records.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

mod encoding;
mod project;
mod syntax;
mod utf16;
use encoding::Input;
use iati_types::{Activity, FieldError, NaiveDate, Organisation};
use project::{Builder, Node};
use quick_xml::{NsReader, events::Event, name::ResolveResult};
use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Take},
    path::Path,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ParseError {
    /// Where reading stopped. The text names the record and transaction only
    /// when the failure lies inside one.
    #[error("{}", located(.source_name, *.offset, .path, .id.as_deref(), *.ordinal, *.transaction, .cause))]
    At {
        source_name: String,
        offset: u64,
        path: String,
        id: Option<String>,
        ordinal: usize,
        transaction: usize,
        #[source]
        cause: Box<ParseError>,
    },
    #[error("XML: {0}")]
    Xml(#[from] quick_xml::Error),
    #[error("attribute: {0}")]
    Attr(#[from] quick_xml::events::attributes::AttrError),
    #[error("encoding: {0}")]
    Encoding(#[from] quick_xml::encoding::EncodingError),
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    #[error("missing {0}")]
    Missing(&'static str),
    #[error("duplicate {0}")]
    Duplicate(&'static str),
    #[error("unsupported {0}")]
    Unsupported(String),
    #[error("malformed XML: {0}")]
    Invalid(&'static str),
    #[error("reader limit: {0}")]
    Limit(&'static str),
    #[error(transparent)]
    Field(#[from] FieldError),
}
pub type Result<T> = std::result::Result<T, ParseError>;

fn located(
    source: &str,
    offset: u64,
    path: &str,
    id: Option<&str>,
    ordinal: usize,
    transaction: usize,
    cause: &ParseError,
) -> String {
    use std::fmt::Write;
    let mut text = String::new();
    if !source.is_empty() {
        let _ = write!(text, "{source}: ");
    }
    let _ = write!(text, "byte {offset}");
    if !path.is_empty() {
        let _ = write!(text, " at {path}");
    }
    match id {
        Some(id) => {
            let _ = write!(text, ", record {ordinal} ({id})");
        }
        None if !path.is_empty() => {
            let _ = write!(text, ", record {ordinal}");
        }
        None => {}
    }
    // The field counts the transactions read so far plus one, wherever reading
    // stopped. Name it only when the fault is inside a transaction element.
    if transaction > 0 && path.split('/').any(|part| part == "transaction") {
        let _ = write!(text, ", transaction {transaction}");
    }
    let _ = write!(text, ": {cause}");
    text
}

#[derive(Clone, Debug)]
pub struct Options {
    pub max_depth: usize,
    pub max_token: u64,
    pub max_record: u64,
    pub max_text: usize,
    pub max_transactions: usize,
    pub legacy: bool,
    pub strict: bool,
    pub as_of: Option<NaiveDate>,
    pub extended: bool,
    pub source: String,
    /// Leave out a record whose content cannot be accepted and read on.
    ///
    /// The default refuses the whole document at the first such record. With this
    /// set, the reader checks the rest of that record for well-formed XML, yields
    /// [`Record::Omitted`] with the reason and continues with the next record.
    /// Only a fault in what a record says can be passed over: a missing date, an
    /// invalid number, a repeated field. Malformed XML, a document that ends early
    /// and every reader limit still stop the whole document, because the place
    /// where a record ends can then no longer be trusted. A result that omitted
    /// anything is incomplete: [`Document::complete`] stays false and
    /// [`Document::omitted_count`] says how many records are missing.
    pub recover: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            max_depth: 96,
            max_token: 4 << 20,
            max_record: 64 << 20,
            max_text: 2 << 20,
            max_transactions: 250_000,
            legacy: false,
            strict: false,
            as_of: None,
            extended: false,
            source: "input".into(),
            recover: false,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub root: String,
    pub version: String,
    pub generated: Option<String>,
    pub foreign_elements: usize,
    pub activity_count: usize,
    pub organisation_count: usize,
    /// Present name narratives can have empty text in schema-valid reports.
    pub unnamed_organisations: usize,
    /// True once the document has ended cleanly and no record was left out.
    pub complete: bool,
    /// Records left out under [`Options::recover`]. Always zero otherwise.
    pub omitted_count: usize,
    /// True once the document has ended cleanly, whether or not records were
    /// left out. A reader that counts omissions uses this to tell a whole
    /// document from one that was cut short.
    pub ended: bool,
}
#[derive(Debug)]
pub enum Record {
    Activity(Box<Activity>),
    Organisation(Organisation),
    /// A record left out under [`Options::recover`]. Count it and report it.
    Omitted(Box<Omitted>),
}
/// Which kind of record an element holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordKind {
    Activity,
    Organisation,
}
/// A record that was read to its end and left out of the result.
#[derive(Debug)]
pub struct Omitted {
    pub kind: RecordKind,
    /// One-based position among all records of the document, omitted ones included.
    pub ordinal: usize,
    /// The identifier, when it had been read before the fault.
    pub identifier: Option<String>,
    /// Why the record was left out and where the fault lies.
    pub error: ParseError,
}
pub struct Records<R: BufRead> {
    reader: NsReader<Take<Input<R>>>,
    buf: Vec<u8>,
    stack: Vec<Node>,
    builder: Builder,
    meta: Document,
    options: Options,
    done: bool,
    record_at: Option<u64>,
    single: bool,
    only_activities: bool,
    decl: bool,
    /// Why the current record is being passed over, while it is.
    skipping: Option<ParseError>,
    /// The identifier of that record, when it follows the fault.
    skipped_id: Option<String>,
    /// Depth of the element stack outside the current record.
    record_depth: usize,
    record_kind: RecordKind,
}
/// Read activity and organisation records from XML.
///
/// The input may be UTF-8 or UTF-16 with a byte order mark. Any other encoding
/// is refused by name. Offsets in errors count bytes of the UTF-8 form.
pub fn records<R: BufRead>(input: R, options: Options) -> Records<R> {
    let mut reader = NsReader::from_reader(Input::new(input).take(u64::MAX));
    let c = reader.config_mut();
    c.expand_empty_elements = true;
    c.check_comments = true;
    Records {
        reader,
        buf: Vec::new(),
        stack: vec![],
        builder: Builder::default(),
        meta: Document::default(),
        options,
        done: false,
        record_at: None,
        single: false,
        only_activities: false,
        decl: false,
        skipping: None,
        skipped_id: None,
        record_depth: 0,
        record_kind: RecordKind::Activity,
    }
}
fn check_chars(s: &str) -> Result<()> {
    if s.chars().any(|c| {
        c < ' ' && !matches!(c, '\n' | '\r' | '\t') || matches!(c, '\u{fffe}' | '\u{ffff}')
    }) {
        return Err(ParseError::Invalid("illegal XML character"));
    }
    Ok(())
}
/// Add character data to the open element. `Err` is a fault of the document.
/// `Ok(Some(_))` is a fault in what that element may hold.
fn append(stack: &mut [Node], value: &str, max: usize) -> Result<Option<ParseError>> {
    check_chars(value)?;
    if let Some(f) = stack.last_mut() {
        if f.scalar() {
            if value.len().saturating_add(f.text.len()) > max {
                return Err(ParseError::Limit("text"));
            }
            f.text.push_str(value);
        } else if !f.ignored
            && matches!(
                f.name,
                "iati-activities"
                    | "iati-organisations"
                    | "iati-activity"
                    | "iati-organisation"
                    | "transaction"
                    | "transaction-type"
                    | "transaction-date"
            )
            && !value.trim_matches([' ', '\t', '\r', '\n']).is_empty()
        {
            return Ok(Some(ParseError::Invalid("text in element-only content")));
        }
    } else if !value.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
        return Err(ParseError::Invalid("text outside root"));
    }
    Ok(None)
}
impl<R: BufRead> Records<R> {
    pub fn document(&self) -> &Document {
        &self.meta
    }
    pub fn offset(&self) -> u64 {
        self.reader.buffer_position()
    }
    /// One-based position of the record being read, or of the next one.
    fn ordinal(&self) -> usize {
        self.meta.activity_count + self.meta.organisation_count + self.meta.omitted_count + 1
    }
    /// Say where reading stands, for an error raised there.
    fn located(&self, cause: ParseError) -> ParseError {
        ParseError::At {
            source_name: self.options.source.clone(),
            offset: self.offset(),
            path: self
                .stack
                .iter()
                .map(|n| n.name)
                .collect::<Vec<_>>()
                .join("/"),
            id: self.builder.identifier(),
            ordinal: self.ordinal(),
            transaction: self.builder.tx_number(),
            cause: Box::new(cause),
        }
    }
    /// Decide whether a fault in what a record says may be passed over. `Ok` holds
    /// the located fault to report with the omitted record. `Err` stops the document.
    fn passable(&self, fault: ParseError) -> Result<ParseError> {
        if self.options.recover
            && self.record_at.is_some()
            && !matches!(fault, ParseError::Limit(_))
        {
            Ok(self.located(fault))
        } else {
            Err(fault)
        }
    }
    /// Act on a fault in what the open element may hold. The first one decides
    /// why a record is passed over. Later ones in the same record are not looked for.
    fn content(&mut self, fault: Option<ParseError>) -> Result<()> {
        if let Some(fault) = fault
            && self.skipping.is_none()
        {
            self.skipping = Some(self.passable(fault)?);
        }
        Ok(())
    }
    fn next_record(&mut self) -> Result<Option<Record>> {
        loop {
            self.buf.clear();
            let start = self.offset();
            let remaining = self.record_at.map_or(u64::MAX, |a| {
                self.options.max_record.saturating_sub(start - a)
            });
            let limit = self.options.max_token.min(remaining);
            self.reader.get_mut().set_limit(limit.saturating_add(1));
            let ev = match self.reader.read_event_into(&mut self.buf) {
                Ok(ev) => ev,
                // Input cut off by the limit reads as a syntax error. Name the limit.
                Err(_) if self.reader.get_ref().limit() == 0 => {
                    return Err(ParseError::Limit("token or record bytes"));
                }
                Err(e) => return Err(encoding::named(e)),
            };
            let end = self.reader.buffer_position();
            if end - start > limit {
                return Err(ParseError::Limit("token or record bytes"));
            }
            match ev {
                Event::Decl(e) => {
                    if self.decl || start != 0 || !self.meta.root.is_empty() {
                        return Err(ParseError::Invalid("misplaced declaration"));
                    }
                    if !syntax::attributes(&e[3..], true) {
                        return Err(ParseError::Invalid("malformed XML declaration"));
                    }
                    self.decl = true;
                    if e.version()
                        .map_err(|_| ParseError::Invalid("missing XML version"))?
                        .as_ref()
                        != b"1.0"
                    {
                        return Err(ParseError::Unsupported("XML version".into()));
                    }
                    if let Some(enc) = e.encoding() {
                        let enc = enc?;
                        let named = |problem: &str| {
                            ParseError::Unsupported(format!(
                                "encoding {}{problem}",
                                String::from_utf8_lossy(&enc)
                            ))
                        };
                        if let Some(order) = self.reader.get_ref().get_ref().utf16() {
                            if !enc.eq_ignore_ascii_case(order.as_bytes())
                                && !enc.eq_ignore_ascii_case(b"UTF-16")
                            {
                                return Err(named(
                                    " declared in input that carries a UTF-16 byte order mark",
                                ));
                            }
                        } else if enc.len() >= 6 && enc[..6].eq_ignore_ascii_case(b"UTF-16") {
                            return Err(named(" without a byte order mark"));
                        } else if !enc.eq_ignore_ascii_case(b"utf-8")
                            && !enc.eq_ignore_ascii_case(b"utf8")
                        {
                            return Err(named(
                                ". This reader accepts UTF-8 and UTF-16 with a byte order mark",
                            ));
                        }
                    }
                }
                Event::DocType(_) => return Err(ParseError::Invalid("DOCTYPE")),
                Event::Start(e) => {
                    if self.stack.len() >= self.options.max_depth {
                        return Err(ParseError::Limit("depth"));
                    }
                    if !syntax::attributes(e.attributes_raw(), false)
                        || !std::str::from_utf8(e.name().as_ref()).is_ok_and(syntax::qname)
                    {
                        return Err(ParseError::Invalid("attribute syntax or QName"));
                    }
                    let (ns, local) = self.reader.resolve_element(e.name());
                    let foreign = match ns {
                        ResolveResult::Bound(_) => true,
                        ResolveResult::Unbound => false,
                        _ => return Err(ParseError::Invalid("undeclared namespace")),
                    };
                    let name = std::str::from_utf8(local.as_ref())
                        .map_err(|_| ParseError::Invalid("name"))?;
                    let mut node = Node::new(name, &self.stack, foreign);
                    if foreign {
                        self.meta.foreign_elements += 1
                    }
                    let mut expanded = std::collections::BTreeSet::new();
                    for (index, attr) in e.attributes().with_checks(false).enumerate() {
                        if index >= 2048 {
                            return Err(ParseError::Limit("attribute count"));
                        }
                        let attr = attr?;
                        let k = std::str::from_utf8(attr.key.0)
                            .map_err(|_| ParseError::Invalid("attribute name"))?;
                        if !syntax::qname(k) || attr.value.contains(&b'<') {
                            return Err(ParseError::Invalid("attribute"));
                        }
                        let v = syntax::attribute(
                            std::str::from_utf8(&attr.value)
                                .map_err(|_| ParseError::Invalid("attribute encoding"))?,
                        )
                        .map_err(|_| ParseError::Invalid("attribute reference"))?;
                        let (ns, key) = if k == "xmlns" || k.starts_with("xmlns:") {
                            if !syntax::valid_declaration(k, &v) {
                                return Err(ParseError::Invalid("invalid namespace declaration"));
                            }
                            (std::borrow::Cow::Borrowed(syntax::XMLNS), k)
                        } else {
                            match self.reader.resolve_attribute(attr.key).0 {
                                ResolveResult::Unknown(_) => {
                                    return Err(ParseError::Invalid(
                                        "undeclared attribute namespace",
                                    ));
                                }
                                ResolveResult::Unbound => (std::borrow::Cow::Borrowed(""), k),
                                ResolveResult::Bound(uri) => {
                                    let raw = std::str::from_utf8(uri.as_ref())
                                        .map_err(|_| ParseError::Invalid("namespace"))?;
                                    let ns = syntax::attribute(raw)
                                        .map_err(|_| ParseError::Invalid("namespace reference"))?;
                                    if ns.len() > 4096 {
                                        return Err(ParseError::Limit("namespace URI"));
                                    }
                                    (
                                        std::borrow::Cow::Owned(ns.into_owned()),
                                        k.rsplit(':').next().unwrap(),
                                    )
                                }
                            }
                        };
                        if !expanded.insert((ns, key)) {
                            return Err(ParseError::Invalid("duplicate expanded attribute"));
                        }
                        check_chars(&v)?;
                        if v.len() > self.options.max_text {
                            return Err(ParseError::Limit("attribute length"));
                        }
                        if k == "xml:lang" {
                            if v.len() > 255 {
                                return Err(ParseError::Limit("language tag"));
                            }
                            node.lang = Some(v.to_string())
                        }
                        if !node.ignored {
                            node.add_attribute(k, &v);
                        }
                    }
                    if self.stack.is_empty() {
                        if !self.meta.root.is_empty() {
                            return Err(ParseError::Invalid("multiple roots"));
                        }
                        let frag = matches!(name, "iati-activity" | "iati-organisation");
                        if foreign
                            || !matches!(
                                name,
                                "iati-activity"
                                    | "iati-activities"
                                    | "iati-organisation"
                                    | "iati-organisations"
                            )
                            || (self.single && name != "iati-activity")
                            || (self.only_activities && name.starts_with("iati-org"))
                        {
                            return Err(ParseError::Unsupported(format!("root {name}")));
                        }
                        let version = if frag {
                            node.attr("version").unwrap_or("2.03")
                        } else {
                            node.need("version")?
                        };
                        if !(version == "2.03"
                            || self.options.legacy && matches!(version, "2.02" | "2.01"))
                        {
                            // Version 1 used other codes and structures. Nothing here maps them.
                            let accepted = if self.options.legacy {
                                "2.01, 2.02 and 2.03"
                            } else {
                                "2.03, and 2.01 and 2.02 with the legacy option"
                            };
                            return Err(ParseError::Unsupported(format!(
                                "version {version}. This reader accepts IATI {accepted}"
                            )));
                        }
                        self.meta.root = name.to_string();
                        self.meta.version = version.to_string();
                        self.meta.generated = node.owned("generated-datetime");
                    } else if let Some(parent) = self.stack.last() {
                        // The interned name no longer borrows the read buffer.
                        let name = node.name;
                        // A record inside a record leaves no boundary to trust, so it
                        // stops the document whether or not records may be passed over.
                        let nested = !node.ignored
                            && matches!(name, "iati-activity" | "iati-organisation")
                            && self.record_at.is_some();
                        if parent.scalar() && self.skipping.is_none() {
                            let fault = ParseError::Invalid("nested markup in scalar");
                            if nested {
                                return Err(fault);
                            }
                            self.skipping = Some(self.passable(fault)?);
                        }
                        if !node.ignored
                            && ((parent.name == "iati-activities" && name != "iati-activity")
                                || (parent.name == "iati-organisations"
                                    && name != "iati-organisation")
                                || nested)
                        {
                            return Err(ParseError::Invalid("unexpected child or nested record"));
                        }
                    }
                    let name = node.name;
                    if !node.ignored && matches!(name, "iati-activity" | "iati-organisation") {
                        self.record_at = Some(start);
                        self.record_depth = self.stack.len();
                        self.record_kind = if name == "iati-activity" {
                            RecordKind::Activity
                        } else {
                            RecordKind::Organisation
                        };
                        if end - start > self.options.max_record {
                            return Err(ParseError::Limit("record bytes"));
                        }
                        self.builder = Builder::default();
                    }
                    // A record being passed over is still checked as XML, but no
                    // longer interpreted.
                    if self.skipping.is_none()
                        && let Err(fault) = self.builder.start(&node, &self.stack, &self.options)
                    {
                        self.skipping = Some(self.passable(fault)?);
                    }
                    self.stack.push(node);
                }
                Event::Text(t) => {
                    if t.as_ref().contains(&b'>') && t.as_ref().windows(3).any(|v| v == b"]]>") {
                        return Err(ParseError::Invalid("CDATA terminator in text"));
                    }
                    let fault =
                        append(&mut self.stack, &t.xml10_content()?, self.options.max_text)?;
                    self.content(fault)?
                }
                Event::CData(t) => {
                    if self.stack.is_empty() {
                        return Err(ParseError::Invalid("CDATA outside root"));
                    }
                    let fault =
                        append(&mut self.stack, &t.xml10_content()?, self.options.max_text)?;
                    self.content(fault)?
                }
                Event::GeneralRef(r) => {
                    if self.stack.is_empty() {
                        return Err(ParseError::Invalid("reference outside root"));
                    }
                    let fault = if let Some(c) = r.resolve_char_ref()? {
                        append(&mut self.stack, &c.to_string(), self.options.max_text)?
                    } else {
                        let n = r.decode()?;
                        let s = quick_xml::escape::resolve_xml_entity(&n)
                            .ok_or(ParseError::Invalid("unknown entity"))?;
                        append(&mut self.stack, s, self.options.max_text)?
                    };
                    self.content(fault)?
                }
                Event::End(_) => {
                    let node = self
                        .stack
                        .last()
                        .ok_or(ParseError::Invalid("unmatched close"))?;
                    let record = if self.skipping.is_some() {
                        // Name the record in the report even when its identifier
                        // comes after the fault.
                        if self.stack.len() == self.record_depth + 2
                            && !node.ignored
                            && matches!(node.name, "iati-identifier" | "organisation-identifier")
                            && self.skipped_id.is_none()
                        {
                            self.skipped_id = Some(node.text.trim().to_owned())
                                .filter(|id| !id.is_empty() && id.len() <= 4096);
                        }
                        None
                    } else {
                        match self.builder.finish(node, &self.options) {
                            Ok(record) => record,
                            Err(fault) => {
                                self.skipping = Some(self.passable(fault)?);
                                None
                            }
                        }
                    };
                    self.stack.pop();
                    if self.skipping.is_some() && self.stack.len() == self.record_depth {
                        // The record closed where well-formed XML says it does.
                        let mut error = self.skipping.take().expect("checked above");
                        let later = self.skipped_id.take();
                        let identifier = match &mut error {
                            ParseError::At { id, .. } => {
                                if id.is_none() {
                                    *id = later;
                                }
                                id.clone()
                            }
                            _ => later,
                        };
                        let ordinal = self.ordinal();
                        self.record_at = None;
                        self.builder = Builder::default();
                        self.meta.omitted_count += 1;
                        return Ok(Some(Record::Omitted(Box::new(Omitted {
                            kind: self.record_kind,
                            ordinal,
                            identifier,
                            error,
                        }))));
                    }
                    if let Some(record) = record {
                        self.record_at = None;
                        match &record {
                            Record::Activity(_) => self.meta.activity_count += 1,
                            Record::Organisation(org) => {
                                self.meta.organisation_count += 1;
                                self.meta.unnamed_organisations +=
                                    usize::from(org.names.iter().all(|n| n.text.is_empty()));
                            }
                            Record::Omitted(_) => {}
                        }
                        return Ok(Some(record));
                    }
                }
                Event::Eof => {
                    if !self.stack.is_empty() {
                        return Err(ParseError::Invalid("premature EOF"));
                    }
                    if self.meta.activity_count
                        + self.meta.organisation_count
                        + self.meta.omitted_count
                        == 0
                    {
                        return Err(ParseError::Missing("record"));
                    }
                    // A result that passed over a record is never a complete one.
                    self.meta.ended = true;
                    self.meta.complete = self.meta.omitted_count == 0;
                    return Ok(None);
                }
                Event::PI(pi) => {
                    if pi.target().eq_ignore_ascii_case(b"xml") {
                        return Err(ParseError::Invalid("reserved processing instruction"));
                    }
                    check_chars(self.reader.decoder().decode(&pi)?.as_ref())?;
                }
                Event::Comment(t) => check_chars(&t.decode()?)?,
                Event::Empty(_) => return Err(ParseError::Invalid("unexpected empty event")),
            }
        }
    }
}
impl<R: BufRead> Iterator for Records<R> {
    type Item = Result<Record>;
    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.next_record() {
            Ok(Some(r)) => Some(Ok(r)),
            Ok(None) => {
                self.done = true;
                None
            }
            Err(e) => {
                self.done = true;
                Some(Err(self.located(e)))
            }
        }
    }
}
pub struct Activities<R: BufRead>(Records<R>);
impl<R: BufRead> Activities<R> {
    pub fn document(&self) -> &Document {
        self.0.document()
    }
    pub fn offset(&self) -> u64 {
        self.0.offset()
    }
}
impl<R: BufRead> Iterator for Activities<R> {
    type Item = Result<Activity>;
    /// Under [`Options::recover`] an omitted record is passed over here. It is
    /// counted in [`Document::omitted_count`]. Use [`records`] to see each reason.
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            return match self.0.next()? {
                Ok(Record::Activity(a)) => Some(Ok(*a)),
                Ok(Record::Omitted(_)) => continue,
                Ok(Record::Organisation(_)) => {
                    Some(Err(ParseError::Unsupported("organisation".into())))
                }
                Err(e) => Some(Err(e)),
            };
        }
    }
}
pub fn with_options<R: BufRead>(input: R, opts: Options) -> Activities<R> {
    let mut r = records(input, opts);
    r.only_activities = true;
    Activities(r)
}
pub fn activities<R: BufRead>(input: R) -> Activities<R> {
    with_options(input, Options::default())
}
pub fn open(path: impl AsRef<Path>) -> Result<Activities<BufReader<File>>> {
    let path = path.as_ref();
    Ok(with_options(
        BufReader::new(File::open(path)?),
        Options {
            source: path.display().to_string(),
            ..Options::default()
        },
    ))
}
pub fn parse_activity(xml: &str) -> Result<Activity> {
    let mut rows = activities(xml.as_bytes());
    rows.0.single = true;
    let a = rows
        .next()
        .transpose()?
        .ok_or(ParseError::Missing("activity"))?;
    if rows.next().transpose()?.is_some() {
        return Err(ParseError::Invalid("more than one activity"));
    }
    Ok(a)
}
pub fn parse_activities(xml: &str) -> Result<Vec<Activity>> {
    activities(xml.as_bytes()).collect()
}

#[cfg(feature = "schema")]
mod schema;
#[cfg(feature = "schema")]
pub use schema::{from_schema, from_schema_with};
