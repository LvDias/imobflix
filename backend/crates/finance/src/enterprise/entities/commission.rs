use std::fmt;

use rust_decimal::Decimal;
use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{AWAITED_COMMISSION_DAYS, Entry, InstallmentPart, Partner};
use crate::enterprise::value_objects::{
    Amount, CommissionIssue, CommissionStatus, EntryOrigin, EntryStatus,
};

#[derive(Clone, PartialEq, Eq)]
pub struct ClosedDeal {
    pub deal_id: Uuid,
    pub closing_id: Uuid,
    pub closed_on: Date,
    pub sale_value: i64,
    pub fee: i64,
    pub fee_percentage: Decimal,
}

#[derive(Clone, PartialEq, Eq)]
pub struct CommissionRecord {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub deal: ClosedDeal,
    pub status: CommissionStatus,
    pub book_id: Option<Uuid>,
    pub amount: Option<Amount>,
    pub partner: Option<Partner>,
    pub issue: Option<CommissionIssue>,
    pub reviewed_at: Option<OffsetDateTime>,
    pub reopened_at: Option<OffsetDateTime>,
    pub resolved_at: Option<OffsetDateTime>,
    pub version: i32,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Commission(CommissionRecord);

impl Commission {
    pub fn new(workspace_id: Uuid, deal: ClosedDeal) -> Self {
        Self(CommissionRecord {
            id: Uuid::now_v7(),
            workspace_id,
            deal,
            status: CommissionStatus::ToReview,
            book_id: None,
            amount: None,
            partner: None,
            issue: None,
            reviewed_at: None,
            reopened_at: None,
            resolved_at: None,
            version: 1,
        })
    }

    pub fn restore(record: CommissionRecord) -> Self {
        Self(record)
    }

    pub fn record(&self) -> &CommissionRecord {
        &self.0
    }

    pub fn confirmed(
        &self,
        book_id: Uuid,
        amount: Amount,
        now: OffsetDateTime,
    ) -> Result<Self, UseCaseError> {
        self.ensure(CommissionStatus::ToReview)?;
        Ok(self.changed(CommissionRecord {
            status: CommissionStatus::Confirmed,
            book_id: Some(book_id),
            amount: Some(amount),
            reviewed_at: Some(now),
            ..self.0.clone()
        }))
    }

    pub fn discarded(&self, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        self.ensure(CommissionStatus::ToReview)?;
        Ok(self.changed(CommissionRecord {
            status: CommissionStatus::Discarded,
            reviewed_at: Some(now),
            ..self.0.clone()
        }))
    }

    pub fn back_to_review(&self) -> Result<Self, UseCaseError> {
        self.ensure(CommissionStatus::Discarded)?;
        Ok(self.changed(CommissionRecord {
            status: CommissionStatus::ToReview,
            reviewed_at: None,
            ..self.0.clone()
        }))
    }

    pub fn resolved(&self, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        self.ensure(CommissionStatus::Issue)?;
        Ok(self.changed(CommissionRecord {
            status: CommissionStatus::Resolved,
            resolved_at: Some(now),
            ..self.0.clone()
        }))
    }

    /// The amount that is divided with a partner, only while the commission is in the book.
    pub fn divisible_amount(&self) -> Result<Amount, UseCaseError> {
        let message = match self.0.status {
            CommissionStatus::Confirmed | CommissionStatus::Issue | CommissionStatus::Resolved => {
                return self.0.amount.ok_or_else(|| {
                    UseCaseError::Internal("commission in a book without an amount".into())
                });
            }
            CommissionStatus::Reopened => {
                "O negócio foi reaberto, e a parte do parceiro não pode mais mudar."
            }
            CommissionStatus::ToReview | CommissionStatus::Discarded => {
                "Confirme a comissão antes de registrar o parceiro."
            }
        };
        Err(UseCaseError::Refused(message.into()))
    }

    /// Also when only its entry changes: the version is what a second person changing it runs into.
    pub fn with_partner(&self, partner: Partner) -> Result<Self, UseCaseError> {
        self.divisible_amount()?;
        Ok(self.changed(CommissionRecord {
            partner: Some(partner),
            ..self.0.clone()
        }))
    }

    pub fn without_partner(&self) -> Self {
        self.changed(CommissionRecord {
            partner: None,
            ..self.0.clone()
        })
    }

