// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
//! Optional annotation. Filtering, structural acceptance and financial eligibility
//! are independent decisions.
use crate::validator::{self as v, Coverage, Policy, Rule, Scope, Selection, Unknown};

pub struct Reviewed<T> {
    pub ordinal: Option<usize>,
    pub row: T,
    pub assessment: v::Result<v::Assessment>,
    pub selection: Selection,
}
impl<T> Reviewed<T> {
    pub fn validation(&self) -> v::Result<&v::Assessment> {
        self.assessment.as_ref().map_err(|e| *e)
    }
}
#[derive(Default)]
enum Threshold<'a> {
    #[default]
    Annotate,
    BuiltIn(Policy),
    Custom(&'a dyn Rule),
}

/// No rule by default. Scope is explicit for every filter.
#[derive(Default)]
pub struct Review<'a> {
    gate: Threshold<'a>,
    scope: Option<Scope>,
    unresolved: Unknown,
}
impl<'a> Review<'a> {
    pub fn policy(mut self, scope: Scope, policy: Policy) -> Self {
        self.scope = Some(scope);
        self.gate = Threshold::BuiltIn(policy);
        self
    }
    pub fn rule(mut self, scope: Scope, rule: &'a dyn Rule) -> Self {
        self.scope = Some(scope);
        self.gate = Threshold::Custom(rule);
        self
    }
    pub fn unknown(mut self, unresolved: Unknown) -> Self {
        self.unresolved = unresolved;
        self
    }
    pub fn scope(&self, default: Scope) -> Scope {
        self.scope.unwrap_or(default)
    }
    pub fn apply<T>(
        &self,
        row: T,
        evidence: v::Result<v::Assessment>,
        scope: Scope,
        coverage: &mut Coverage,
    ) -> v::Result<Reviewed<T>> {
        let gate: Option<&dyn Rule> = match &self.gate {
            Threshold::Annotate => None,
            Threshold::BuiltIn(p) => Some(p),
            Threshold::Custom(p) => Some(*p),
        };
        let selection = coverage.record(&evidence, self.scope(scope), gate, self.unresolved)?;
        Ok(Reviewed {
            ordinal: evidence
                .as_ref()
                .ok()
                .and_then(|a| a.ordinal())
                .map(|n| n.get()),
            row,
            assessment: evidence,
            selection,
        })
    }
}
