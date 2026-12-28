mod csv;
mod file;
mod ofx;
mod reading;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use shared_kernel::UseCaseError;
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

pub use self::csv::{AmountColumns, CsvColumns, CsvSuggestion, CsvTable};
pub use self::file::{MAX_BYTES, StatementFile, too_large};
pub use self::reading::{cents as read_cents, clean, date as read_date};
use super::Entry;
use crate::enterprise::value_objects::text::DESCRIPTION_MAX;
use crate::enterprise::value_objects::{
    EntryOrigin, EntryStatus, LineSituation, RentalFeeKind, SimilarKind, StatementFormat,
};

pub const SIMILAR_DAYS: i64 = 3;
/// A payment is often recorded days after it was made. Far less than a month, or the one of the
/// next month, with the same amount, would look the same.
pub const PAYMENT_DAYS: i64 = 10;
/// A commission is paid when the buyer or the developer pays, not on the day that was planned.
pub const AWAITED_COMMISSION_DAYS: i64 = 60;
const BANK_ID_MAX: usize = 255;
const PREVIEW_LASTS: Duration = Duration::hours(24);

#[derive(Clone, PartialEq, Eq)]
pub struct StatementLine {
    pub number: usize,
    pub date: Option<Date>,
    pub description: String,
    pub cents: Option<i64>,
    pub bank_id: Option<String>,
    pub problem: Option<String>,
}

#[derive(Clone, Copy)]
pub struct Movement {
    pub date: Date,
    pub cents: i64,
}

impl StatementLine {
    fn read(
        number: usize,
        date: Result<Date, String>,
        description: &str,
        cents: Result<i64, String>,
    ) -> Self {
        let cents = cents.and_then(|cents| match cents {
            0 => Err("Valor zerado".to_string()),
            cents => Ok(cents),
        });
        let description = clean(description, DESCRIPTION_MAX);
        Self {
            number,
            description: if description.is_empty() {
                "Sem descrição".into()
            } else {
                description
            },
            problem: date.as_ref().err().or(cents.as_ref().err()).cloned(),
            date: date.ok(),
            cents: cents.ok(),
            bank_id: None,
        }
    }