    pub fn reopened(&self, entries: &[Entry], reopened_at: OffsetDateTime) -> Option<Self> {
        let (status, issue) = match self.0.status {
            CommissionStatus::Issue | CommissionStatus::Resolved | CommissionStatus::Reopened => {
                return None;
            }
            CommissionStatus::ToReview | CommissionStatus::Discarded => {
                (CommissionStatus::Reopened, None)
            }
            CommissionStatus::Confirmed => match issue_of(entries) {
                Some(issue) => (CommissionStatus::Issue, Some(issue)),
                None => (CommissionStatus::Reopened, None),
            },
        };
        Some(self.changed(CommissionRecord {
            status,
            issue,
            reopened_at: Some(reopened_at),
            ..self.0.clone()
        }))
    }

    fn ensure(&self, expected: CommissionStatus) -> Result<(), UseCaseError> {
        if self.0.status == expected {
            return Ok(());
        }
        let message = if expected != CommissionStatus::Issue && self.0.reopened_at.is_some() {
            "O negócio foi reaberto, e esta comissão não pode mais ser revisada."
        } else {
            "Esta comissão já foi revisada."
        };
        Err(UseCaseError::Refused(message.into()))
    }

    fn changed(&self, record: CommissionRecord) -> Self {
        Self(CommissionRecord {
            version: self.0.version + 1,
            ..record
        })
    }
}

fn issue_of(entries: &[Entry]) -> Option<CommissionIssue> {
    let with = |expected| {
        entries
            .iter()
            .filter(move |entry| entry.data().status == expected)
    };
    let is_share = |entry: &Entry| matches!(entry.data().origin, EntryOrigin::CommissionShare(_));
    if with(EntryStatus::Settled).any(|entry| !is_share(entry)) {
        return Some(CommissionIssue::Received);
    }
    if with(EntryStatus::Settled).any(is_share) {
        return Some(CommissionIssue::PassedOn);
    }
    with(EntryStatus::Pending)
        .any(|entry| entry.data().transfer_id.is_some())
        .then_some(CommissionIssue::Transfer)
}

impl fmt::Debug for Commission {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Commission")
            .field("id", &self.0.id)
            .field("status", &self.0.status)
            .field("version", &self.0.version)
            .finish_non_exhaustive()
    }
}

/// What may be the money of a commission, already in the book.
#[derive(Clone, PartialEq, Eq)]
pub struct SimilarIncome {
    pub id: Uuid,
    pub book_id: Uuid,
    pub amount: Amount,
    pub date: Date,
    pub description: String,
    /// Pending: the money did not come in yet, and `date` is only the planned day.
    pub status: EntryStatus,
    /// How many there are, with this one, the nearest.
    pub count: usize,
}

impl SimilarIncome {
    pub fn find(parts: &[InstallmentPart], entries: &[Entry]) -> Option<Self> {
        let entries = entries.iter().filter(|entry| entry.may_be_a_commission());
        Self::nearest(parts, entries, AWAITED_COMMISSION_DAYS)
    }

    pub fn nearest<'a>(
        parts: &[InstallmentPart],
        entries: impl Iterator<Item = &'a Entry>,
        within_days: i64,
    ) -> Option<Self> {
        let distance = |entry: &Entry| {
            let data = entry.data();
            parts
                .iter()
                .filter(|part| part.amount == data.amount)
                .map(|part| (part.date - data.date).whole_days().abs())
                .min()
                .filter(|days| *days <= within_days)
        };
        let near: Vec<(i64, &Entry)> = entries
            .filter_map(|entry| Some((distance(entry)?, entry)))
            .collect();
        let (_, nearest) = near
            .iter()
            .min_by_key(|(days, entry)| (*days, entry.id()))?;
        Some(Self::of(nearest, near.len()))
    }

    pub fn of(entry: &Entry, count: usize) -> Self {
        let data = entry.data();
        Self {
            id: entry.id(),
            book_id: entry.book_id(),
            amount: data.amount,
            date: data.date,
            description: data.description.clone(),
            status: data.status,
            count,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CommissionTotals {
    pub settled_count: u32,
    pub pending_count: u32,
    pub received: i64,
    pub pending: i64,
}

impl CommissionTotals {
    pub fn of<'a>(entries: impl Iterator<Item = &'a Entry>) -> Self {
        entries
            .filter(|entry| entry.group().brings_money_in())
            .fold(Self::default(), |mut totals, entry| {
                let cents = entry.data().amount.cents();
                match entry.data().status {
                    EntryStatus::Settled => {
                        totals.settled_count += 1;
                        totals.received += cents;
                    }
                    EntryStatus::Pending => {
                        totals.pending_count += 1;
                        totals.pending += cents;
                    }
                    EntryStatus::Cancelled => {}
                }
                totals
            })
    }
}
