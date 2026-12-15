// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use crate::{Money, OrgRef};
use chrono::NaiveDate;
use rust_decimal::Decimal;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DateKind {
    PlannedStart,
    ActualStart,
    PlannedEnd,
    ActualEnd,
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityDate {
    pub kind: DateKind,
    pub date: NaiveDate,
    pub offset: Option<i16>,
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Narrative {
    pub field: String,
    pub language: Option<String>,
    pub text: String,
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allocation {
    pub dimension: String,
    pub code: String,
    pub vocabulary: Option<String>,
    pub percentage: Option<Decimal>,
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedFlow {
    pub kind: String,
    pub start: NaiveDate,
    pub end: Option<NaiveDate>,
    pub value: Money,
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultSummary {
    pub kind: String,
    pub titles: Vec<Narrative>,
    pub indicators: usize,
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Organisation {
    pub identifier: String,
    pub names: Vec<Narrative>,
    pub reporting_org: Option<OrgRef>,
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(default))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub language: Option<String>,
    pub hierarchy: Option<String>,
    pub updated: Option<String>,
    pub dates: Vec<ActivityDate>,
    pub narratives: Vec<Narrative>,
    pub allocations: Vec<Allocation>,
    pub planned: Vec<PlannedFlow>,
    pub results: Vec<ResultSummary>,
}

#[cfg_attr(feature = "serde", derive(Serialize, Deserialize), serde(default))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransactionDetails {
    pub reference: Option<String>,
    pub humanitarian: Option<bool>,
    pub provider_activity: Option<String>,
    pub receiver_activity: Option<String>,
    pub date_offset: Option<i16>,
    pub value_offset: Option<i16>,
    pub narratives: Vec<Narrative>,
    pub allocations: Vec<Allocation>,
    pub raw_type: Option<String>,
}
