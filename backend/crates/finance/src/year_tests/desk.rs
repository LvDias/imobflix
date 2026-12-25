use std::sync::Arc;

use shared_kernel::{Actor, PageRequest};
use sqlx::PgPool;
use time::Date;
use uuid::Uuid;

use crate::application::ports::{FinanceMember, InMemoryFinanceMembers};
use crate::application::repositories::traits::{
    BudgetRepository, ReconciliationTotal, ReportRepository,
};
use crate::application::usecases::asset::get_net_worth::{GetNetWorthRequest, GetNetWorthUseCase};
use crate::application::usecases::book::register::{RegisterBookRequest, RegisterBookUseCase};
use crate::application::usecases::budget::list::{ListBudgetsRequest, ListBudgetsUseCase};
use crate::application::usecases::budget::register::{
    RegisterBudgetRequest, RegisterBudgetUseCase,
};
use crate::application::usecases::budget::update::{UpdateBudgetRequest, UpdateBudgetUseCase};
use crate::application::usecases::card_debt::simulate_payoff::{
    PayoffSimulation, SimulatePayoffRequest, SimulatePayoffUseCase,
};
use crate::application::usecases::catalog::register::{
    RegisterRecordRequest, RegisterRecordUseCase,
};
use crate::application::usecases::entry::list::{
    ListEntriesRequest, ListEntriesResponse, ListEntriesUseCase,
};
use crate::application::usecases::entry::register::{RegisterEntryRequest, RegisterEntryUseCase};
use crate::application::usecases::entry::{EntryDesk, EntryFields};
use crate::application::usecases::invoice::InvoiceDesk;
use crate::application::usecases::invoice::get::{
    GetInvoiceRequest, GetInvoiceUseCase, InvoiceDetails,
};
use crate::application::usecases::invoice::list_cards::{
    CardUsage, ListCardUsageRequest, ListCardUsageUseCase,
};
use crate::application::usecases::invoice::pay::{PayInvoiceRequest, PayInvoiceUseCase};
use crate::application::usecases::loan::LoanDesk;
use crate::application::usecases::position::PositionDesk;
use crate::application::usecases::position::register::{
    RegisterPositionRequest, RegisterPositionUseCase,
};
use crate::application::usecases::reconciliation::get::{
    GetReconciliationRequest, GetReconciliationResponse, GetReconciliationUseCase,
};
use crate::application::usecases::report::get_cash_flow::{
    CashFlow, GetCashFlowRequest, GetCashFlowUseCase,
};
use crate::application::usecases::report::get_summary::{
    GetSummaryRequest, GetSummaryUseCase, Summary,
};
use crate::application::usecases::report::set_opening_balance::{
    SetOpeningBalanceRequest, SetOpeningBalanceUseCase,
};
use crate::application::usecases::reserve::get::{GetReserveRequest, GetReserveUseCase};
use crate::application::usecases::transfer::TransferDesk;
use crate::context::FinanceContext;
use crate::enterprise::entities::{
    AccountData, BookCatalog, BudgetMonth, CardData, NetWorth, Reserve,
};
use crate::enterprise::value_objects::{BookKind, EntryGroup, EntryStatus, Month};
use crate::infra::database::{
    PostgresBudgetRepository, PostgresCatalogRepository, PostgresEntryListRepository,
    PostgresInvoiceRepository, PostgresLoanPaymentRepository, PostgresNetWorthRepository,
    PostgresPositionRepository, PostgresReportRepository, PostgresReserveRepository,
    StoredPosition,
};
use crate::test_support::fictional_year::TODAY;
use crate::test_support::{cents, member};

pub struct Desk {
    pub context: FinanceContext,
    pub actor: Actor,
    pub responsible: FinanceMember,
}

impl Desk {
    pub fn new(pool: &PgPool, actor: Actor) -> Self {
        let responsible = FinanceMember {
            is_owner: true,
            ..member(actor.user_id())
        };
        let members = Arc::new(InMemoryFinanceMembers::default());
        members.set(actor.workspace_id(), vec![responsible.clone()]);
        Self {
            context: FinanceContext::new(pool.clone(), members),
            actor,
            responsible,
        }
    }

    pub fn entries(&self) -> EntryDesk {
        let pool = &self.context.pool;
        EntryDesk::new(
            self.context.book_access(),
            self.context.entry_repository(),
            Arc::new(PostgresEntryListRepository::new(pool.clone())),
            Arc::new(PostgresInvoiceRepository::new(pool.clone())),
        )
    }

    pub fn invoices(&self) -> InvoiceDesk {
        let pool = &self.context.pool;
        InvoiceDesk::new(
            self.context.book_access(),
            self.context.entry_repository(),
            Arc::new(PostgresEntryListRepository::new(pool.clone())),
            Arc::new(PostgresInvoiceRepository::new(pool.clone())),
        )
    }

