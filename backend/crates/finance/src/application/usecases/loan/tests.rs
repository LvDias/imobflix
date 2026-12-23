use std::sync::Arc;

use serde_json::json;
use shared_kernel::{Actor, UseCaseError};
use time::macros::date;
use uuid::Uuid;

use super::LoanDesk;
use super::list::{ListLoansRequest, ListLoansUseCase};
use super::list_payments::{ListLoanPaymentsRequest, ListLoanPaymentsUseCase};
use super::pay::{PayLoanRequest, PayLoanUseCase};
use super::undo_payment::{UndoLoanPaymentRequest, UndoLoanPaymentUseCase};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::fakes::{
    InMemoryLoanPaymentRepository, InMemoryPositionRepository,
};
use crate::application::repositories::traits::EntryRepository;
use crate::application::usecases::position::scene::{Scene, field, status};
use crate::enterprise::entities::{EntryData, Loan, LoanData, LoanPayment};
use crate::enterprise::value_objects::{EntryGroup, EntryOrigin};
use crate::test_support::{cents, loan_data};

struct Loans {
    scene: Scene,
    desk: LoanDesk,
    stored: Arc<InMemoryPositionRepository<LoanData>>,
}

impl Loans {
    fn new() -> Self {
        let scene = Scene::new();
        let stored = Arc::new(InMemoryPositionRepository::default());
        let payments = InMemoryLoanPaymentRepository::new(stored.clone(), scene.entries.clone());
        Self {
            desk: LoanDesk {
                positions: scene.desk(stored.clone()),
                payment_repository: Arc::new(payments),
            },
            scene,
            stored,
        }
    }

    async fn register(&self) -> Loan {
        let desk = &self.desk.positions;
        self.scene.register(desk, loan_data()).await.unwrap()
    }

    async fn pay_as(
        &self,
        who: &Actor,
        loan: &Loan,
        number: u16,
        category_id: Uuid,
    ) -> Result<Loan, UseCaseError> {
        let request = PayLoanRequest {
            book_id: loan.book_id(),
            loan_id: loan.id(),
            number,
            category_id,
            date: date!(2026 - 01 - 14),
            amount: cents(130_000),
        };
        let use_case = PayLoanUseCase::new(self.desk.clone());
        Ok(use_case.handle(who, request).await?.data)
    }

    async fn pay(&self, loan: &Loan, number: u16) -> Result<Loan, UseCaseError> {
        let category_id = self.scene.company.category(EntryGroup::Expense);
        self.pay_as(&self.scene.owner, loan, number, category_id)
            .await
    }

    async fn payments(&self, who: &Actor, loan: &Loan) -> Result<Vec<LoanPayment>, UseCaseError> {
        let request = ListLoanPaymentsRequest {
            book_id: loan.book_id(),
            loan_id: loan.id(),
        };
        let use_case = ListLoanPaymentsUseCase::new(self.desk.clone());
        Ok(use_case.handle(who, request).await?.data)
    }

    async fn undo(&self, who: &Actor, loan: &Loan, payment_id: Uuid) -> Result<Loan, UseCaseError> {
        let request = UndoLoanPaymentRequest {
            book_id: loan.book_id(),
            loan_id: loan.id(),
            payment_id,
        };
        let use_case = UndoLoanPaymentUseCase::new(self.desk.clone());
        Ok(use_case.handle(who, request).await?.data)
    }
}

#[tokio::test]
async fn a_payment_creates_the_expense_and_counts_one_installment_once() {
    let loans = Loans::new();
    let loan = loans.register().await;
    let paid = loans.pay(&loan, 31).await.unwrap();
    assert_eq!(paid.data().paid_installments, 31);
    assert_eq!(paid.data().next_due_on, date!(2026 - 03 - 10));
    assert!(paid.data().installment == loan.data().installment);

    let entries = loans.scene.entries.entries();
    assert_eq!(entries.len(), 1);
    let entry = entries[0].data();
    assert_eq!(entries[0].group(), EntryGroup::Expense);
    assert_eq!(entry.origin, EntryOrigin::Loan(loan.id()));
    assert_eq!(entry.amount.cents(), 130_000);
    assert_eq!(entry.date, date!(2026 - 01 - 14));
    assert_eq!(
        loans.stored.events()[1].payload["changes"],
        json!({ "paid_installments": [30, 31], "next_due_on": ["2026-02-10", "2026-03-10"] })
    );

    assert!(matches!(
        loans.pay(&loan, 31).await,
        Err(UseCaseError::Refused(_))
    ));
    assert_eq!(status(loans.pay(&loan, 33).await), 409);
    assert_eq!(loans.scene.entries.entries().len(), 1);
}

