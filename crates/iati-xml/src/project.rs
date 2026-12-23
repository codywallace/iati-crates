// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use super::{Options, ParseError as E, Record, Result};
use iati_types::*;
// Retain only the field names consumed by the projection. Element paths
// and owner labels are copied on every event. Intern common names as literals.
macro_rules! vocabulary {
    ($($label:literal),+ $(,)?) => {
        fn label(s:&str)->&'static str {
            match s {$($label=>$label,)+ _=>"(other)"}
        }
    }
}
vocabulary!(
    "iati-activities",
    "iati-activity",
    "iati-organisations",
    "iati-organisation",
    "iati-identifier",
    "organisation-identifier",
    "transaction",
    "transaction-type",
    "transaction-date",
    "value",
    "reporting-org",
    "provider-org",
    "receiver-org",
    "description",
    "title",
    "narrative",
    "name",
    "activity-date",
    "result",
    "indicator",
    "sector",
    "recipient-country",
    "recipient-region",
    "budget",
    "planned-disbursement",
    "period-start",
    "period-end",
    "version",
    "generated-datetime",
    "default-currency",
    "last-updated-datetime",
    "hierarchy",
    "ref",
    "humanitarian",
    "code",
    "iso-date",
    "provider-activity-id",
    "receiver-activity-id",
    "percentage",
    "vocabulary",
    "type",
    "value-date",
    "currency"
);

