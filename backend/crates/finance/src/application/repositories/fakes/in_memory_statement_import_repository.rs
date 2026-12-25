use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use super::InMemoryEntryRepository;
use crate::application::repositories::traits::{
    EntryRepository, OPEN_PREVIEWS_MAX, StatementConfirmation, StatementImportRepository,
};
use crate::enterprise::entities::{
    AWAITED_COMMISSION_DAYS, ImportedLine, SIMILAR_DAYS, StatementHistory, StatementImport,
};
use crate::enterprise::value_objects::EntryStatus;

pub struct InMemoryStatementImportRepository {
    entries: Arc<InMemoryEntryRepository>,
    statements: Mutex<Vec<StatementImport>>,
    imported: Mutex<Vec<(Uuid, ImportedLine)>>,
    events: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryStatementImportRepository {
    pub fn new(entries: Arc<InMemoryEntryRepository>) -> Self {
        Self {
            entries,
            statements: Mutex::default(),
            imported: Mutex::default(),
            events: Mutex::default(),
        }
    }

    pub fn statements(&self) -> Vec<StatementImport> {
        self.statements.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }
}

#[async_trait]
impl StatementImportRepository for InMemoryStatementImportRepository {
    async fn full_until(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<OffsetDateTime>, UseCaseError> {
        let mut expiries: Vec<OffsetDateTime> = self
            .statements()
            .iter()
            .filter(|statement| {
                statement.workspace_id == workspace_id
                    && statement.user_id == user_id
                    && statement.expires_at > now
            })
            .map(|statement| statement.expires_at)
            .collect();
        expiries.sort_by(|first, second| second.cmp(first));
        Ok(expiries.get(usize::from(OPEN_PREVIEWS_MAX) - 1).copied())
    }

    async fn create(
        &self,
        statement: &StatementImport,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let (workspace_id, user_id) = (statement.workspace_id, statement.user_id);
        if let Some(until) = self.full_until(workspace_id, user_id, now).await? {
            return Err(UseCaseError::DailyLimitReached {
                retry_after: until - now,
            });
        }
        self.statements.lock().unwrap().push(statement.clone());
        Ok(())
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        user_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<StatementImport>, UseCaseError> {
        Ok(self.statements().into_iter().find(|statement| {
            statement.workspace_id == workspace_id
                && statement.book_id == book_id
                && statement.user_id == user_id
                && statement.id == id
                && statement.expires_at > now
        }))
    }

    async fn history(&self, statement: &StatementImport) -> Result<StatementHistory, UseCaseError> {
        let (Some(near), Some(far)) = (
            statement.period(SIMILAR_DAYS),
            statement.period(AWAITED_COMMISSION_DAYS),
        ) else {
            return Ok(StatementHistory::default());
        };
        let entries: Vec<_> = self
            .entries
            .entries()
            .into_iter()
            .filter(|entry| {
                entry.workspace_id() == statement.workspace_id
                    && entry.book_id() == statement.book_id
            })
            .collect();
        let imported = self.imported.lock().unwrap();
        Ok(StatementHistory {
            imported: imported
                .iter()
                .filter(|(account_id, line)| {
                    *account_id == statement.account_id
                        && entries.iter().any(|entry| entry.id() == line.entry_id)
                })
                .map(|(_, line)| line.clone())
                .collect(),
            entries: entries
                .into_iter()
                .filter(|entry| {
                    let data = entry.data();
                    let (first_day, last_day) = match entry.is_awaited_commission() {
                        true => far,
                        false => near,
                    };
                    data.status != EntryStatus::Cancelled
                        && data.account_id.is_none_or(|id| id == statement.account_id)
                        && (first_day..=last_day).contains(&data.date)
                })
                .collect(),
        })
    }

    async fn confirm(
        &self,
        confirmation: &StatementConfirmation<'_>,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let statement = confirmation.statement;
        if let Some(ids) = self.entries.ids_of(confirmation.action) {
            return Ok(ids);
        }
        if self.history(statement).await? != *confirmation.known_history {
            return Err(UseCaseError::Conflict("statement import".into()));
        }
        let ids = self
            .entries
            .create(confirmation.batch, confirmation.action)
            .await?;
        let mut statements = self.statements.lock().unwrap();
        statements.retain(|stored| stored.id != statement.id);
        let imported = confirmation.imported.iter().cloned();
        let mut stored = self.imported.lock().unwrap();
        stored.extend(imported.map(|line| (statement.account_id, line)));
        self.events.lock().unwrap().push(confirmation.event.clone());
        Ok(ids)
    }

    async fn clean_up(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let mut statements = self.statements.lock().unwrap();
        statements.retain(|statement| statement.expires_at > now);
        Ok(())
    }
}