    pub fn movement(&self) -> Option<Movement> {
        Some(Movement {
            date: self.date?,
            cents: self.cents?,
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ImportedLine {
    pub entry_id: Uuid,
    pub bank_id: String,
    pub date: Date,
    pub cents: i64,
}

/// A payment of an invoice of a card, by the account of the statement.
#[derive(Clone, PartialEq, Eq)]
pub struct PaidInvoice {
    pub payment_id: Uuid,
    pub card: String,
    pub paid_on: Date,
    pub total: i64,
}

/// Money moved between the account of the statement and another one of the book. `cents` has the sign it has in this account.
#[derive(Clone, PartialEq, Eq)]
pub struct RecordedMove {
    pub id: Uuid,
    pub other_account: String,
    pub date: Date,
    pub cents: i64,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct StatementHistory {
    pub imported: Vec<ImportedLine>,
    pub entries: Vec<Entry>,
    pub invoices: Vec<PaidInvoice>,
    pub moves: Vec<RecordedMove>,
}

impl SimilarKind {
    pub fn of(entry: &Entry) -> Self {
        match entry.data().origin {
            EntryOrigin::Commission(_) if entry.is_awaited_commission() => Self::AwaitedCommission,
            EntryOrigin::CommissionShare(_) if entry.data().status == EntryStatus::Pending => {
                Self::AwaitedShare
            }
            EntryOrigin::Charge(_) => Self::Charge,
            EntryOrigin::Loan(_) => Self::Loan,
            _ => Self::Other,
        }
    }

    /// How far from a line of the statement it still looks the same.
    const fn days(self) -> i64 {
        match self {
            Self::AwaitedCommission | Self::AwaitedShare => AWAITED_COMMISSION_DAYS,
            Self::Charge | Self::Loan => PAYMENT_DAYS,
            Self::Invoice | Self::AccountMove | Self::Other => SIMILAR_DAYS,
        }
    }
}

struct Candidate {
    id: Uuid,
    date: Date,
    cents: i64,
    days: i64,
    is_of_this_account: bool,
}

impl Candidate {
    fn of(entry: &Entry) -> Option<Self> {
        Some(Self {
            id: entry.id(),
            date: entry.data().date,
            cents: signed_cents(entry),
            days: days_searched(entry)?,
            is_of_this_account: entry.data().account_id.is_some(),
        })
    }
}

impl From<&PaidInvoice> for Candidate {
    fn from(invoice: &PaidInvoice) -> Self {
        Self {
            id: invoice.payment_id,
            date: invoice.paid_on,
            cents: -invoice.total,
            days: SimilarKind::Invoice.days(),
            is_of_this_account: true,
        }
    }
}

impl From<&RecordedMove> for Candidate {
    fn from(moved: &RecordedMove) -> Self {
        Self {
            id: moved.id,
            date: moved.date,
            cents: moved.cents,
            days: SimilarKind::AccountMove.days(),
            is_of_this_account: true,
        }
    }
}

/// None for what never is a line of the account: a cancelled entry, or a purchase on a card,
/// which leaves the account only with its invoice.
pub fn days_searched(entry: &Entry) -> Option<i64> {
    let data = entry.data();
    let is_searched = data.status != EntryStatus::Cancelled && data.card_id.is_none();
    is_searched.then(|| match data.origin {
        EntryOrigin::RentalFee(_) => {
            RentalFeeKind::of_entry(&data.description).similar_within_days()
        }
        _ => SimilarKind::of(entry).days(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckedLine {
    pub situation: LineSituation,
    pub similar: Option<Uuid>,
}

impl From<LineSituation> for CheckedLine {
    fn from(situation: LineSituation) -> Self {
        Self {
            situation,
            similar: None,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct StatementImport {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub book_id: Uuid,
    pub account_id: Uuid,
    pub user_id: Uuid,
    pub format: StatementFormat,
    pub expires_at: OffsetDateTime,
    pub lines: Vec<StatementLine>,
}

pub struct NewStatement {
    pub workspace_id: Uuid,
    pub book_id: Uuid,
    pub account_id: Uuid,
    pub user_id: Uuid,
    pub format: StatementFormat,
    pub lines: Vec<StatementLine>,
}

impl StatementImport {
    pub fn new(statement: NewStatement, now: OffsetDateTime) -> Result<Self, UseCaseError> {
        if statement.lines.is_empty() {
            return Err(file::without_lines());
        }
        Ok(Self {
            id: Uuid::now_v7(),
            workspace_id: statement.workspace_id,
            book_id: statement.book_id,
            account_id: statement.account_id,
            user_id: statement.user_id,
            format: statement.format,
            expires_at: now + PREVIEW_LASTS,
            lines: statement.lines,
        })
    }

    pub fn movements(&self) -> impl Iterator<Item = Movement> {
        self.lines.iter().filter_map(StatementLine::movement)
    }

    pub fn period(&self, margin_days: i64) -> Option<(Date, Date)> {
        let first = self.movements().map(|movement| movement.date).min()?;
        let last = self.movements().map(|movement| movement.date).max()?;
        let margin = Duration::days(margin_days);
        Some((first - margin, last + margin))
    }

    pub fn checked(&self, history: &StatementHistory) -> Vec<CheckedLine> {
        // What came from a line and waits again may be settled by it, however far its date is now.
        let awaited_again: HashMap<Uuid, i64> = history
            .entries
            .iter()
            .filter(|entry| entry.is_awaited())
            .map(|entry| (entry.id(), signed_cents(entry)))
            .collect();
        let mut imported: HashMap<(&str, Date, i64), Vec<Uuid>> = HashMap::new();
        for line in &history.imported {
            let key = (line.bank_id.as_str(), line.date, line.cents);
            imported.entry(key).or_default().push(line.entry_id);
        }
        let mut explained = HashSet::new();
        let mut checked: Vec<CheckedLine> = self
            .lines
            .iter()
            .map(|line| {
                let Some(movement) = line.movement() else {
                    return LineSituation::Error.into();
                };
                let entry_id = line.bank_id.as_deref().and_then(|bank_id| {
                    let key = (bank_id, movement.date, movement.cents);
                    imported.get_mut(&key)?.pop()
                });
                explained.extend(entry_id);
                match entry_id {
                    Some(id) if awaited_again.get(&id) == Some(&movement.cents) => CheckedLine {
                        situation: LineSituation::Similar,
                        similar: Some(id),
                    },
                    Some(_) => LineSituation::AlreadyImported.into(),
                    None => LineSituation::New.into(),
                }
            })
            .collect();
        self.mark_similar(history, &explained, &mut checked);
        checked
    }

    fn mark_similar(
        &self,
        history: &StatementHistory,
        explained: &HashSet<Uuid>,
        checked: &mut [CheckedLine],
    ) {
        let mut candidates: Vec<Candidate> = history
            .entries
            .iter()
            .filter(|entry| !explained.contains(&entry.id()))
            .filter_map(Candidate::of)
            .chain(history.invoices.iter().map(Candidate::from))
            .chain(history.moves.iter().map(Candidate::from))
            .collect();
        let Some(furthest) = candidates.iter().map(|candidate| candidate.days).max() else {
            return;
        };
        candidates.sort_by_key(|candidate| (candidate.is_of_this_account, candidate.id));
        let mut by_day: HashMap<(Date, i64), Vec<Candidate>> = HashMap::new();
        for candidate in candidates {
            let key = (candidate.date, candidate.cents);
            by_day.entry(key).or_default().push(candidate);
        }
        for days in 0..=furthest {
            by_day.retain(|_, same| {
                same.retain(|candidate| candidate.days >= days);
                !same.is_empty()
            });
            let distance = Duration::days(days);
            for (line, checked) in self.lines.iter().zip(checked.iter_mut()) {
                let Some(movement) = line.movement() else {
                    continue;
                };
                if checked.situation != LineSituation::New {
                    continue;
                }
                let similar = [movement.date - distance, movement.date + distance]
                    .into_iter()
                    .find_map(|day| by_day.get_mut(&(day, movement.cents))?.pop());
                if let Some(similar) = similar {
                    *checked = CheckedLine {
                        situation: LineSituation::Similar,
                        similar: Some(similar.id),
                    };
                }
            }
        }
    }
}

fn signed_cents(entry: &Entry) -> i64 {
    let cents = entry.data().amount.cents();
    if entry.group().brings_money_in() {
        cents
    } else {
        -cents
    }
}
