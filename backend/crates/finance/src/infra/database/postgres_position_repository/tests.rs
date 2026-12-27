use std::sync::Arc;

use shared_kernel::Actor;
use time::macros::date;

use super::*;
use crate::application::audit;
use crate::application::entry_batch::EntryBatch;
use crate::application::position_data::audit_fields;
use crate::application::repositories::traits::{
    BookRepository, EntryRepository, LoanChange, LoanPaymentChange, LoanPaymentRepository,
    NetWorthRepository,
};
use crate::enterprise::entities::{
    AssetData, Book, CardDebtData, Entry, Loan, LoanData, LoanPayment,
};
use crate::enterprise::value_objects::{BillingDay, BookKind, EntryGroup};
use crate::infra::database::{
    PostgresBookRepository, PostgresEntryRepository, PostgresLoanPaymentRepository,
    PostgresNetWorthRepository,
};
use crate::test_support::fictional_year::TODAY;
use crate::test_support::{Catalog, asset_data, card_debt_data, cents, loan_data, migrated, owner};

struct Scene {
    pool: PgPool,
    ana: Actor,
    catalog: Catalog,
    positions: Arc<PostgresPositionRepository>,
    payments: PostgresLoanPaymentRepository,
}

impl Scene {
    async fn new(pool: PgPool) -> Self {
        migrated(&pool).await;
        let ana = owner(Uuid::now_v7());
        Self {
            catalog: Catalog::stored(&pool, ana.workspace_id()).await,
            positions: Arc::new(PostgresPositionRepository::new(pool.clone())),
            payments: PostgresLoanPaymentRepository::new(pool.clone()),
            ana,
            pool,
        }
    }

    fn record<D: PositionData>(&self, data: D) -> BookRecord<D> {
        let book = &self.catalog.book;
        BookRecord::new(book.workspace_id, book.book_id, data).unwrap()
    }

    fn event<D: PositionData>(&self, record: &BookRecord<D>) -> OutboxEvent {
        audit::created(&self.ana, D::ENTITY, record.id(), audit_fields(record)).unwrap()
    }

    fn action<D: PositionData>(&self) -> Action {
        Action::new(&self.ana, D::REGISTER, Uuid::now_v7())
    }

    async fn create<D: StoredPosition>(&self, data: D) -> Result<BookRecord<D>, UseCaseError> {
        let record = self.record(data);
        let event = self.event(&record);
        self.positions
            .create(&record, &self.action::<D>(), &event)
            .await?;
        Ok(record)
    }

    async fn update<D: StoredPosition>(
        &self,
        before: &BookRecord<D>,
        data: D,
    ) -> Result<BookRecord<D>, UseCaseError> {
        let after = BookRecord::restore(
            before.id(),
            before.workspace_id(),
            before.book_id(),
            data,
            before.version() + 1,
            false,
        );
        let event = self.event(before);
        self.positions.update(before, &after, &event).await?;
        Ok(after)
    }

    async fn remove<D: StoredPosition>(&self, record: &BookRecord<D>) -> Result<(), UseCaseError> {
        let event = self.event(record);
        self.positions.remove(record, &event).await
    }

    async fn list<D: StoredPosition>(&self) -> Vec<BookRecord<D>> {
        let book = &self.catalog.book;
        self.positions
            .list(book.workspace_id, book.book_id)
            .await
            .unwrap()
    }

    fn payment(&self, loan: &Loan) -> (Loan, LoanPayment, LoanChange) {
        let (after, payment, entry) = loan
            .paid(
                &self.catalog.book,
                loan.data().paid_installments + 1,
                self.catalog.category(EntryGroup::Expense),
                date!(2026 - 01 - 10),
                cents(130_000),
            )
            .unwrap();
        let change = LoanChange {
            before: loan.clone(),
            after: after.clone(),
            payment: LoanPaymentChange::Recorded(payment.clone()),
            batch: EntryBatch::new(&self.ana).create([entry]),
            event: self.event(loan),
        };
        (after, payment, change)
    }

    async fn entry(&self, id: Uuid) -> Option<Entry> {
        let book = &self.catalog.book;
        PostgresEntryRepository::new(self.pool.clone())
            .find(book.workspace_id, book.book_id, &[id])
            .await
            .unwrap()
            .pop()
    }

