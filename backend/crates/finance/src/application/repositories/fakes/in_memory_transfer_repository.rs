use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use uuid::Uuid;

use super::InMemoryEntryRepository;
use crate::application::action::Action;
use crate::application::repositories::traits::{
    EntryRepository, ReconciliationFilter, ReconciliationPage, ReconciliationTotal,
    SUGGESTION_DAYS, SUGGESTIONS_MAX, TransferRepository, TransferWrite,
};
use crate::enterprise::entities::{Entry, Transfer};
use crate::enterprise::value_objects::{EntryGroup, EntryStatus};

pub struct InMemoryTransferRepository {
    entries: Arc<InMemoryEntryRepository>,
    actions: Mutex<Vec<(Action, Uuid)>>,
}

impl InMemoryTransferRepository {
    pub fn new(entries: Arc<InMemoryEntryRepository>) -> Self {
        Self {
            entries,
            actions: Mutex::default(),
        }
    }

    fn counted(&self, workspace_id: Uuid) -> Vec<Entry> {
        let mut entries = self.entries.entries();
        entries.retain(|entry| {
            entry.workspace_id() == workspace_id && entry.data().status != EntryStatus::Cancelled
        });
        entries
    }
}

#[async_trait]
impl TransferRepository for InMemoryTransferRepository {
    async fn registered_by(&self, action: &Action) -> Result<Option<Uuid>, UseCaseError> {
        let actions = self.actions.lock().unwrap();
        let found = actions.iter().find(|(done, _)| done == action);
        Ok(found.map(|(_, id)| *id))
    }

    async fn entries_of(
        &self,
        workspace_id: Uuid,
        transfer_ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError> {
        let mut entries = self.entries.entries();
        entries.retain(|entry| {
            let transfer_id = entry.data().transfer_id;
            entry.workspace_id() == workspace_id
                && transfer_id.is_some_and(|id| transfer_ids.contains(&id))
        });
        entries.sort_by_key(|entry| (entry.data().date, entry.id()));
        Ok(entries)
    }

    async fn write(&self, write: &TransferWrite<'_>) -> Result<Uuid, UseCaseError> {
        if let Some(action) = write.action
            && let Some(id) = self.registered_by(action).await?
        {
            return Ok(id);
        }
        let current = self
            .entries_of(write.batch.workspace_id(), &[write.id])
            .await?;
        if current.len() != write.known_entries.len() {
            return Err(UseCaseError::Conflict("transfer".into()));
        }
        self.entries.save(write.batch).await?;
        if let Some(action) = write.action {
            let mut actions = self.actions.lock().unwrap();
            actions.push((action.clone(), write.id));
        }
        Ok(write.id)
    }

    async fn reconciliation(
        &self,
        workspace_id: Uuid,
        filter: &ReconciliationFilter,
        page: PageRequest,
    ) -> Result<ReconciliationPage, UseCaseError> {
        let everything = self.counted(workspace_id);
        let is_paired = |entry: &Entry| {
            let transfer_id = entry.data().transfer_id;
            transfer_id.is_some()
                && everything.iter().any(|side| {
                    side.data().transfer_id == transfer_id && side.book_id() != entry.book_id()
                })
        };
        let mut found = everything.clone();
        found.retain(|entry| {
            entry.book_id() == filter.book_id
                && (filter.first_day..=filter.last_day).contains(&entry.data().date)
        });
        found.sort_by_key(|entry| (entry.data().date, entry.id()));
        let groups = [EntryGroup::Withdrawal, EntryGroup::Contribution];
        let totals = groups
            .into_iter()
            .flat_map(|group| [(group, true), (group, false)])
            .map(|(group, paired)| {
                let part: Vec<&Entry> = found
                    .iter()
                    .filter(|entry| entry.group() == group && is_paired(entry) == paired)
                    .collect();
                ReconciliationTotal {
                    group,
                    is_paired: paired,
                    count: part.len() as u64,
                    cents: part.iter().map(|entry| entry.data().amount.cents()).sum(),
                }
            })
            .collect();
        found.retain(|entry| {
            groups.contains(&entry.group()) && is_paired(entry) == filter.is_paired
        });
        Ok(ReconciliationPage {
            entries: found
                .into_iter()
                .skip(usize::try_from(page.offset()).unwrap())
                .take(page.per_page as usize)
                .collect(),
            totals,
        })
    }

    async fn suggestions(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        entry_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, Entry)>, UseCaseError> {
        let everything = self.counted(workspace_id);
        let mut found = Vec::new();
        for entry in &everything {
            if !entry_ids.contains(&entry.id()) {
                continue;
            }
            let groups = if Transfer::SENDER_GROUPS.contains(&entry.group()) {
                Transfer::RECEIVER_GROUPS
            } else {
                Transfer::SENDER_GROUPS
            };
            let days = |other: &Entry| (other.data().date - entry.data().date).whole_days().abs();
            let mut others: Vec<&Entry> = everything
                .iter()
                .filter(|other| {
                    other.book_id() == book_id
                        && other.data().amount == entry.data().amount
                        && other.data().transfer_id.is_none()
                        && groups.contains(&other.group())
                        && days(other) <= i64::from(SUGGESTION_DAYS)
                })
                .collect();
            others.sort_by_key(|other| (days(other), other.data().date, other.id()));
            others.truncate(SUGGESTIONS_MAX.into());
            found.extend(others.into_iter().map(|other| (entry.id(), other.clone())));
        }
        Ok(found)
    }
}