    pub fn transfers(&self) -> TransferDesk {
        TransferDesk::new(
            self.context.book_access(),
            self.context.entry_repository(),
            self.context.transfer_repository(),
        )
    }

    pub fn positions<D: StoredPosition>(&self) -> PositionDesk<D> {
        let pool = self.context.pool.clone();
        PositionDesk {
            book_access: self.context.book_access(),
            entry_repository: self.context.entry_repository(),
            position_repository: Arc::new(PostgresPositionRepository::new(pool)),
        }
    }

    pub fn loans(&self) -> LoanDesk {
        let pool = self.context.pool.clone();
        LoanDesk {
            positions: self.positions(),
            payment_repository: Arc::new(PostgresLoanPaymentRepository::new(pool)),
        }
    }

    fn reports(&self) -> Arc<dyn ReportRepository> {
        Arc::new(PostgresReportRepository::new(self.context.pool.clone()))
    }

    fn budgets(&self) -> Arc<dyn BudgetRepository> {
        Arc::new(PostgresBudgetRepository::new(self.context.pool.clone()))
    }

    pub async fn catalog(&self, book_id: Uuid) -> BookCatalog {
        let entries = self.context.entry_repository();
        let catalog = entries.catalog(self.actor.workspace_id(), book_id);
        catalog.await.unwrap()
    }

    pub async fn open_book(&self, name: &str, kind: BookKind) -> Uuid {
        let use_case = RegisterBookUseCase::new(
            self.context.book_access(),
            self.context.book_repository(),
            self.context.members.clone(),
        );
        let request = RegisterBookRequest {
            action_id: Uuid::now_v7(),
            name: name.into(),
            kind,
            left_out_categories: Vec::new(),
        };
        let opened = use_case.handle(&self.actor, request).await.unwrap();
        opened.data.book.id()
    }

    pub async fn add_account_and_card(&self, book_id: Uuid, card: CardData) {
        let access = self.context.book_access();
        let entries = self.context.entry_repository();
        let catalog = Arc::new(PostgresCatalogRepository::new(self.context.pool.clone()));
        let data = AccountData {
            name: "Conta".into(),
            bank: None,
            last_digits: None,
        };
        RegisterRecordUseCase::new(access.clone(), entries.clone(), catalog.clone())
            .handle(&self.actor, RegisterRecordRequest { book_id, data })
            .await
            .unwrap();
        let data = card;
        RegisterRecordUseCase::new(access, entries, catalog)
            .handle(&self.actor, RegisterRecordRequest { book_id, data })
            .await
            .unwrap();
    }

    pub async fn set_opening(&self, book_id: Uuid, year: i32, amount_cents: i64) {
        let use_case = SetOpeningBalanceUseCase::new(self.context.book_access(), self.reports());
        let request = SetOpeningBalanceRequest {
            book_id,
            year,
            amount_cents,
            version: None,
        };
        use_case.handle(&self.actor, request).await.unwrap();
    }

    pub async fn register(
        &self,
        book_id: Uuid,
        fields: EntryFields,
        installments: Option<u16>,
    ) -> Vec<(Uuid, i32)> {
        let request = RegisterEntryRequest {
            book_id,
            action_id: Uuid::now_v7(),
            fields,
            external_reference: None,
            installments,
        };
        let use_case = RegisterEntryUseCase::new(self.entries());
        let registered = use_case.handle(&self.actor, request).await.unwrap();
        let registered = registered.data.iter();
        registered
            .map(|details| (details.entry.id(), details.entry.version()))
            .collect()
    }

    pub async fn add_position<D: StoredPosition>(&self, book_id: Uuid, data: D) -> Uuid {
        let request = RegisterPositionRequest {
            book_id,
            action_id: Uuid::now_v7(),
            data,
        };
        let use_case = RegisterPositionUseCase::new(self.positions());
        let registered = use_case.handle(&self.actor, request).await.unwrap();
        registered.data.record.id()
    }

    pub async fn set_budget(&self, book_id: Uuid, category_id: Uuid, amounts: &[(u8, i64)]) {
        let month = |number| Month::new(2025, number).unwrap();
        let (first, amount) = amounts[0];
        let use_case = RegisterBudgetUseCase::new(
            self.context.book_access(),
            self.context.entry_repository(),
            self.budgets(),
        );
        let request = RegisterBudgetRequest {
            book_id,
            category_id,
            month: month(first),
            amount: cents(amount),
            external_reference: None,
        };
        let mut budget = use_case.handle(&self.actor, request).await.unwrap().data;
        for (number, amount) in &amounts[1..] {
            let use_case = UpdateBudgetUseCase::new(self.context.book_access(), self.budgets());
            let request = UpdateBudgetRequest {
                book_id,
                id: budget.id(),
                version: budget.version(),
                month: month(*number),
                amount: cents(*amount),
            };
            budget = use_case.handle(&self.actor, request).await.unwrap().data;
        }
    }

