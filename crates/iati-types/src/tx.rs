// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
use crate::OrgRef;
use crate::money::{CurrencyCode, Money};
use chrono::NaiveDate;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
use std::str::FromStr;

/// Code in `transaction-type/@code`. Raw unknown tokens are retained on the transaction.
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TxType {
    IncomingFunds,      // 1
    OutgoingCommitment, // 2
    Disbursement,       // 3
    Expenditure,        // 4
    InterestPayment,    // 5
    LoanRepayment,      // 6
    Reimbursement,      // 7
    PurchaseOfEquity,   // 8
    SaleOfEquity,       // 9
    CreditGuarantee,    // 10
    IncomingCommitment, // 11
    OutgoingPledge,     // 12
    IncomingPledge,     // 13
    Unknown(u16),
}

impl TxType {
    /// Return the IATI code for this TxType.
    pub fn code(self) -> u16 {
        use TxType::*;
        match self {
            IncomingFunds => 1,
            OutgoingCommitment => 2,
            Disbursement => 3,
            Expenditure => 4,
            InterestPayment => 5,
            LoanRepayment => 6,
            Reimbursement => 7,
            PurchaseOfEquity => 8,
            SaleOfEquity => 9,
            CreditGuarantee => 10,
            IncomingCommitment => 11,
            OutgoingPledge => 12,
            IncomingPledge => 13,
            Unknown(c) => c,
        }
    }
}

impl std::fmt::Display for TxType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.code())
    }
}

impl From<u16> for TxType {
    fn from(code: u16) -> Self {
        match code {
            1 => TxType::IncomingFunds,
            2 => TxType::OutgoingCommitment,
            3 => TxType::Disbursement,
            4 => TxType::Expenditure,
            5 => TxType::InterestPayment,
            6 => TxType::LoanRepayment,
            7 => TxType::Reimbursement,
            8 => TxType::PurchaseOfEquity,
            9 => TxType::SaleOfEquity,
            10 => TxType::CreditGuarantee,
            11 => TxType::IncomingCommitment,
            12 => TxType::OutgoingPledge,
            13 => TxType::IncomingPledge,
            c => TxType::Unknown(c),
        }
    }
}

impl FromStr for TxType {
    type Err = crate::FieldError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let invalid = || crate::FieldError::TxType(s.to_owned());
        if s.starts_with('+') || (s.len() > 1 && s.starts_with('0')) {
            return Err(invalid());
        }
        let n: u16 = s.parse().map_err(|_| invalid())?;
        Ok(TxType::from(n))
    }
}

/// Minimal transaction spine for rollups & FX.
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
#[derive(Debug, Clone, PartialEq)]
pub struct Transaction {
    pub tx_type: TxType, // from transaction-type/@code
    pub date: NaiveDate, // from 'transaction-date/@iso-date'
    pub value: Money,    // from <value> body + attributes
    pub provider_org: Option<OrgRef>,
    pub receiver_org: Option<OrgRef>,
    /// optional hint for a resolved currency if caller has done FX lookup
    pub currency_hint: Option<CurrencyCode>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub details: crate::TransactionDetails,
}

impl Transaction {
    pub fn new(tx_type: TxType, date: NaiveDate, value: Money) -> Self {
        Self {
            tx_type,
            date,
            value,
            provider_org: None,
            receiver_org: None,
            currency_hint: None,
            details: Default::default(),
        }
    }

    /// Set provider organisation (with builder helpers).
    pub fn with_provider(mut self, org: OrgRef) -> Self {
        self.provider_org = Some(org);
        self
    }

    /// Set receiver organisation (with builder helpers).
    pub fn with_receiver(mut self, org: OrgRef) -> Self {
        self.receiver_org = Some(org);
        self
    }

    /// Set a pre-resolved currency hint (builder-style).
    pub fn with_currency_hint(mut self, code: CurrencyCode) -> Self {
        self.currency_hint = Some(code);
        self
    }
}

impl Transaction {
    pub fn code_text(&self) -> String {
        if let TxType::Unknown(_) = self.tx_type
            && let Some(raw) = &self.details.raw_type
        {
            return raw.clone();
        }
        self.tx_type.to_string()
    }
    /// Reject conflicting manually constructed or legacy tokens before
    /// exporting them as a code that would change the transaction's meaning.
    pub fn validate_code(&self) -> Result<(), crate::FieldError> {
        if let Some(raw) = &self.details.raw_type {
            if raw.trim().is_empty()
                || !matches!(self.tx_type, TxType::Unknown(_))
                || raw.parse().unwrap_or(TxType::Unknown(0)) != self.tx_type
            {
                return Err(crate::FieldError::TxType(raw.clone()));
            }
        } else if matches!(self.tx_type, TxType::Unknown(1..=13)) {
            return Err(crate::FieldError::TxType(self.tx_type.to_string()));
        }
        Ok(())
    }
    pub fn set_code(&mut self, raw: &str) -> Result<(), crate::FieldError> {
        if raw.trim().is_empty() {
            return Err(crate::FieldError::TxType(raw.to_owned()));
        }
        self.tx_type = raw.parse().unwrap_or(TxType::Unknown(0));
        self.details.raw_type = matches!(self.tx_type, TxType::Unknown(_)).then(|| raw.to_owned());
        Ok(())
    }
}