    async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

async fn stores_changes_and_removes<D: StoredPosition>(scene: &Scene, data: D, other: D) {
    let first = scene.create(data).await.unwrap();
    assert_eq!(scene.list::<D>().await, std::slice::from_ref(&first));
    let changed = scene.update(&first, other).await.unwrap();
    assert_eq!(scene.list::<D>().await, std::slice::from_ref(&changed));
    for stale in [
        scene.update(&first, first.data().clone()).await.map(|_| ()),
        scene.remove(&first).await,
    ] {
        assert!(matches!(stale, Err(UseCaseError::Conflict(_))));
    }

    let positions = &scene.positions;
    let (workspace_id, book_id) = (changed.workspace_id(), changed.book_id());
    let another = Catalog::stored(&scene.pool, workspace_id)
        .await
        .book
        .book_id;
    for (workspace_id, book_id) in [(Uuid::now_v7(), book_id), (workspace_id, another)] {
        let listed: Vec<BookRecord<D>> = positions.list(workspace_id, book_id).await.unwrap();
        assert_eq!(listed, []);
        let found: Option<BookRecord<D>> = positions
            .find(workspace_id, book_id, changed.id())
            .await
            .unwrap();
        assert_eq!(found, None);
        let foreign = |version| {
            let data = changed.data().clone();
            BookRecord::restore(changed.id(), workspace_id, book_id, data, version, false)
        };
        let event = scene.event(&changed);
        let refused = positions.update(&foreign(2), &foreign(3), &event).await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        let refused = positions.remove(&foreign(2), &event).await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    }
    assert_eq!(scene.list::<D>().await, std::slice::from_ref(&changed));

    scene.remove(&changed).await.unwrap();
    assert_eq!(scene.list::<D>().await, []);
}

#[sqlx::test(migrations = false)]
async fn every_kind_is_stored_whole_and_never_reached_from_elsewhere(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let debt = CardDebtData {
        card_id: Some(scene.catalog.card),
        external_reference: Some("linha 1".into()),
        ..card_debt_data()
    };
    let other = CardDebtData {
        name: "Outra".into(),
        balance: cents(1),
        card_id: None,
        ..debt.clone()
    };
    stores_changes_and_removes(&scene, debt, other).await;
    let loan = LoanData {
        monthly_rate: None,
        external_reference: Some("linha 2".into()),
        ..loan_data()
    };
    let other = LoanData {
        name: "Outro".into(),
        total_installments: 600,
        paid_installments: 0,
        next_due_on: date!(2027 - 02 - 28),
        due_day: Some(BillingDay::new("due_day", 31).unwrap()),
        monthly_rate: loan_data().monthly_rate,
        ..loan.clone()
    };
    stores_changes_and_removes(&scene, loan, other).await;
    let asset = AssetData {
        note: Some("Nota".into()),
        external_reference: Some("linha 3".into()),
        ..asset_data(100)
    };
    let other = AssetData {
        note: None,
        value: cents(99_999_999_999),
        ..asset.clone()
    };
    stores_changes_and_removes(&scene, asset, other).await;
}

#[sqlx::test(migrations = false)]
async fn a_repeated_action_writes_once_and_a_card_removed_meanwhile_is_refused(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let action = scene.action::<AssetData>();
    let mut ids = Vec::new();
    for _ in 0..2 {
        let record = scene.record(asset_data(100));
        let event = scene.event(&record);
        let id = scene.positions.create(&record, &action, &event).await;
        ids.push(id.unwrap());
    }
    assert_eq!(ids[0], ids[1]);
    let find = async |action: &Action| {
        let positions: &dyn PositionRepository<AssetData> = scene.positions.as_ref();
        positions.registered_by(action).await.unwrap()
    };
    assert_eq!(find(&action).await, Some(ids[0]));
    assert_eq!(find(&scene.action::<AssetData>()).await, None);
    assert_eq!(scene.list::<AssetData>().await.len(), 1);
    assert_eq!(scene.count("kernel.outbox").await, 1);

    let with_card = CardDebtData {
        card_id: Some(scene.catalog.card),
        ..card_debt_data()
    };
    let debt = scene.create(with_card.clone()).await.unwrap();
    let without_card = scene.create(card_debt_data()).await.unwrap();
    sqlx::query("UPDATE finance.cards SET deleted_at = now()")
        .execute(&scene.pool)
        .await
        .unwrap();
    let refused = scene.create(with_card.clone()).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    let refused = scene.update(&without_card, with_card.clone()).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    let kept = CardDebtData {
        balance: cents(5),
        ..with_card
    };
    scene.update(&debt, kept).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_list_stops_at_500(pool: PgPool) {
    let scene = Scene::new(pool).await;
    sqlx::query(
        "INSERT INTO finance.assets \
         (id, workspace_id, book_id, name, kind, value_cents, valued_on, version) \
         SELECT gen_random_uuid(), $1, $2, 'Bem', 'other', 1, '2026-01-01', 1 \
         FROM generate_series(1, 499)",
    )
    .bind(scene.catalog.book.workspace_id)
    .bind(scene.catalog.book.book_id)
    .execute(&scene.pool)
    .await
    .unwrap();
    let last = scene.create(asset_data(1)).await.unwrap();
    let refused = scene.create(asset_data(1)).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    scene.remove(&last).await.unwrap();
    scene.create(asset_data(1)).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_book_with_a_debt_a_loan_or_an_asset_is_not_removed(pool: PgPool) {
    async fn keeps<D: StoredPosition>(scene: &Scene, data: D) {
        let books = PostgresBookRepository::new(scene.pool.clone());
        let ids = &scene.catalog.book;
        let book = Book::restore(
            ids.book_id,
            ids.workspace_id,
            "Empresa".into(),
            BookKind::Business,
            1,
        );
        let record = scene.create(data).await.unwrap();
        let refused = books.remove(&book, &scene.event(&record)).await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        scene.remove(&record).await.unwrap();
    }
    let scene = Scene::new(pool).await;
    keeps(&scene, card_debt_data()).await;
    keeps(&scene, loan_data()).await;
    keeps(&scene, asset_data(1)).await;
}

#[sqlx::test(migrations = false)]
async fn a_payment_and_its_undoing_write_everything_or_nothing(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let loan = scene.create(loan_data()).await.unwrap();
    let (paid, payment, change) = scene.payment(&loan);
    let (_, _, rival) = scene.payment(&loan);
    scene.payments.save(&change).await.unwrap();
    let refused = scene.payments.save(&rival).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert_eq!(scene.count("finance.entries").await, 1);
    assert_eq!(scene.count("finance.loan_payments").await, 1);
    assert_eq!(scene.list::<LoanData>().await, std::slice::from_ref(&paid));

    let last = async |workspace_id, book_id| {
        let payments = scene.payments.last(workspace_id, book_id, loan.id(), 5);
        payments.await.unwrap()
    };
    let (workspace_id, book_id) = (loan.workspace_id(), loan.book_id());
    assert_eq!(
        last(workspace_id, book_id).await,
        std::slice::from_ref(&payment)
    );
    assert_eq!(last(Uuid::now_v7(), book_id).await, []);
    assert_eq!(last(workspace_id, Uuid::now_v7()).await, []);

    let fewer = LoanData {
        paid_installments: 30,
        ..paid.data().clone()
    };
    let refused = scene.update(&paid, fewer).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    let refused = scene.remove(&paid).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));

    let undone = paid.payment_undone(&payment, TODAY).unwrap();
    let entry = scene.entry(payment.entry_id).await.unwrap();
    let undoing = LoanChange {
        before: paid.clone(),
        after: undone.clone(),
        payment: LoanPaymentChange::Undone(payment.clone()),
        batch: EntryBatch::new(&scene.ana).remove(entry),
        event: scene.event(&paid),
    };
    scene.payments.save(&undoing).await.unwrap();
    let refused = scene.payments.save(&undoing).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert_eq!(scene.entry(payment.entry_id).await, None);
    assert_eq!(last(workspace_id, book_id).await, []);

    let (again, _, change) = scene.payment(&undone);
    scene.payments.save(&change).await.unwrap();
    assert_eq!(scene.list::<LoanData>().await, [again]);
}

#[sqlx::test(migrations = false)]
async fn two_people_recording_the_same_installment_at_once_record_it_once(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let loan = scene.create(loan_data()).await.unwrap();
    let (_, _, first) = scene.payment(&loan);
    let (_, _, second) = scene.payment(&loan);
    let saved = tokio::join!(scene.payments.save(&first), scene.payments.save(&second));
    let results = [saved.0, saved.1];
    assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
    assert!(
        results
            .iter()
            .any(|result| matches!(result, Err(UseCaseError::Conflict(_))))
    );
    assert_eq!(scene.count("finance.entries").await, 1);
    assert_eq!(
        scene.list::<LoanData>().await[0].data().paid_installments,
        31
    );
}

#[sqlx::test(migrations = false)]
async fn net_worth_counts_only_what_is_active_in_the_book(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let gone = scene.create(asset_data(7)).await.unwrap();
    scene.remove(&gone).await.unwrap();
    scene.create(asset_data(5_000)).await.unwrap();
    scene.create(card_debt_data()).await.unwrap();
    let loan = scene.create(loan_data()).await.unwrap();
    let repository = PostgresNetWorthRepository::new(scene.pool.clone());
    let worth = async |workspace_id, book_id| {
        let worth = repository.net_worth(workspace_id, book_id, TODAY);
        worth.await.unwrap()
    };
    let own = worth(loan.workspace_id(), loan.book_id()).await;
    assert_eq!(
        (own.assets, own.card_debts, own.loans),
        (5_000, 320_000, 1_959_070)
    );
    let another = Catalog::stored(&scene.pool, loan.workspace_id()).await;
    for (workspace_id, book_id) in [
        (Uuid::now_v7(), loan.book_id()),
        (loan.workspace_id(), another.book.book_id),
    ] {
        assert_eq!(worth(workspace_id, book_id).await.total(), 0);
    }
}