#[tokio::test]
async fn the_last_installment_is_undone_first_and_takes_its_expense_away() {
    let loans = Loans::new();
    let owner = &loans.scene.owner;
    let loan = loans.register().await;
    for number in 31..=36 {
        loans.pay(&loan, number).await.unwrap();
    }
    let shown = loans.payments(owner, &loan).await.unwrap();
    let numbers: Vec<u16> = shown.iter().map(|payment| payment.number).collect();
    assert_eq!(numbers, [36, 35, 34, 33, 32]);

    let earlier = loans.undo(owner, &loan, shown[1].id).await;
    assert!(matches!(earlier, Err(UseCaseError::Refused(_))));
    let undone = loans.undo(owner, &loan, shown[0].id).await.unwrap();
    assert_eq!(undone.data().paid_installments, 35);
    let again = loans.undo(owner, &loan, shown[0].id).await;
    assert_eq!(status(again), 409);
    let entries = loans.scene.entries.entries();
    assert_eq!(entries.len(), 5);
    assert!(entries.iter().all(|entry| entry.id() != shown[0].entry_id));
    loans.pay(&loan, 36).await.unwrap();
}

#[tokio::test]
async fn an_expense_paired_with_another_book_keeps_the_payment() {
    let loans = Loans::new();
    let owner = &loans.scene.owner;
    let loan = loans.register().await;
    loans.pay(&loan, 31).await.unwrap();
    let before = loans.scene.entries.entries().remove(0);
    let paired = EntryData {
        transfer_id: Some(Uuid::now_v7()),
        ..before.data().clone()
    };
    let after = before
        .changed(&loans.scene.company.book, before.version(), paired)
        .unwrap();
    let batch = EntryBatch::new(owner).update(before, after);
    loans.scene.entries.save(&batch).await.unwrap();
    let payment = loans.payments(owner, &loan).await.unwrap().remove(0);
    let refused = loans.undo(owner, &loan, payment.id).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    assert_eq!(loans.stored.records()[0].data().paid_installments, 31);
}

#[tokio::test]
async fn a_loan_is_paid_only_from_its_own_book_by_who_opens_it() {
    let loans = Loans::new();
    let scene = &loans.scene;
    let loan = loans.register().await;
    let foreign = scene.personal.category(EntryGroup::Expense);
    let refused = loans.pay_as(&scene.owner, &loan, 31, foreign).await;
    assert_eq!(field(refused).as_deref(), Some("category"));
    let own = scene.company.category(EntryGroup::Expense);
    let refused = loans.pay_as(&scene.outsider, &loan, 31, own).await;
    assert_eq!(status(refused), 404);
    assert!(scene.entries.entries().is_empty());

    let nothing = loans.undo(&scene.owner, &loan, Uuid::now_v7()).await;
    assert_eq!(status(nothing), 404);
    loans.pay(&loan, 31).await.unwrap();
    let payment = loans.payments(&scene.owner, &loan).await.unwrap().remove(0);
    let refused = loans.undo(&scene.outsider, &loan, payment.id).await;
    assert_eq!(status(refused), 404);
    assert_eq!(status(loans.payments(&scene.outsider, &loan).await), 404);

    let use_case = ListLoansUseCase::new(loans.desk.clone());
    let request = || ListLoansRequest {
        book_id: scene.book_id(),
    };
    loans.register().await;
    let listed = use_case.handle(&scene.owner, request()).await.unwrap();
    let owed: Vec<i64> = listed
        .data
        .iter()
        .map(|listed| listed.outstanding)
        .collect();
    let expected: Vec<i64> = listed
        .data
        .iter()
        .map(|listed| listed.loan.outstanding())
        .collect();
    assert_eq!(owed, expected);
    assert_ne!(owed[0], owed[1]);
    assert_eq!(listed.total, owed[0] + owed[1]);
    let refused = use_case.handle(&scene.outsider, request()).await;
    assert_eq!(status(refused), 404);
}
