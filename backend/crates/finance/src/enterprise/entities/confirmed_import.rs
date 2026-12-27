use shared_kernel::UseCaseError;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{BookCatalog, Entry, EntryData};
use crate::enterprise::value_objects::{Amount, EntryStatus};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedImport {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub book_id: Uuid,
    pub account_id: Uuid,
    pub confirmed_at: OffsetDateTime,
    pub undone_at: Option<OffsetDateTime>,
    pub created: usize,
    pub settled: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoObstacle {
    Removed,
    InTransfer,
    Changed,
    CommissionChanged,
}

/// What an entry that the import only settled was before it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PreviousEntry {
    pub date: Date,
    pub account_id: Option<Uuid>,
    pub amount: Amount,
}

/// An entry of an import as it is now, and the version in which the import left it.
#[derive(Clone, PartialEq, Eq)]
pub struct ImportedEntry {
    pub entry: Entry,
    pub is_removed: bool,
    pub version: i32,
    pub has_commission_changed: bool,
    pub previous: Option<PreviousEntry>,
}

impl ImportedEntry {
    pub fn obstacle(&self) -> Option<UndoObstacle> {
        if self.is_removed {
            Some(UndoObstacle::Removed)
        } else if self.entry.data().transfer_id.is_some() {
            Some(UndoObstacle::InTransfer)
        } else if self.entry.version() != self.version {
            Some(UndoObstacle::Changed)
        } else {
            self.has_commission_changed
                .then_some(UndoObstacle::CommissionChanged)
        }
    }

    pub fn undone(&self, catalog: &BookCatalog) -> Result<Entry, UseCaseError> {
        let data = self.entry.data().clone();
        let data = match self.previous {
            Some(previous) => EntryData {
                date: previous.date,
                account_id: previous.account_id,
                amount: previous.amount,
                status: EntryStatus::Pending,
                ..data
            },
            None => EntryData {
                status: EntryStatus::Cancelled,
                ..data
            },
        };
        self.entry.changed(catalog, self.version, data)
    }
}
