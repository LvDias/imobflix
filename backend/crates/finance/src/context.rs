use std::sync::Arc;

use sqlx::PgPool;

use crate::application::book_access::BookAccess;
use crate::application::ports::FinanceMembers;
use crate::application::repositories::traits::{
    BookRepository, EntryRepository, TransferRepository,
};
use crate::application::usecases::charge::ChargeDesk;
use crate::infra::database::{
    PostgresBookRepository, PostgresChargeRepository, PostgresEntryRepository,
    PostgresTransferRepository,
};

#[derive(Clone)]
pub struct FinanceContext {
    pub(crate) pool: PgPool,
    pub(crate) members: Arc<dyn FinanceMembers>,
}

impl FinanceContext {
    pub fn new(pool: PgPool, members: Arc<dyn FinanceMembers>) -> Self {
        Self { pool, members }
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

    pub(crate) fn transfer_repository(&self) -> Arc<dyn TransferRepository> {
        Arc::new(PostgresTransferRepository::new(self.pool.clone()))
    }
}
