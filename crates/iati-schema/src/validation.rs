// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Validation of structurally checked records. Source strings are never rewritten.
use crate::{Inherited, Kind, Node, Version, lexical};
use iati_codelists::{self as codes, Context, List, Resolution};
use iati_types::{CurrencyCode, NaiveDate, TxType, civil, decimal};
use std::collections::BTreeMap;
#[path="official.rs"]
#[rustfmt::skip]
mod official;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Mode {
    Strict,
    Permissive,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Layer {
    Codelist,
    Business,
    Financial,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Unchecked,
}
#[derive(Debug)]
pub struct Diagnostic {
    pub layer: Layer,
    pub severity: Severity,
    pub code: &'static str,
    pub message: &'static str,
    pub path: String,
    pub offset: Option<u64>,
    pub version: Version,
    pub occurrence: usize,
}
#[derive(Debug, Default)]
pub struct Report {
    pub issues: Vec<Diagnostic>,
    pub omitted: usize,
    pub errors: usize,
    pub unchecked: usize,
    /// Counts include findings omitted by the diagnostic cap, grouped by rule or list.
    pub counts: BTreeMap<(&'static str, &'static str), usize>,
}
impl Report {
    /// Permissive mode keeps usable records and their diagnostics. No mode repairs XML.
    pub fn accepts(&self, mode: Mode) -> bool {
        mode == Mode::Permissive || self.errors == 0
    }
    pub fn fully_checked(&self) -> bool {
        self.unchecked == 0
    }
}
pub struct Validator<'a> {
    /// Explicit reporting day for reproducible future-date checks.
    pub as_of: Option<NaiveDate>,
    pub limit: usize,
    pub external: Option<&'a dyn codes::ExternalVocabulary>,
}
impl Default for Validator<'_> {
    fn default() -> Self {
        Self {
            as_of: None,
            limit: 1024,
            external: None,
        }
    }
}
impl Validator<'_> {
    pub fn check(&self, node: &Node) -> Report {
        let mut report = Report::default();
        let mut occurrence = 0;
        self.walk(
            node,
            None,
            Inherited::default(),
            None,
            &mut occurrence,
            &mut report,
        );
        report
    }
    fn walk<'a>(
        &self,
        n: &'a Node,
        parent: Option<&'a Node>,
        ctx: Inherited<'a>,
        measure: Option<&'a str>,
        ordinal: &mut usize,
        out: &mut Report,
    ) {
        let Some(r) = n.rule() else { return };
        *ordinal += 1;
        let ctx = ctx.at(n);
        let measure = if r.name == "indicator" {
            n.attribute("measure")
        } else {
            measure
        };
        let mut check = Check {
            n,
            version: codes::Version::parse(r.version.as_str()).expect("compiled version"),
            v: r.version,
            ordinal: *ordinal,
            policy: self,
            out,
        };
        check.codelists(parent);
        check.business(parent, ctx, measure);
        for child in n.children() {
            self.walk(child, Some(n), ctx, measure, ordinal, out);
        }
    }
}
struct Check<'a, 'b> {
    n: &'a Node,
    version: codes::Version,
    v: Version,
    ordinal: usize,
    policy: &'b Validator<'b>,
    out: &'b mut Report,
}
use Layer::{Business, Codelist, Financial};
use Severity::{Error, Unchecked, Warning};
impl<'a> Check<'a, '_> {
    fn issue(
        &mut self,
        layer: Layer,
        severity: Severity,
        code: &'static str,
        message: &'static str,
        field: &str,
    ) {
        let out = &mut self.out;
        *out.counts.entry((code, message)).or_default() += 1;
        out.errors += usize::from(severity == Error);
        out.unchecked += usize::from(severity == Unchecked);
        if out.issues.len() >= self.policy.limit {
            out.omitted += 1;
            return;
        }
        let mut path = self.n.rule().unwrap().path.to_string();
        if !field.is_empty() {
            path.push('/');
            path.push_str(field);
        }
        out.issues.push(Diagnostic {
            layer,
            severity,
            code,
            message,
            path,
            offset: self.n.offset(),
            version: self.v,
            occurrence: self.ordinal,
        });
    }
    fn rule(&mut self, id: &str, message: &'static str) {
        if id == "allocation" {
            self.issue(Financial, Error, "allocation", message, "");
            return;
        }
        if let Some((code, warn)) = official::rule(self.v.as_str(), id) {
            self.issue(
                Business,
                if warn { Warning } else { Error },
                code,
                message,
                "",
            );
        }
    }
    fn codelists(&mut self, parent: Option<&Node>) {
        let n = self.n;
        let r = n.rule().unwrap();
        let mut field = |suffix: &str, raw: &str| {
            let path = format!("{}/{suffix}", r.path);
            let mut c = Context::new(self.version, &path);
            c.vocabulary = n.attribute("vocabulary");
            c.parent_vocabulary = parent.and_then(|p| p.attribute("vocabulary"));
            c.vocabulary_uri = n
                .attribute("vocabulary-uri")
                .or_else(|| parent.and_then(|p| p.attribute("vocabulary-uri")));
            let resolution = if let Some(provider) = self.policy.external {
                c.resolve_with(raw, provider)
            } else {
                c.resolve(raw)
            };
            match resolution {
                Resolution::Known(..) | Resolution::Unmapped => {}
                Resolution::Historical(..) => self.issue(
                    Codelist,
                    Warning,
                    "historical",
                    "Withdrawn or deprecated code",
                    suffix,
                ),
                Resolution::Unknown(List::Language)
                    if raw.is_empty()
                        || List::Language
                            .lookup(
                                self.version,
                                &raw.split('-').next().unwrap_or("").to_ascii_lowercase(),
                            )
                            .is_some() => {}
                Resolution::Unknown(l) => {
                    let closed = l
                        .catalog(self.version)
                        .is_some_and(|c| c.complete == Some(true));
                    self.issue(
                        Codelist,
                        if closed { Error } else { Unchecked },
                        "unknown",
                        l.name(),
                        suffix,
                    );
                }
                Resolution::AbsentExternal => self.issue(
                    Codelist,
                    Error,
                    "absent-external",
                    "Code absent from supplied vocabulary",
                    suffix,
                ),
                Resolution::Publisher => self.issue(
                    Codelist,
                    Unchecked,
                    "publisher",
                    "Publisher vocabulary requires local membership data",
                    suffix,
                ),
                Resolution::External => self.issue(
                    Codelist,
                    Unchecked,
                    "external",
                    "External vocabulary is not supplied",
                    suffix,
                ),
                Resolution::Supplied(x) => {
                    if matches!(
                        x.status,
                        codes::Status::Withdrawn | codes::Status::Deprecated
                    ) {
                        self.issue(
                            Codelist,
                            Warning,
                            "historical",
                            "Historical external code",
                            suffix,
                        );
                    }
                }
            }
        };
        for a in n.attributes() {
            if a.name.namespace.is_none() || a.name.qualified == "xml:lang" {
                field(&format!("@{}", a.name.qualified), &a.value);
            }
        }
        if r.name == "channel-code"
            && let Some(t) = n.text()
        {
            field("text()", t);
        }
    }
    fn check_date(&mut self, raw: &str, id: &'static str) {
        let Ok((d, _)) = civil(raw) else {
            self.issue(
                Business,
                Unchecked,
                id,
                "Date outside supported civil range",
                "",
            );
            return;
        };
        match self.policy.as_of {
            None => self.issue(
                Business,
                Unchecked,
                id,
                "Supply an as-of day for time-dependent checks",
                "",
            ),
            Some(today) if d > today => self.rule(id, "Date is in the future"),
            _ => {}
        }
    }
    fn business(&mut self, parent: Option<&Node>, ctx: Inherited<'a>, measure: Option<&str>) {
        let n = self.n;
        let name = n.rule().unwrap().name;
        let org = n.rule().unwrap().path.starts_with("/iati-organisations/");
        let p = parent.and_then(Node::rule).map(|r| r.name);
        if let Some(s) = n.attribute("last-updated-datetime") {
            self.check_date(
                s.split('T').next().unwrap_or(s),
                if org { "11.4.1" } else { "11.1.1" },
            );
        }
        if let Some(s) = n.attribute("percentage") {
            let (_, in_range) = percentage(s);
            if !in_range && (self.v == Version::V203 || s.trim().starts_with('-')) {
                let id = match (name, self.v == Version::V203) {
                    ("sector", true) => "12.3.1",
                    ("sector", false) => "12.3.2",
                    ("recipient-country" | "recipient-region", true) => "12.1.1",
                    ("recipient-country" | "recipient-region", false) => "12.1.2",
                    (_, true) => "12.2.1",
                    (_, false) => "12.2.2",
                };
                self.rule(id, "Percentage is outside the allowed range");
            }
        }
        match name {
            "iati-activity" => self.activity(),
            "transaction" => {
                self.aid("aid-type");
                if let Some(day) = n
                    .child("transaction-date")
                    .and_then(|t| t.attribute("iso-date"))
                {
                    self.check_date(day, "11.2.1");
                }
                if let Some(raw) = n
                    .child("transaction-type")
                    .and_then(|t| t.attribute("code"))
                    && !matches!(raw.parse::<TxType>(),Ok(k) if !matches!(k,TxType::Unknown(_)))
                {
                    self.issue(
                        Financial,
                        Error,
                        "type",
                        "Unknown transaction type",
                        "transaction-type/@code",
                    );
                }
            }
            "iati-identifier" | "organisation-identifier" => {
                if let Some(id) = n.text() {
                    if id.trim().is_empty() {
                        self.issue(Financial, Error, "empty", "Empty identifier", "");
                    }
                    if id.trim() != id {
                        self.issue(
                            Financial,
                            Warning,
                            "normalisation",
                            "Projection trims identifier whitespace",
                            "",
                        );
                    }
                    self.identifier(
                        id,
                        if org { "1.12.1" } else { "1.3.1" },
                        Some(if org { "1.12.13" } else { "1.3.13" }),
                    );
                }
            }
            "reporting-org" => {
                if let Some(id) = n.attribute("ref") {
                    self.identifier(
                        id,
                        if org { "1.18.1" } else { "1.14.1" },
                        Some(if org { "1.18.13" } else { "1.14.13" }),
                    );
                    if !id.match_indices('-').any(|(i, _)| {
                        List::OrganisationRegistrationAgency
                            .lookup(self.version, &id[..i])
                            .is_some()
                    }) && !id.starts_with("XI-IATI-")
                    {
                        self.rule(
                            if org { "1.18.8" } else { "1.14.8" },
                            "Unrecognised organisation registry prefix",
                        );
                    }
                }
            }
            "related-activity" | "recipient-org" | "other-identifier" => {
                if let Some(id) = n.attribute("ref") {
                    match (name, n.attribute("type")) {
                        ("related-activity", _) => self.identifier(id, "1.7.1", None),
                        ("recipient-org", _) => self.identifier(id, "1.17.1", None),
                        (_, Some("B1")) => self.identifier(id, "1.16.1", None),
                        (_, Some("A3")) => self.identifier(id, "1.6.1", None),
                        _ => {}
                    }
                }
            }
            "provider-org" | "receiver-org" | "participating-org" | "owner-org" => {
                let (required, space, pattern, attr, aid) = match name {
                    "provider-org" => (
                        "6.9.1",
                        "1.10.1",
                        "1.10.13",
                        "provider-activity-id",
                        "1.4.1",
                    ),
                    "receiver-org" => (
                        "6.9.2",
                        "1.15.1",
                        "1.15.13",
                        "receiver-activity-id",
                        "1.5.1",
                    ),
                    "participating-org" => ("6.10.1", "1.8.1", "1.8.13", "activity-id", "1.9.1"),
                    _ => ("6.8.1", "1.11.1", "1.11.13", "", ""),
                };
                if let Some(id) = n.attribute("ref") {
                    self.identifier(id, space, Some(pattern));
                } else if n.child("narrative").is_none() {
                    self.rule(required, "Provide an organisation reference or name");
                }
                if let Some(v) = n.attribute(attr) {
                    self.identifier(v, aid, None);
                }
            }
            "policy-marker" => match n.attribute("vocabulary") {
                None | Some("1" | "") if n.attribute("significance").is_none() => {
                    self.rule("6.14.1", "Missing policy significance")
                }
                Some("99") if n.child("narrative").is_none() => {
                    self.rule("6.13.1", "Publisher policy marker requires a narrative")
                }
                _ => {}
            },
            "title" | "description"
                if !n
                    .named("narrative")
                    .any(|c| c.text().is_some_and(|s| !s.is_empty())) =>
            {
                self.rule(
                    if name == "title" { "4.3.1" } else { "4.4.1" },
                    "No narrative text",
                )
            }
            "narrative" if ctx.language.is_none_or(str::is_empty) => self.rule(
                if org { "4.5.1" } else { "4.1.1" },
                "Missing inherited or explicit language",
            ),
            "value" | "forecast" | "loan-status" => {
                let currency = ctx.currency(n);
                if currency.is_none() {
                    self.rule(
                        if org { "7.8.2" } else { "7.8.1" },
                        "Missing inherited or explicit currency",
                    );
                }
                if p == Some("transaction") {
                    if let Some(s) = n.attribute("value-date") {
                        self.check_date(s, "11.2.2");
                    }
                    if currency.is_none_or(|s| s.parse::<CurrencyCode>().is_err()) {
                        self.issue(
                            Financial,
                            Error,
                            "currency",
                            "No usable transaction currency",
                            "",
                        );
                    }
                    if n.text().is_none_or(|s| decimal(s).is_err()) {
                        self.issue(
                            Financial,
                            Error,
                            "amount",
                            "Amount cannot be narrowed exactly",
                            "",
                        );
                    }
                }
            }
            "indicator"
                if n.child("reference").is_some()
                    && parent.is_some_and(|p| p.child("reference").is_some()) =>
            {
                self.rule("8.11.1", "Reference at both result and indicator")
            }
            "baseline" | "target" | "actual" => {
                let (need, number, absent) = match name {
                    "baseline" => ("8.8.1", "8.8.2", "8.8.3"),
                    "target" => ("8.9.1", "8.9.2", "8.9.3"),
                    _ => ("8.10.1", "8.10.2", "8.10.3"),
                };
                match (measure, n.attribute("value")) {
                    (Some("1" | "2" | "3" | "4"), None) => {
                        self.rule(need, "Quantitative indicator needs a value")
                    }
                    (Some("1" | "2" | "3" | "4"), Some(v)) if !lexical::valid(Kind::Decimal, v) => {
                        self.rule(number, "Expected a numeric indicator value")
                    }
                    (Some("5"), Some(_)) => {
                        self.rule(absent, "Qualitative indicator has a numeric field")
                    }
                    _ => {}
                }
            }
            "country-budget-items" if self.v == Version::V203 => self.shares(
                n.named("budget-item").collect(),
                ["7.9.1", "7.9.2", "7.9.4"],
            ),
            _ => {}
        }
        if n.child("period-start").is_some() {
            self.period(name);
        }
    }
    fn identifier(&mut self, s: &str, space: &str, pattern: Option<&str>) {
        if s.trim() != s {
            self.rule(space, "Identifier contains whitespace");
        }
        if let Some(id) = pattern
            && s.contains(['/', '&', '|', '?'])
        {
            self.rule(id, "Check identifier punctuation against the registry");
        }
    }
    fn period(&mut self, name: &str) {
        let n = self.n;
        let date = |key: &str| {
            n.child(key)?
                .attribute("iso-date")
                .and_then(|s| civil(s).ok())
                .map(|d| d.0)
        };
        if let (Some(start), Some(end)) = (date("period-start"), date("period-end")) {
            if start > end {
                self.rule(
                    if name == "period" { "8.6.1" } else { "8.6.3" },
                    "Period ends before it starts",
                );
            }
            if !matches!(name, "period" | "planned-disbursement") && (end - start).num_days() > 365
            {
                self.rule("7.5.3", "Period exceeds 365 days");
            }
            if name == "recipient-country-budget"
                && n.named("budget-line")
                    .filter_map(|b| b.child("value")?.attribute("value-date"))
                    .any(|s| civil(s).is_ok_and(|(d, _)| d < start || d > end))
            {
                self.rule("11.3.1", "Budget line date outside period");
            }
        }
    }
    fn aid(&mut self, name: &str) {
        if self.v != Version::V203 {
            return;
        }
        let mut groups = BTreeMap::new();
        for item in self.n.named(name) {
            *groups.entry(vocabulary(item)).or_insert(0) += 1;
        }
        if name == "default-aid-type" && !groups.is_empty() && !groups.contains_key("1") {
            self.rule("107.1.1", "DAC aid type missing");
        }
        if groups.values().any(|x| *x > 1) {
            self.rule(
                if name == "aid-type" {
                    "107.2.2"
                } else {
                    "107.1.2"
                },
                "Duplicate aid type vocabulary",
            );
        }
    }
    fn activity(&mut self) {
        let n = self.n;
        if let (Some(id), Some(org)) = (
            n.child("iati-identifier").and_then(Node::text),
            n.child("reporting-org").and_then(|o| o.attribute("ref")),
        ) {
            if id == org {
                self.rule("1.1.3", "Activity and organisation identifiers match");
            }
            let prefix = |s: &str| id.strip_prefix(s).is_some_and(|s| s.starts_with('-'));
            if !prefix(org)
                && !n.named("other-identifier").any(|o| {
                    o.attribute("type") == Some("B1") && o.attribute("ref").is_some_and(prefix)
                })
            {
                self.rule("1.1.21", "Unexpected activity identifier prefix");
            }
        }
        let mut dates = [None; 4];
        for d in n.named("activity-date") {
            if let Some(i) = d
                .attribute("type")
                .and_then(|t| t.parse::<usize>().ok())
                .filter(|i| (1..=4).contains(i))
                && let Some(s) = d.attribute("iso-date")
            {
                dates[i - 1] = civil(s).ok().map(|x| x.0);
                if matches!(i, 2 | 4) {
                    self.check_date(s, if i == 2 { "11.1.4" } else { "11.1.5" });
                }
            }
        }
        if dates[0].is_none() && dates[1].is_none() {
            self.rule("6.11.1", "Missing activity start date");
        }
        for i in 0..2 {
            if let (Some(start), Some(end)) = (dates[i], dates[i + 2])
                && start > end
            {
                self.rule(
                    if i == 0 { "11.1.2" } else { "11.1.3" },
                    "Activity ends before it starts",
                );
            }
        }
        let has = |n: &Node| n.child("sector").is_some();
        let geo = |n: &Node| {
            n.child("recipient-country").is_some() || n.child("recipient-region").is_some()
        };
        if !has(n) {
            if !n.named("transaction").any(has) {
                self.rule("6.2.2", "No sector classification");
            }
            if n.named("transaction").any(|t| !has(t)) {
                self.rule("6.7.2", "Missing transaction sector");
            }
        } else if n.named("transaction").any(has) {
            self.rule("6.6.2", "Sectors on both activity and transaction");
        }
        if geo(n) {
            if n.named("transaction").any(geo) {
                self.rule("3.6.2", "Recipients at both levels");
            }
        } else {
            if !n.named("transaction").any(geo) {
                self.rule("3.7.1", "No geography");
            }
            if n.named("transaction").any(|t| !geo(t)) {
                self.rule("3.7.2", "Missing transaction geography");
            }
        }
        let mut sectors = BTreeMap::<_, Vec<_>>::new();
        for s in n.named("sector") {
            let vocab = vocabulary(s);
            if matches!(vocab, "98" | "99") && s.child("narrative").is_none() {
                self.rule("2.2.1", "Publisher sector requires narrative");
            }
            sectors.entry(vocab).or_default().push(s);
        }
        if !sectors.is_empty() && !sectors.contains_key("1") {
            self.rule("102.1.1", "DAC sector missing");
        }
        for group in sectors.into_values() {
            self.shares(group, ["2.1.1", "2.1.2", "2.1.4"]);
        }
        let countries: Vec<_> = n.named("recipient-country").collect();
        let mut regions = BTreeMap::<_, Vec<_>>::new();
        // Rule 3.4 iterates explicit vocabulary attributes. Check allocations
        // with omitted region vocabularies independently for safe analysis.
        let mut implicit = false;
        for r in n.named("recipient-region") {
            if let Some(v) = r.attribute("vocabulary") {
                regions.entry(v).or_default().push(r);
            } else {
                implicit = true;
            }
        }
        if implicit {
            let mut defaults: Vec<_> = n
                .named("recipient-region")
                .filter(|r| vocabulary(r) == "1")
                .collect();
            defaults.extend(&countries);
            self.shares(defaults, ["allocation"; 3]);
        }
        if regions.is_empty() && !implicit {
            self.shares(countries, ["3.1.1", "3.1.2", "3.1.4"]);
        } else {
            for mut group in regions.into_values() {
                group.extend(&countries);
                self.shares(group, ["3.4.1", "3.4.2", "3.4.4"]);
            }
        }
        // 107.2.1 has activity scope. 107.2.2 applies to one transaction.
        if self.v == Version::V203 {
            let mut types = n
                .named("transaction")
                .flat_map(|t| t.named("aid-type"))
                .peekable();
            if types.peek().is_some() && !types.any(|item| vocabulary(item) == "1") {
                self.rule("107.2.1", "DAC aid type missing");
            }
        }
        self.aid("default-aid-type");
    }
    fn shares(&mut self, group: Vec<&Node>, ids: [&str; 3]) {
        if group.is_empty() {
            return;
        }
        let mut sum = vec![0u64; 3];
        for item in &group {
            let Some(s) = item.attribute("percentage") else {
                if group.len() > 1 {
                    self.rule(ids[0], "Missing share in repeated classification");
                }
                return;
            };
            let ((int, frac), ok) = percentage(s);
            if !ok {
                if group.len() == 1 {
                    self.rule(ids[2], "Single allocation must be 100 percent");
                }
                return;
            }
            sum[0] += int;
            if sum.len() < frac.len() + 1 {
                sum.resize(frac.len() + 1, 0);
            }
            for (d, b) in sum[1..].iter_mut().zip(frac.bytes()) {
                *d += u64::from(b - b'0');
            }
        }
        for i in (1..sum.len()).rev() {
            sum[i - 1] += sum[i] / 10;
            sum[i] %= 10;
        }
        if sum[0] != 100 || sum[1..].iter().any(|d| *d != 0) {
            self.rule(
                if group.len() == 1 { ids[2] } else { ids[1] },
                "Shares must total exactly 100",
            );
        }
    }
}
fn vocabulary(n: &Node) -> &str {
    n.attribute("vocabulary")
        .filter(|v| !v.is_empty())
        .unwrap_or("1")
}
fn percentage(s: &str) -> ((u64, &str), bool) {
    let s = s.trim();
    let unsigned = s.trim_start_matches(['+', '-']);
    let (whole, f) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let int = if whole.is_empty() {
        0
    } else {
        whole.parse().unwrap_or(101)
    };
    let nonzero = f.bytes().any(|b| b != b'0');
    (
        (int, f),
        (!s.starts_with('-') || int == 0 && !nonzero)
            && (int < 100 || int == 100 && !nonzero)
            && lexical::valid(Kind::Decimal, s),
    )
}

#[derive(Debug)]
pub enum ValidationError {
    Input(crate::Error),
    Rejected(Report),
}
impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input(e) => e.fmt(f),
            Self::Rejected(report) => {
                write!(f, "record failed {} validation checks", report.errors)
            }
        }
    }
}
impl std::error::Error for ValidationError {}
impl Validator<'_> {
    /// Stream checked records. Strict mode returns the rejected report before delivering
    /// that record. Permissive mode delivers the record alongside its findings.
    /// Both modes stop on malformed structure. Only a successful header certifies EOF.
    pub fn visit(
        &self,
        input: impl std::io::BufRead,
        limits: crate::Limits,
        mode: Mode,
        mut receive: impl FnMut(&[crate::Attribute], Node, Report) -> crate::Result<()>,
    ) -> Result<crate::Header, ValidationError> {
        let mut rejected = None;
        let result = crate::visit(input, limits, |attrs, node| {
            let report = self.check(&node);
            if !report.accepts(mode) {
                rejected = Some(report);
                return Err(crate::Error::new("record rejected"));
            }
            receive(attrs, node, report)
        });
        result.map_err(|error| {
            rejected.map_or(ValidationError::Input(error), ValidationError::Rejected)
        })
    }
}
