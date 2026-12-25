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
use crate::enterprise::value_objects::{LineSituation, StatementFormat};

pub const SIMILAR_DAYS: i64 = 3;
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

#[derive(Clone, Default, PartialEq, Eq)]
pub struct StatementHistory {
    pub imported: Vec<ImportedLine>,
    pub entries: Vec<Entry>,
}

impl StatementHistory {
    fn unexplained(&self, explained: &HashSet<Uuid>) -> Vec<&Entry> {
        self.entries
            .iter()
            .filter(|entry| !explained.contains(&entry.id()))
            .collect()
    }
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
                    Some(_) => LineSituation::AlreadyImported.into(),
                    None => LineSituation::New.into(),
                }
            })
            .collect();
        self.mark_similar(history.unexplained(&explained), SIMILAR_DAYS, &mut checked);
        explained.extend(checked.iter().filter_map(|line| line.similar));
        let mut awaited = history.unexplained(&explained);
        awaited.retain(|entry| entry.is_awaited_commission());
        self.mark_similar(awaited, AWAITED_COMMISSION_DAYS, &mut checked);
        checked
    }

    fn mark_similar(&self, mut candidates: Vec<&Entry>, days: i64, checked: &mut [CheckedLine]) {
        if candidates.is_empty() {
            return;
        }
        candidates.sort_by_key(|entry| (entry.data().account_id.is_some(), entry.id()));
        let mut by_day: HashMap<(Date, i64), Vec<Uuid>> = HashMap::new();
        for entry in candidates {
            let key = (entry.data().date, signed_cents(entry));
            by_day.entry(key).or_default().push(entry.id());
        }
        for distance in (0..=days).map(Duration::days) {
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
                if similar.is_some() {
                    *checked = CheckedLine {
                        situation: LineSituation::Similar,
                        similar,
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