pub struct Node {
    pub name: &'static str,
    attrs: Vec<(&'static str, String)>,
    pub lang: Option<String>,
    pub text: String,
    pub ignored: bool,
    parent: &'static str,
    owner: &'static str,
}
impl Node {
    pub fn new(name: &str, stack: &[Node], foreign: bool) -> Self {
        let p = stack.last();
        let parent = p.map_or("", |p| p.name);
        let name = label(name);
        let ignored = foreign || p.is_some_and(|p| p.ignored);
        let owner = match name {
            "iati-activity"
            | "iati-organisation"
            | "transaction"
            | "result"
            | "budget"
            | "planned-disbursement" => name,
            "narrative" => p.map_or("", |p| p.parent),
            _ => p.map_or("", |p| p.owner),
        };
        Self {
            name,
            attrs: Vec::new(),
            lang: p.and_then(|p| p.lang.clone()),
            text: String::new(),
            ignored,
            parent,
            owner,
        }
    }
    pub fn add_attribute(&mut self, key: &str, value: &str) {
        let key = label(key);
        if key != "(other)" {
            if self.attrs.is_empty() {
                self.attrs.reserve_exact(1)
            }
            self.attrs.push((key, value.into()))
        }
    }
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| *key == k)
            .map(|(_, v)| v.as_str())
    }
    pub fn need(&self, k: &'static str) -> Result<&str> {
        self.attr(k)
            .filter(|s| !s.trim().is_empty())
            .ok_or(E::Missing(k))
    }
    pub fn owned(&self, k: &str) -> Option<String> {
        self.attr(k).map(str::to_owned)
    }
    pub fn scalar(&self) -> bool {
        !self.ignored
            && matches!(
                self.name,
                "narrative" | "value" | "iati-identifier" | "organisation-identifier"
            )
    }
    fn currency(&self, name: &str) -> Result<Option<CurrencyCode>> {
        Ok(self.attr(name).map(str::parse).transpose()?)
    }
    fn party(&self) -> OrgRef {
        OrgRef {
            ref_id: self.owned("ref"),
            name: None,
        }
    }
    fn amount(&self) -> Result<(Money, Option<i16>)> {
        if self.text.trim().is_empty() {
            return Err(E::Missing("value"));
        }
        let (date, offset) = civil(self.need("value-date")?)?;
        Ok((
            Money {
                amount: decimal(&self.text)?,
                currency: self.currency("currency")?,
                value_date: Some(date),
            },
            offset,
        ))
    }
}
#[derive(Default)]
struct Pending {
    code: Option<String>,
    day: Option<NaiveDate>,
    money: Option<Money>,
    provider: Option<OrgRef>,
    receiver: Option<OrgRef>,
    details: TransactionDetails,
}
fn once<T>(slot: &mut Option<T>, value: T, name: &'static str) -> Result<()> {
    if slot.is_some() {
        return Err(E::Duplicate(name));
    }
    *slot = Some(value);
    Ok(())
}
#[derive(Default)]
struct Plan {
    start: Option<NaiveDate>,
    end: Option<NaiveDate>,
    value: Option<Money>,
}
#[derive(Default)]
pub struct Builder {
    activity: Option<Activity>,
    org: Organisation,
    tx: Pending,
    plan: Plan,
    id: Option<String>,
    result: Option<ResultSummary>,
    title_seen: bool,
    result_title_seen: bool,
    org_name_seen: bool,
}
impl Builder {
    pub fn identifier(&self) -> Option<String> {
        self.id.clone()
    }
    pub fn tx_number(&self) -> usize {
        self.activity
            .as_ref()
            .map_or(0, |a| a.transactions.len() + 1)
    }
    pub fn start(&mut self, n: &Node, stack: &[Node], o: &Options) -> Result<()> {
        if n.ignored {
            return Ok(());
        }
        let parent = n.parent;
        let name = n.name;
        if matches!(name, "iati-identifier" | "transaction") && parent != "iati-activity" {
            return Err(E::Invalid("misplaced activity child"));
        }
        if matches!(name, "transaction-type" | "transaction-date") && parent != "transaction" {
            return Err(E::Invalid("misplaced transaction field"));
        }
        if o.extended
            && matches!(name, "budget" | "planned-disbursement" | "result")
            && parent != "iati-activity"
        {
            return Err(E::Invalid("misplaced planning or result field"));
        }
        if self.activity.is_some()
            && name == "value"
            && !matches!(parent, "transaction" | "budget" | "planned-disbursement")
        {
            return Err(E::Invalid("misplaced monetary value"));
        }
        if o.strict
            && name == "reporting-org"
            && matches!(parent, "iati-activity" | "iati-organisation")
        {
            n.need("ref")?;
        }
        let singleton = match (parent, name) {
            ("iati-activity", "title") => Some(&mut self.title_seen),
            ("result", "title") if o.extended => Some(&mut self.result_title_seen),
            ("iati-organisation", "name") => Some(&mut self.org_name_seen),
            _ => None,
        };
        if let Some(seen) = singleton
            && std::mem::replace(seen, true)
        {
            return Err(E::Duplicate(name));
        }
        if name == "iati-activity" {
            let mut a = Activity::new("");
            a.default_currency = n.currency("default-currency")?;
            a.details.language = n.lang.clone();
            a.details.updated = n.owned("last-updated-datetime");
            a.details.hierarchy = n.owned("hierarchy");
            self.activity = Some(a);
            return Ok(());
        }
        if parent == "iati-organisation" && name == "reporting-org" {
            once(&mut self.org.reporting_org, n.party(), "reporting-org")?
        }
        let Some(a) = self.activity.as_mut() else {
            return Ok(());
        };
        let tx = &mut self.tx;
        match (parent, name) {
            ("iati-activity", "transaction") => {
                if a.transactions.len() >= o.max_transactions {
                    return Err(E::Limit("transactions"));
                }
                tx.details.reference = n.owned("ref");
                tx.details.humanitarian = match n.attr("humanitarian") {
                    None => None,
                    Some("1" | "true") => Some(true),
                    Some("0" | "false") => Some(false),
                    _ => return Err(E::Invalid("humanitarian flag")),
                }
            }
            ("transaction", "transaction-type") => {
                once(&mut tx.code, n.need("code")?.into(), "transaction-type")?
            }
            ("transaction", "transaction-date") => {
                let (day, offset) = civil(n.need("iso-date")?)?;
                once(&mut tx.day, day, "transaction-date")?;
                tx.details.date_offset = offset;
            }
            ("transaction", "provider-org") => {
                once(&mut tx.provider, n.party(), "provider-org")?;
                tx.details.provider_activity = n.owned("provider-activity-id");
            }
            ("transaction", "receiver-org") => {
                once(&mut tx.receiver, n.party(), "receiver-org")?;
                tx.details.receiver_activity = n.owned("receiver-activity-id");
            }
            ("iati-activity", "reporting-org") => {
                once(&mut a.reporting_org, n.party(), "reporting-org")?
            }
            ("iati-activity", "activity-date") => {
                let (d, offset) = civil(n.need("iso-date")?)?;
                let kind = match n.need("type")? {
                    "1" => {
                        a.activity_start.get_or_insert(d);
                        DateKind::PlannedStart
                    }
                    "2" => {
                        a.activity_start = Some(d);
                        DateKind::ActualStart
                    }
                    "3" => {
                        a.activity_end.get_or_insert(d);
                        DateKind::PlannedEnd
                    }
                    "4" => {
                        a.activity_end = Some(d);
                        DateKind::ActualEnd
                    }
                    _ => return Err(E::Invalid("activity-date type")),
                };
                a.details.dates.push(ActivityDate {
                    kind,
                    date: d,
                    offset,
                });
            }
            (
                "iati-activity" | "transaction",
                "sector" | "recipient-country" | "recipient-region",
            ) if o.extended => {
                let percentage = n.attr("percentage").map(decimal).transpose()?;
                // Strict reading refuses a declaration that cannot be applied. Otherwise
                // it is kept as written, with an empty code when none was given, so one
                // unusable classification never costs a publication its transactions.
                if o.strict
                    && percentage.is_some_and(|p| p < Decimal::ZERO || p > Decimal::ONE_HUNDRED)
                {
                    return Err(E::Invalid("percentage"));
                }
                let code = match n.need("code") {
                    Ok(code) => code.into(),
                    Err(missing) if o.strict => return Err(missing),
                    Err(_) => String::new(),
                };
                let item = Allocation {
                    dimension: name.into(),
                    code,
                    vocabulary: n.owned("vocabulary"),
                    percentage,
                };
                if parent == "transaction" {
                    tx.details.allocations.push(item)
                } else {
                    a.details.allocations.push(item)
                }
            }
            ("iati-activity", "result") if o.extended => {
                self.result_title_seen = false;
                self.result = Some(ResultSummary {
                    kind: n.need("type")?.into(),
                    ..Default::default()
                })
            }
            ("result", "indicator") if o.extended => {
                if let Some(r) = &mut self.result {
                    r.indicators += 1
                }
            }
            ("budget" | "planned-disbursement", "period-start" | "period-end")
                if o.extended && stack.last().is_some_and(|q| q.parent == "iati-activity") =>
            {
                let date = civil(n.need("iso-date")?)?.0;
                if name == "period-start" {
                    once(&mut self.plan.start, date, "period-start")?
                } else {
                    once(&mut self.plan.end, date, "period-end")?
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn finish(&mut self, n: &Node, o: &Options) -> Result<Option<Record>> {
        if n.ignored {
            return Ok(None);
        }
        let name = n.name;
        let p = n.parent;
        if matches!(
            (p, name),
            ("iati-activity", "iati-identifier") | ("iati-organisation", "organisation-identifier")
        ) {
            if n.text.trim().is_empty() {
                return Err(E::Field(FieldError::Identifier));
            }
            once(&mut self.id, n.text.trim().into(), "identifier")?;
        }
        if name == "narrative" {
            let text = n.text.trim().to_owned();
            let v = Narrative {
                field: p.into(),
                language: n.lang.clone(),
                text: text.clone(),
            };
            let party = match (n.owner, p) {
                ("iati-activity", "reporting-org") => self
                    .activity
                    .as_mut()
                    .and_then(|a| a.reporting_org.as_mut()),
                ("transaction", "provider-org") => self.tx.provider.as_mut(),
                ("transaction", "receiver-org") => self.tx.receiver.as_mut(),
                ("iati-organisation", "reporting-org") => self.org.reporting_org.as_mut(),
                _ => None,
            };
            if let Some(org) = party
                && !text.is_empty()
            {
                org.name.get_or_insert(text);
            }
            match (n.owner, p) {
                ("iati-organisation", "name") => self.org.names.push(v),
                ("transaction", "provider-org" | "receiver-org" | "description") => {
                    self.tx.details.narratives.push(v)
                }
                ("iati-activity", "title" | "description" | "reporting-org") => {
                    if let Some(a) = &mut self.activity {
                        a.details.narratives.push(v)
                    }
                }
                ("result", "title") => {
                    if let Some(r) = &mut self.result {
                        r.titles.push(v)
                    }
                }
                _ => {}
            }
        }
        if name == "iati-organisation" {
            // The identifier stays in place until the record is accepted, so a
            // refusal can still name the record.
            let id = self
                .id
                .clone()
                .ok_or(E::Missing("organisation-identifier"))?;
            if o.strict && self.org.reporting_org.is_none() {
                return Err(E::Missing("reporting-org"));
            }
            if self.org.names.is_empty() {
                return Err(E::Missing("organisation name"));
            }
            self.id = None;
            self.org.identifier = id;
            return Ok(Some(Record::Organisation(std::mem::take(&mut self.org))));
        }
        let Some(a) = self.activity.as_mut() else {
            return Ok(None);
        };
        match (p, name) {
            ("transaction", "value") => {
                let (money, offset) = n.amount()?;
                once(&mut self.tx.money, money, "value")?;
                self.tx.details.value_offset = offset;
            }
            ("iati-activity", "transaction") => {
                let b = std::mem::take(&mut self.tx);
                let mut t = Transaction::new(
                    TxType::Unknown(0),
                    b.day.ok_or(E::Missing("transaction-date"))?,
                    b.money.ok_or(E::Missing("value"))?,
                );
                t.provider_org = b.provider;
                t.receiver_org = b.receiver;
                t.details = b.details;
                t.set_code(&b.code.ok_or(E::Missing("transaction-type"))?)?;
                if o.strict {
                    if matches!(t.tx_type, TxType::Unknown(_)) {
                        return Err(FieldError::TxType(t.code_text()).into());
                    }
                    t.value.effective_currency(a.default_currency.as_ref())?;
                }
                if o.as_of
                    .is_some_and(|d| t.date > d || t.value.value_date.is_some_and(|v| v > d))
                {
                    return Err(E::Invalid("future transaction or value date"));
                }
                if a.transactions.is_empty() {
                    a.transactions.reserve_exact(1)
                }
                a.transactions.push(t);
            }
            ("budget" | "planned-disbursement", "value") if o.extended => {
                once(&mut self.plan.value, n.amount()?.0, "planned value")?
            }
            ("iati-activity", "budget" | "planned-disbursement") if o.extended => {
                let b = std::mem::take(&mut self.plan);
                let flow = PlannedFlow {
                    kind: name.into(),
                    start: b.start.ok_or(E::Missing("period-start"))?,
                    end: b.end,
                    value: b.value.ok_or(E::Missing("value"))?,
                };
                // Strict reading refuses an open budget or a period that ends before it
                // starts. Otherwise the period is kept as the publisher declared it.
                if o.strict
                    && ((name == "budget" && flow.end.is_none())
                        || flow.end.is_some_and(|end| end < flow.start))
                {
                    return Err(E::Invalid("reversed planned period"));
                }
                if o.strict {
                    flow.value.effective_currency(a.default_currency.as_ref())?;
                }
                a.details.planned.push(flow);
            }
            ("iati-activity", "result") if o.extended => {
                let result = self.result.take().ok_or(E::Missing("result"))?;
                if o.strict && result.titles.iter().all(|t| t.text.is_empty()) {
                    return Err(E::Missing("result title"));
                }
                if o.strict && result.indicators == 0 {
                    return Err(E::Missing("result indicator"));
                }
                a.details.results.push(result);
            }
            (_, "iati-activity") => {
                if o.strict && a.reporting_org.is_none() {
                    return Err(E::Missing("reporting-org"));
                }
                a.iati_identifier = self.id.take().ok_or(E::Missing("iati-identifier"))?;
                return Ok(Some(Record::Activity(Box::new(
                    self.activity.take().ok_or(E::Missing("activity"))?,
                ))));
            }
            _ => {}
        }
        Ok(None)
    }
}
