use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::InMemoryEntryRepository;
use crate::application::repositories::traits::{
    CommissionChange, CommissionRepository, DealReopening, EntryRepository,
};
use crate::enterprise::entities::{Commission, Entry};
use crate::enterprise::value_objects::{CommissionStatus, EntryOrigin, EntryStatus};

pub struct InMemoryCommissionRepository {
    entries: Arc<InMemoryEntryRepository>,
    commissions: Mutex<Vec<Commission>>,
    early: Mutex<Vec<(Uuid, Uuid)>>,
    events: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryCommissionRepository {
    pub fn new(entries: Arc<InMemoryEntryRepository>) -> Self {
        Self {
            entries,
            commissions: Mutex::default(),
            early: Mutex::default(),
            events: Mutex::default(),
        }
    }

    pub fn commissions(&self) -> Vec<Commission> {
        self.commissions.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }

    fn visible(&self, workspace_id: Uuid, book_ids: &[Uuid]) -> Vec<Commission> {
        let mut found = self.commissions();
        found.retain(|commission| {
            let record = commission.record();
            record.workspace_id == workspace_id
                && record.book_id.is_none_or(|id| book_ids.contains(&id))
        });
        found
    }
}

#[async_trait]
impl CommissionRepository for InMemoryCommissionRepository {
    async fn create(&self, commission: &Commission) -> Result<(), UseCaseError> {
        let record = commission.record();
        let key = (record.workspace_id, record.deal.closing_id);
        let known = self
            .find_by_closing(record.workspace_id, record.deal.closing_id)
            .await?;
        if known.is_none() && !self.early.lock().unwrap().contains(&key) {
            self.commissions.lock().unwrap().push(commission.clone());
        }
        Ok(())
    }

    async fn keep_early_reopening(&self, reopening: &DealReopening) -> Result<bool, UseCaseError> {
        let key = (reopening.workspace_id, reopening.closing_id);
        let known = self
            .find_by_closing(reopening.workspace_id, reopening.closing_id)
            .await?;
        let mut early = self.early.lock().unwrap();
        if known.is_some() || early.contains(&key) {
            return Ok(false);
        }
        early.push(key);
        Ok(true)
    }

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Commission>, UseCaseError> {
        Ok(self.commissions().into_iter().find(|commission| {
            let record = commission.record();
            record.workspace_id == workspace_id && record.id == id
        }))
    }

    async fn find_by_closing(
        &self,
        workspace_id: Uuid,
        closing_id: Uuid,
    ) -> Result<Option<Commission>, UseCaseError> {
        Ok(self.commissions().into_iter().find(|commission| {
            let record = commission.record();
            record.workspace_id == workspace_id && record.deal.closing_id == closing_id
        }))
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
        statuses: &[CommissionStatus],
        page: PageRequest,
    ) -> Result<Vec<Commission>, UseCaseError> {
        let mut found = self.visible(workspace_id, book_ids);
        found.retain(|commission| statuses.contains(&commission.record().status));
        found.sort_by_key(|commission| {
            std::cmp::Reverse((commission.record().reviewed_at, commission.record().id))
        });
        Ok(found
            .into_iter()
            .skip(page.offset().try_into().unwrap())
            .take(page.limit().try_into().unwrap())
            .collect())
    }

    async fn counts(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
    ) -> Result<Vec<(CommissionStatus, u64)>, UseCaseError> {
        Ok(self
            .visible(workspace_id, book_ids)
            .iter()
            .map(|commission| (commission.record().status, 1))
            .collect())
    }

    async fn deals_with_issue(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
        deal_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let entries = self.entries.entries();
        let has_money = |commission: &Commission| {
            let id = commission.record().id;
            let origins = [
                EntryOrigin::Commission(id),
                EntryOrigin::CommissionShare(id),
            ];
            entries.iter().any(|entry| {
                origins.contains(&entry.data().origin)
                    && entry.data().status == EntryStatus::Settled
            })
        };
        Ok(self
            .visible(workspace_id, book_ids)
            .iter()
            .filter(|commission| match commission.record().status {
                CommissionStatus::Issue => true,
                CommissionStatus::Resolved => has_money(commission),
                _ => false,
            })
            .map(|commission| commission.record().deal.deal_id)
            .filter(|id| deal_ids.contains(id))
            .collect())
    }

    async fn entries_of(
        &self,
        workspace_id: Uuid,
        commission_ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError> {
        let mut entries = self.entries.entries();
        entries.retain(|entry| {
            entry.workspace_id() == workspace_id
                && matches!(entry.data().origin,
                    EntryOrigin::Commission(id) | EntryOrigin::CommissionShare(id)
                        if commission_ids.contains(&id))
        });
        Ok(entries)
    }

    async fn income_like(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        cents: &[i64],
        (first_day, last_day): (Date, Date),
    ) -> Result<Vec<Entry>, UseCaseError> {
        let mut entries = self.entries.entries();
        entries.retain(|entry| {
            let data = entry.data();
            entry.workspace_id() == workspace_id
                && entry.book_id() == book_id
                && entry.may_be_a_commission()
                && cents.contains(&data.amount.cents())
                && (first_day..=last_day).contains(&data.date)
        });
        Ok(entries)
    }

    async fn save(&self, change: &CommissionChange<'_>) -> Result<(), UseCaseError> {
        let index = self
            .commissions()
            .iter()
            .position(|commission| commission == change.before)
            .ok_or_else(|| UseCaseError::Conflict("commission".into()))?;
        match change.action {
            Some(action) => {
                self.entries.create(change.batch, action).await?;
            }
            None => self.entries.save(change.batch).await?,
        }
        self.commissions.lock().unwrap()[index] = change.after.clone();
        self.events.lock().unwrap().extend(change.event.cloned());
        Ok(())
    }
}
