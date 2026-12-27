use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::ports::{
    DealDirectory, FinanceMembers, PersonalBooksInChat, RentalFeeDirectory,
};
use crate::application::repositories::traits::{
    BookRepository, BookViewer, CommissionRepository, EntryRepository, TransferRepository,
};
use crate::application::usecases::charge::ChargeDesk;
use crate::application::usecases::commission::CommissionDesk;
use crate::application::usecases::invoice::InvoiceDesk;
use crate::application::usecases::rental_fee::RentalFeeDesk;
use crate::enterprise::value_objects::BookKind;
use crate::infra::database::{
    PostgresBookRepository, PostgresChargeRepository, PostgresCommissionRepository,
    PostgresEntryListRepository, PostgresEntryRepository, PostgresInvoiceRepository,
    PostgresRentalFeeRepository, PostgresTransferRepository,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenBook {
    pub id: Uuid,
    /// False for a personal book that the owner did not turn on for the chat.
    pub is_open_in_chat: bool,
}

#[derive(Clone)]
pub struct FinanceContext {
    pub(crate) pool: PgPool,
    pub(crate) members: Arc<dyn FinanceMembers>,
    deals: Option<Arc<dyn DealDirectory>>,
    personal_in_chat: Option<Arc<dyn PersonalBooksInChat>>,
    /// `ACCOUNT_BALANCES_ENABLED`: off, the routes of the balance of an account do not exist.
    pub(crate) account_balances_enabled: bool,
    /// `UNDO_IMPORT_ENABLED`: off, the routes that undo an import do not exist. What they need is recorded all the same.
    pub(crate) undo_import_enabled: bool,
    /// `AUTO_CHARGES_ENABLED`: off, no charge is marked to enter the book by itself.
    pub(crate) auto_charges_enabled: bool,
}

impl FinanceContext {
    pub fn new(pool: PgPool, members: Arc<dyn FinanceMembers>) -> Self {
        Self {
            pool,
            members,
            deals: None,
            personal_in_chat: None,
            account_balances_enabled: false,
            undo_import_enabled: false,
            auto_charges_enabled: false,
        }
    }

    pub fn with_account_balances(self, account_balances_enabled: bool) -> Self {
        Self {
            account_balances_enabled,
            ..self
        }
    }

    pub fn with_undo_import(self, undo_import_enabled: bool) -> Self {
        Self {
            undo_import_enabled,
            ..self
        }
    }

    pub fn with_auto_charges(self, auto_charges_enabled: bool) -> Self {
        Self {
            auto_charges_enabled,
            ..self
        }
    }

    pub fn with_deals(self, deals: Arc<dyn DealDirectory>) -> Self {
        Self {
            deals: Some(deals),
            ..self
        }
    }

    pub fn with_personal_in_chat(self, choice: Arc<dyn PersonalBooksInChat>) -> Self {
        Self {
            personal_in_chat: Some(choice),
            ..self
        }
    }

    pub async fn has_personal_book(&self, actor: &Actor) -> Result<bool, UseCaseError> {
        let books = self.book_access().list(actor).await?;
        Ok(books.iter().any(|book| book.kind() == BookKind::Personal))
    }

    /// The ones among `ids` that this person may open on screen. A removed book counts as live.
    pub async fn books_seen(
        &self,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<Vec<SeenBook>, UseCaseError> {
        let access = self.book_access();
        let member_id = match access.viewer(actor).await {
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
        let is_personal_on = access.is_personal_on_in_chat(actor).await?;
        Ok(seen
            .into_iter()
            .map(|(id, is_personal)| SeenBook {
                id,
                is_open_in_chat: !is_personal || is_personal_on,
            })
            .collect())
    }

    pub(crate) fn book_access(&self) -> BookAccess {
        BookAccess::new(self.book_repository(), self.members.clone())
            .with_personal_in_chat(self.personal_in_chat.clone())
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

    pub(crate) fn invoice_desk(&self) -> InvoiceDesk {
        InvoiceDesk::new(
            self.book_access(),
            self.entry_repository(),
            Arc::new(PostgresEntryListRepository::new(self.pool.clone())),
            Arc::new(PostgresInvoiceRepository::new(self.pool.clone())),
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

    pub(crate) fn rental_fee_desk(&self, rentals: Arc<dyn RentalFeeDirectory>) -> RentalFeeDesk {
        RentalFeeDesk {
            book_access: self.book_access(),
            entry_repository: self.entry_repository(),
            entry_list_repository: Arc::new(PostgresEntryListRepository::new(self.pool.clone())),
            rental_fee_repository: Arc::new(PostgresRentalFeeRepository::new(self.pool.clone())),
            rentals,
        }
    }

    pub(crate) fn transfer_repository(&self) -> Arc<dyn TransferRepository> {
        Arc::new(PostgresTransferRepository::new(self.pool.clone()))
    }
}
