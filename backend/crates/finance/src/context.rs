use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::ports::{DealDirectory, FinanceMembers};
use crate::application::repositories::traits::{
    BookRepository, BookViewer, CommissionRepository, EntryRepository, TransferRepository,
};
use crate::application::usecases::charge::ChargeDesk;
use crate::application::usecases::commission::CommissionDesk;
use crate::enterprise::value_objects::BookKind;
use crate::infra::database::{
    PostgresBookRepository, PostgresChargeRepository, PostgresCommissionRepository,
    PostgresEntryListRepository, PostgresEntryRepository, PostgresTransferRepository,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenBook {
    pub id: Uuid,
    pub is_personal: bool,
}

#[derive(Clone)]
pub struct FinanceContext {
    pub(crate) pool: PgPool,
    pub(crate) members: Arc<dyn FinanceMembers>,
    deals: Option<Arc<dyn DealDirectory>>,
}

impl FinanceContext {
    pub fn new(pool: PgPool, members: Arc<dyn FinanceMembers>) -> Self {
        Self {
            pool,
            members,
            deals: None,
        }
    }

    pub fn with_deals(self, deals: Arc<dyn DealDirectory>) -> Self {
        Self {
            deals: Some(deals),
            ..self
        }
    }

    /// The ones among `ids` that this person may open on screen. A removed book counts as live.
    pub async fn books_seen(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Vec<SeenBook>, UseCaseError> {
        let member_id = match self.book_access().viewer(actor).await {
            Ok(BookViewer::Owner) => None,
            Ok(BookViewer::Member(id)) => Some(id),
            Err(UseCaseError::Forbidden) => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let seen: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT b.id, b.kind = $4 FROM finance.books b WHERE b.workspace_id = $1 \
             AND b.id = ANY ($2) AND ($3::uuid IS NULL OR EXISTS (SELECT 1 FROM finance.book_access a \
             WHERE a.workspace_id = b.workspace_id AND a.book_id = b.id AND a.member_id = $3))",
        )
        .bind(actor.workspace_id())
        .bind(ids)
        .bind(member_id)
        .bind(BookKind::Personal.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(seen
            .into_iter()
            .map(|(id, is_personal)| SeenBook { id, is_personal })
            .collect())
    }

    pub(crate) fn book_access(&self) -> BookAccess {
        BookAccess::new(self.book_repository(), self.members.clone())
    }

    pub(crate) fn book_repository(&self) -> Arc<dyn BookRepository> {
        Arc::new(PostgresBookRepository::new(self.pool.clone()))
    }

    pub(crate) fn entry_repository(&self) -> Arc<dyn EntryRepository> {
        Arc::new(PostgresEntryRepository::new(self.pool.clone()))
    }

    pub(crate) fn charge_desk(&self) -> ChargeDesk {
        ChargeDesk::new(
            self.book_access(),
            self.members.clone(),
            self.entry_repository(),
            Arc::new(PostgresChargeRepository::new(self.pool.clone())),
        )
    }

    pub(crate) fn commission_desk(&self) -> CommissionDesk {
        CommissionDesk::new(
            self.book_access(),
            self.entry_repository(),
            Arc::new(PostgresEntryListRepository::new(self.pool.clone())),
            Arc::new(PostgresCommissionRepository::new(self.pool.clone())),
            self.deals.clone(),
        )
    }

    pub(crate) fn transfer_repository(&self) -> Arc<dyn TransferRepository> {
        Arc::new(PostgresTransferRepository::new(self.pool.clone()))
    }
}