    pub async fn pay_invoice(&self, book_id: Uuid, closing_on: Date, paid_on: Date, total: i64) {
        let catalog = self.catalog(book_id).await;
        let request = PayInvoiceRequest {
            book_id,
            card_id: catalog.cards[0].id(),
            closing_on,
            action_id: Uuid::now_v7(),
            total,
            account_id: catalog.accounts[0].id(),
            date: paid_on,
            today: TODAY,
        };
        let use_case = PayInvoiceUseCase::new(self.invoices());
        let paid = use_case.handle(&self.actor, request).await.unwrap().data;
        assert_eq!(paid.payment.total, total);
    }

    pub async fn cash_flow(&self, book_id: Uuid, year: i32) -> CashFlow {
        let use_case = GetCashFlowUseCase::new(self.context.book_access(), self.reports());
        let request = GetCashFlowRequest { book_id, year };
        use_case.handle(&self.actor, request).await.unwrap().data
    }

    pub async fn summary(&self, book_id: Uuid, month: Month) -> Summary {
        let use_case = GetSummaryUseCase::new(self.context.book_access(), self.reports());
        let request = GetSummaryRequest { book_id, month };
        use_case.handle(&self.actor, request).await.unwrap().data
    }

    pub async fn list(
        &self,
        book_id: Uuid,
        month: Option<u8>,
        statuses: Vec<EntryStatus>,
    ) -> ListEntriesResponse {
        let request = ListEntriesRequest {
            book_id,
            page: PageRequest::default(),
            year: Some(2025),
            month,
            groups: Vec::<EntryGroup>::new(),
            statuses,
            category_id: None,
            subcategory_id: None,
            payment_method: None,
            account_id: None,
            card_id: None,
            commission_id: None,
            awaited_in: None,
            text: None,
        };
        let use_case = ListEntriesUseCase::new(self.entries());
        use_case.handle(&self.actor, request).await.unwrap()
    }

    pub async fn card(&self, book_id: Uuid) -> CardUsage {
        let request = ListCardUsageRequest {
            book_id,
            today: TODAY,
        };
        let use_case = ListCardUsageUseCase::new(self.invoices());
        let mut cards = use_case.handle(&self.actor, request).await.unwrap().data;
        assert_eq!(cards.len(), 1);
        cards.remove(0)
    }

    pub async fn invoice(&self, book_id: Uuid, card_id: Uuid, closing_on: Date) -> InvoiceDetails {
        let request = GetInvoiceRequest {
            book_id,
            card_id,
            closing_on,
            today: TODAY,
        };
        let use_case = GetInvoiceUseCase::new(self.invoices());
        use_case.handle(&self.actor, request).await.unwrap().data
    }

    pub async fn budget_month(&self, book_id: Uuid, month: Month) -> BudgetMonth {
        let use_case = ListBudgetsUseCase::new(self.context.book_access(), self.budgets());
        let request = ListBudgetsRequest { book_id, month };
        use_case.handle(&self.actor, request).await.unwrap().data
    }

    pub async fn reserve(&self, book_id: Uuid) -> Reserve {
        let reserves = Arc::new(PostgresReserveRepository::new(self.context.pool.clone()));
        let use_case = GetReserveUseCase::new(self.context.book_access(), reserves);
        let request = GetReserveRequest {
            book_id,
            today: TODAY,
        };
        use_case.handle(&self.actor, request).await.unwrap().data
    }

    pub async fn payoff(&self, book_id: Uuid, extra: i64) -> PayoffSimulation {
        let use_case = SimulatePayoffUseCase::new(self.positions());
        let request = SimulatePayoffRequest { book_id, extra };
        use_case.handle(&self.actor, request).await.unwrap().data
    }

    pub async fn net_worth(&self, book_id: Uuid) -> NetWorth {
        let repository = Arc::new(PostgresNetWorthRepository::new(self.context.pool.clone()));
        let use_case = GetNetWorthUseCase::new(self.context.book_access(), repository);
        let request = GetNetWorthRequest {
            book_id,
            today: TODAY,
        };
        use_case.handle(&self.actor, request).await.unwrap().data
    }

    pub async fn reconciliation(
        &self,
        company_book_id: Uuid,
        personal_book_id: Uuid,
        is_paired: bool,
    ) -> GetReconciliationResponse {
        let use_case = GetReconciliationUseCase::new(
            self.context.book_access(),
            self.context.entry_repository(),
            self.context.transfer_repository(),
        );
        let request = GetReconciliationRequest {
            company_book_id,
            personal_book_id,
            year: 2025,
            is_paired,
            page: PageRequest::default(),
        };
        use_case.handle(&self.actor, request).await.unwrap()
    }
}

pub fn paired_cents(totals: &[ReconciliationTotal], group: EntryGroup, is_paired: bool) -> i64 {
    let mut totals = totals.iter();
    totals
        .find(|total| total.group == group && total.is_paired == is_paired)
        .map_or(0, |total| total.cents)
}
