mod undoing;

use std::sync::Arc;

use rust_decimal::Decimal;
use shared_kernel::Actor;
use time::Duration;
use time::macros::{date, datetime};
use tokio::task::JoinHandle;

use super::*;
use crate::application::action::Action;
use crate::application::book_access::BookAccess;
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::traits::{
    CommissionChange, CommissionRepository, DealReopening, EntryRepository, InvoiceRepository,
};
use crate::application::usecases::commission::reopen::ReopenCommissionUseCase;
use crate::application::usecases::statement_import::confirm::{
    ChosenLine, ConfirmStatementImportRequest, ConfirmStatementImportResponse,
    ConfirmStatementImportUseCase, ConfirmedStatement, OtherAmount, SeenInstallment,
};
use crate::application::usecases::statement_import::register::{
    RegisterStatementImportRequest, RegisterStatementImportUseCase, RegisteredStatement,
};
use crate::application::usecases::statement_import::{StatementImportDesk, StatementPreview};
use crate::enterprise::entities::{ClosedDeal, Commission, Entry, EntryData};
use crate::enterprise::value_objects::{
    CommissionStatus, EntryGroup, EntryOrigin, EntryStatus, LineSituation,
};
use crate::infra::database::{
    PostgresBookRepository, PostgresCommissionRepository, PostgresEntryListRepository,
    PostgresEntryRepository, PostgresInvoiceRepository,
};
use crate::test_support::{Catalog, cents, insert_invoice_payment, migrated, owner};

const NOW: OffsetDateTime = datetime!(2026-12-23 12:00 UTC);

fn desk(pool: &PgPool) -> StatementImportDesk {
    StatementImportDesk::new(
        BookAccess::new(
            Arc::new(PostgresBookRepository::new(pool.clone())),
            Arc::new(InMemoryFinanceMembers::default()),
        ),
        Arc::new(PostgresEntryRepository::new(pool.clone())),
        Arc::new(PostgresEntryListRepository::new(pool.clone())),
        Arc::new(PostgresStatementImportRepository::new(pool.clone())),
    )
}

fn ofx(lines: usize) -> String {
    let transactions: String = (1..=lines)
        .map(|number| {
            format!(
                "<STMTTRN><DTPOSTED>20261222<TRNAMT>-{number}.00<FITID>N{number}\
                 <MEMO>Compra inventada {number}</STMTTRN>"
            )
        })
        .collect();
    format!("OFXHEADER:100\n<OFX>{transactions}</OFX>")
}

type ConfirmationAnswer = Result<ConfirmStatementImportResponse, UseCaseError>;

struct Scene {
    pool: PgPool,
    repository: PostgresStatementImportRepository,
    actor: Actor,
    catalog: Catalog,
}

impl Scene {
    async fn other_account(&self) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.accounts (id, workspace_id, book_id, name, version) \
             VALUES ($1, $2, $3, 'Outra conta', 1)",
        )
        .bind(id)
        .bind(self.actor.workspace_id())
        .bind(self.catalog.book.book_id)
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn new(pool: PgPool) -> Self {
        migrated(&pool).await;
        let actor = owner(Uuid::now_v7());
        let catalog = Catalog::stored(&pool, actor.workspace_id()).await;
        Self {
            repository: PostgresStatementImportRepository::new(pool.clone()),
            pool,
            actor,
            catalog,
        }
    }

    async fn upload(&self, text: &str) -> StatementPreview {
        let request = RegisterStatementImportRequest {
            book_id: self.catalog.book.book_id,
            account_id: self.catalog.account,
            columns: None,
            bytes: text.into(),
            now: NOW,
        };
        let sent = RegisterStatementImportUseCase::new(desk(&self.pool))
            .handle(&self.actor, request)
            .await;
        match sent.map(|response| response.data) {
            Ok(RegisteredStatement::Preview(preview)) => *preview,
            _ => panic!("no preview"),
        }
    }

    fn confirmation(&self, id: Uuid, lines: usize) -> ConfirmStatementImportRequest {
        ConfirmStatementImportRequest {
            book_id: self.catalog.book.book_id,
            id,
            lines: (1..=lines)
                .map(|number| ChosenLine {
                    number,
                    situation: LineSituation::New,
                    category_id: Some(self.catalog.category(EntryGroup::Expense)),
                    settles: None,
                    settles_other: None,
                })
                .collect(),
            now: NOW,
        }
    }

    async fn confirm(&self, id: Uuid, lines: usize) -> Result<ConfirmedStatement, UseCaseError> {
        ConfirmStatementImportUseCase::new(desk(&self.pool))
            .handle(&self.actor, self.confirmation(id, lines))
            .await
            .map(|response| response.data)
    }

    fn settling(&self, id: Uuid, entry_id: Uuid) -> ConfirmStatementImportRequest {
        let line = ChosenLine {
            number: 1,
            situation: LineSituation::Similar,
            category_id: None,
            settles: Some(entry_id),
            settles_other: None,
        };
        ConfirmStatementImportRequest {
            lines: vec![line],
            ..self.confirmation(id, 1)
        }
    }

    async fn settle(&self, id: Uuid, entry_id: Uuid) -> Result<ConfirmedStatement, UseCaseError> {
        ConfirmStatementImportUseCase::new(desk(&self.pool))
            .handle(&self.actor, self.settling(id, entry_id))
            .await
            .map(|response| response.data)
    }

    /// The person saw 1,00 and the line has another amount.
    fn settling_other(&self, id: Uuid, entry_id: Uuid) -> ConfirmStatementImportRequest {
        let line = ChosenLine {
            number: 1,
            situation: LineSituation::New,
            category_id: None,
            settles: None,
            settles_other: Some(SeenInstallment {
                entry_id,
                expected: 100,
            }),
        };
        ConfirmStatementImportRequest {
            lines: vec![line],
            ..self.confirmation(id, 1)
        }
    }

    async fn settle_other(
        &self,
        id: Uuid,
        entry_id: Uuid,
    ) -> Result<ConfirmedStatement, UseCaseError> {
        ConfirmStatementImportUseCase::new(desk(&self.pool))
            .handle(&self.actor, self.settling_other(id, entry_id))
            .await
            .map(|response| response.data)
    }

    async fn entry(&self, id: Uuid) -> Entry {
        let entries = PostgresEntryRepository::new(self.pool.clone());
        let (workspace_id, book_id) = (self.actor.workspace_id(), self.catalog.book.book_id);
        let mut found = entries.find(workspace_id, book_id, &[id]).await.unwrap();
        found.remove(0)
    }

    async fn turn(&self, id: Uuid, status: EntryStatus) {
        let before = self.entry(id).await;
        let data = EntryData {
            status,
            ..before.data().clone()
        };
        let after = before.changed(&self.catalog.book, before.version(), data);
        let batch = EntryBatch::new(&self.actor).update(before, after.unwrap());
        let entries = PostgresEntryRepository::new(self.pool.clone());
        entries.save(&batch).await.unwrap();
    }

    fn awaited(&self, commission: Uuid) -> EntryData {
        EntryData {
            date: date!(2026 - 11 - 10),
            amount: cents(100),
            status: EntryStatus::Pending,
            origin: EntryOrigin::Commission(commission),
            ..self.catalog.entry(EntryGroup::Income)
        }
    }

    /// Its deal was closed, and it waits for one installment.
    async fn closed_deal(&self) -> (Uuid, DealReopening) {
        let deal = ClosedDeal {
            deal_id: Uuid::now_v7(),
            closing_id: Uuid::now_v7(),
            closed_on: date!(2026 - 11 - 10),
            sale_value: 10_000,
            fee: 100,
            fee_percentage: Decimal::ONE,
        };
        let reopening = DealReopening {
            workspace_id: self.actor.workspace_id(),
            deal_id: deal.deal_id,
            closing_id: deal.closing_id,
            reopened_at: NOW,
        };
        let before = Commission::new(self.actor.workspace_id(), deal);
        let commissions = PostgresCommissionRepository::new(self.pool.clone());
        commissions.create(&before).await.unwrap();
        let book = &self.catalog.book;
        let after = before.confirmed(book.book_id, cents(100), NOW).unwrap();
        let entry = Entry::new(book, self.awaited(before.record().id)).unwrap();
        let batch = EntryBatch::new(&self.actor).create([entry.clone()]);
        commissions
            .save(&CommissionChange {
                before: &before,
                after: &after,
                batch: &batch,
                action: None,
                event: None,
            })
            .await
            .unwrap();
        (entry.id(), reopening)
    }

    fn reopening(&self) -> ReopenCommissionUseCase {
        ReopenCommissionUseCase::new(
            Arc::new(PostgresEntryRepository::new(self.pool.clone())),
            Arc::new(PostgresCommissionRepository::new(self.pool.clone())),
        )
    }

    async fn commission_status(&self, closing_id: Uuid) -> CommissionStatus {
        let commissions = PostgresCommissionRepository::new(self.pool.clone());
        let found = commissions.find_by_closing(self.actor.workspace_id(), closing_id);
        found.await.unwrap().unwrap().record().status
    }

    async fn until_blocked<T>(&self, waiting: &JoinHandle<T>) {
        let is_blocked = "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
            WHERE datname = current_database() AND wait_event_type = 'Lock')";
        for _ in 0..500 {
            let is_blocked: bool = sqlx::query_scalar(is_blocked)
                .fetch_one(&self.pool)
                .await
                .unwrap();
            if is_blocked {
                return;
            }
            assert!(
                !waiting.is_finished(),
                "it ended without waiting for a lock"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("it did not wait for a lock");
    }

    async fn blocked(
        &self,
        request: ConfirmStatementImportRequest,
    ) -> JoinHandle<ConfirmationAnswer> {
        let confirm = ConfirmStatementImportUseCase::new(desk(&self.pool));
        let actor = self.actor.clone();
        let waiting = tokio::spawn(async move { confirm.handle(&actor, request).await });
        self.until_blocked(&waiting).await;
        waiting
    }

    async fn store(&self, data: EntryData) -> Entry {
        let entry = Entry::new(&self.catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.actor).create([entry.clone()]);
        let entries = PostgresEntryRepository::new(self.pool.clone());
        entries.save(&batch).await.unwrap();
        entry
    }

    async fn counts(&self) -> (i64, i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM finance.entries WHERE deleted_at IS NULL), \
             (SELECT count(*) FROM finance.imported_lines), \
             (SELECT count(*) FROM finance.statement_imports), \
             (SELECT count(*) FROM kernel.outbox)",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn situations(preview: &StatementPreview) -> Vec<LineSituation> {
    preview.checked.iter().map(|line| line.situation).collect()
}

#[sqlx::test(migrations = false)]
async fn the_same_file_is_imported_once_and_a_removed_entry_can_come_back(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let preview = scene.upload(&ofx(3)).await;
    assert_eq!(scene.counts().await, (0, 0, 1, 0));
    let id = preview.statement.id;
    let confirmed = scene.confirm(id, 3).await.unwrap();
    assert_eq!(confirmed.entries, 3);
    assert_eq!(confirmed.newest_on, date!(2026 - 12 - 22));
    assert_eq!(scene.counts().await, (3, 3, 0, 4));
    assert_eq!(scene.confirm(id, 1).await.unwrap(), confirmed);
    assert_eq!(scene.counts().await, (3, 3, 0, 4));

    let again = scene.upload(&ofx(3)).await;
    assert_eq!(situations(&again), [LineSituation::AlreadyImported; 3]);

    sqlx::query("UPDATE finance.entries SET deleted_at = now() WHERE amount_cents = 200")
        .execute(&scene.pool)
        .await
        .unwrap();
    let (imported, new) = (LineSituation::AlreadyImported, LineSituation::New);
    let again = scene.upload(&ofx(3)).await;
    assert_eq!(situations(&again), [imported, new, imported]);
}

#[sqlx::test(migrations = false)]
async fn an_imported_entry_edited_later_is_still_already_imported(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(1)).await.statement.id;
    scene.confirm(id, 1).await.unwrap();
    sqlx::query("UPDATE finance.entries SET amount_cents = 999, entry_date = '2026-11-01'")
        .execute(&scene.pool)
        .await
        .unwrap();
    let again = scene.upload(&ofx(1)).await;
    assert_eq!(situations(&again), [LineSituation::AlreadyImported]);
}

#[sqlx::test(migrations = false)]
async fn a_line_is_offered_again_only_while_its_entry_waits(pool: PgPool) {
    use EntryStatus::{Cancelled, Pending, Settled};
    use LineSituation::{AlreadyImported, Similar};
    let commission = EntryOrigin::Commission(Uuid::now_v7());
    let scene = Scene::new(pool).await;
    for (bank_id, origin) in [
        ("C1", commission),
        ("M1", EntryOrigin::Manual),
        ("S1", EntryOrigin::Statement),
    ] {
        let typed = EntryData {
            date: date!(2026 - 12 - 20),
            origin,
            ..scene.awaited(Uuid::now_v7())
        };
        let entry_id = scene.store(typed).await.id();
        let id = scene.upload(&credit(bank_id)).await.statement.id;
        scene.settle(id, entry_id).await.unwrap();
        for (status, expected) in [
            (Pending, Similar),
            (Cancelled, AlreadyImported),
            (Pending, Similar),
            (Settled, AlreadyImported),
            (Cancelled, AlreadyImported),
        ] {
            scene.turn(entry_id, status).await;
            let line = scene.upload(&credit(bank_id)).await.checked[0];
            let similar = (expected == Similar).then_some(entry_id);
            assert_eq!(
                (line.situation, line.similar),
                (expected, similar),
                "{origin:?} {status:?}"
            );
        }
    }
    let (entries, lines, ..) = scene.counts().await;
    assert_eq!((entries, lines), (3, 3));
}

#[sqlx::test(migrations = false)]
async fn a_fee_of_a_rental_is_read_beyond_3_days(pool: PgPool) {
    let scene = Scene::new(pool).await;
    // The line is of 22/12/2026.
    for (day, expected) in [
        (date!(2026 - 12 - 11), LineSituation::New),
        (date!(2026 - 12 - 12), LineSituation::Similar),
    ] {
        let fee = EntryData {
            date: day,
            status: EntryStatus::Settled,
            origin: EntryOrigin::RentalFee(Uuid::now_v7()),
            ..scene.awaited(Uuid::now_v7())
        };
        scene.store(fee).await;
        assert_eq!(situations(&scene.upload(&credit("F1")).await), [expected]);
    }
}

#[sqlx::test(migrations = false)]
async fn a_line_finds_its_entry_wherever_its_date_went_but_not_changed(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(1)).await.statement.id;
    scene.confirm(id, 1).await.unwrap();
    let other = scene.other_account().await;
    let entry_id: Uuid = sqlx::query_scalar("SELECT id FROM finance.entries")
        .fetch_one(&scene.pool)
        .await
        .unwrap();
    for (amount, account_id, expected) in [
        (
            999,
            Some(scene.catalog.account),
            LineSituation::AlreadyImported,
        ),
        (100, Some(other), LineSituation::AlreadyImported),
        (100, None, LineSituation::Similar),
    ] {
        sqlx::query(
            "UPDATE finance.entries SET status = 'pending', entry_date = '2027-03-10', \
             amount_cents = $1, account_id = $2",
        )
        .bind(amount)
        .bind(account_id)
        .execute(&scene.pool)
        .await
        .unwrap();
        let again = scene.upload(&ofx(1)).await;
        assert_eq!(situations(&again), [expected], "{amount} {account_id:?}");
    }
    let id = scene.upload(&ofx(1)).await.statement.id;
    for _ in 0..2 {
        let confirmed = scene.settle(id, entry_id).await.unwrap();
        assert_eq!((confirmed.entries, confirmed.settled), (0, 1));
    }
    assert_eq!(
        scene.entry(entry_id).await.data().date,
        date!(2026 - 12 - 22)
    );
    let (entries, lines, ..) = scene.counts().await;
    assert_eq!((entries, lines), (1, 1));
}

fn credit(bank_id: &str) -> String {
    ofx(1).replace("-1.00", "1.00").replace("N1", bank_id)
}

#[sqlx::test(migrations = false)]
async fn a_line_settles_its_commission_and_once_undone_another_line_does(pool: PgPool) {
    use EntryStatus::{Cancelled, Pending, Settled};
    let scene = Scene::new(pool).await;
    let awaited = scene.awaited(Uuid::now_v7());
    let entry_id = scene.store(awaited.clone()).await.id();
    let expected = ConfirmedStatement {
        entries: 0,
        settled: 1,
        newest_on: date!(2026 - 12 - 22),
        other_amounts: vec![],
    };
    let undoings = [vec![Pending], vec![Cancelled, Pending], vec![]];
    for (round, undoing) in (0i64..).zip(undoings) {
        let text = credit(&format!("B{round}"));
        let id = scene.upload(&text).await.statement.id;
        for _ in 0..2 {
            assert_eq!(scene.settle(id, entry_id).await.unwrap(), expected);
        }
        let data = EntryData {
            date: expected.newest_on,
            status: Settled,
            account_id: Some(scene.catalog.account),
            ..awaited.clone()
        };
        assert!(*scene.entry(entry_id).await.data() == data);
        let (entries, lines, previews, _) = scene.counts().await;
        assert_eq!((entries, lines, previews), (1, 1, round));
        let again = scene.upload(&text).await;
        assert_eq!(situations(&again), [LineSituation::AlreadyImported]);
        for status in undoing {
            scene.turn(entry_id, status).await;
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_line_settles_an_entry_typed_before_and_once_undone_another_line_does(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let typed = EntryData {
        date: date!(2026 - 12 - 20),
        origin: EntryOrigin::Manual,
        account_id: None,
        ..scene.awaited(Uuid::now_v7())
    };
    let entry_id = scene.store(typed.clone()).await.id();
    for bank_id in ["B1", "B2"] {
        let id = scene.upload(&credit(bank_id)).await.statement.id;
        for _ in 0..2 {
            let confirmed = scene.settle(id, entry_id).await.unwrap();
            assert_eq!((confirmed.entries, confirmed.settled), (0, 1));
        }
        let data = EntryData {
            date: date!(2026 - 12 - 22),
            status: EntryStatus::Settled,
            account_id: Some(scene.catalog.account),
            ..typed.clone()
        };
        assert!(*scene.entry(entry_id).await.data() == data);
        let (entries, lines, ..) = scene.counts().await;
        assert_eq!((entries, lines), (1, 1));
        let again = scene.upload(&credit(bank_id)).await;
        assert_eq!(situations(&again), [LineSituation::AlreadyImported]);
        scene.turn(entry_id, EntryStatus::Pending).await;
    }
}

#[sqlx::test(migrations = false)]
async fn an_imported_entry_that_waits_again_is_settled_by_another_line(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(1)).await.statement.id;
    scene.confirm(id, 1).await.unwrap();
    let entry_id: Uuid =
        sqlx::query_scalar("UPDATE finance.entries SET status = 'pending' RETURNING id")
            .fetch_one(&scene.pool)
            .await
            .unwrap();
    let another = ofx(1).replace("N1", "N9");
    let id = scene.upload(&another).await.statement.id;
    for _ in 0..2 {
        let confirmed = scene.settle(id, entry_id).await.unwrap();
        assert_eq!((confirmed.entries, confirmed.settled), (0, 1));
    }
    let (entries, lines, ..) = scene.counts().await;
    assert_eq!((entries, lines), (1, 1));
    let again = scene.upload(&another).await;
    assert_eq!(situations(&again), [LineSituation::AlreadyImported]);
}

#[sqlx::test(migrations = false)]
async fn a_commission_of_another_workspace_or_book_is_never_settled(pool: PgPool) {
    let scene = Scene::new(pool.clone()).await;
    let other = Scene::new(pool.clone()).await;
    let theirs = other.store(other.awaited(Uuid::now_v7())).await.id();
    let another_book = Catalog::stored(&pool, scene.actor.workspace_id()).await;
    let data = EntryData {
        category_id: another_book.category(EntryGroup::Income),
        ..scene.awaited(Uuid::now_v7())
    };
    let entry = Entry::new(&another_book.book, data).unwrap();
    let of_another_book = entry.id();
    let batch = EntryBatch::new(&scene.actor).create([entry]);
    let entries = PostgresEntryRepository::new(pool.clone());
    entries.save(&batch).await.unwrap();
    // There is one to settle, so the line itself is in the right situation.
    let ours = scene.store(scene.awaited(Uuid::now_v7())).await.id();
    let id = scene.upload(&credit("B1")).await.statement.id;
    let before = scene.counts().await;
    let mut answers = Vec::new();
    for sent in [theirs, of_another_book, Uuid::now_v7()] {
        let Err(UseCaseError::Refused(message)) = scene.settle(id, sent).await else {
            panic!("settled what is not of this book");
        };
        answers.push(message);
    }
    answers.dedup();
    assert_eq!(answers.len(), 1);
    assert_eq!(scene.counts().await, before);
    let still_pending = "SELECT count(*) FROM finance.entries WHERE status = 'pending'";
    let still_pending: i64 = sqlx::query_scalar(still_pending)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(still_pending, 3);
    assert_eq!(scene.settle(id, ours).await.unwrap().settled, 1);
}

#[sqlx::test(migrations = false)]
async fn a_deal_reopened_after_the_line_settled_it_leaves_a_pending_matter(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (entry_id, reopening) = scene.closed_deal().await;
    let id = scene.upload(&credit("B1")).await.statement.id;
    scene.settle(id, entry_id).await.unwrap();
    let settled = scene.entry(entry_id).await;
    let closing_id = reopening.closing_id;
    scene.reopening().handle(reopening).await.unwrap();
    let status = scene.commission_status(closing_id).await;
    assert_eq!(status, CommissionStatus::Issue);
    assert!(scene.entry(entry_id).await == settled);
}

/// The amount that came, of 0,90.
fn lower(bank_id: &str) -> String {
    credit(bank_id).replace("1.00", "0.90")
}

#[sqlx::test(migrations = false)]
async fn a_commission_settled_with_another_amount_is_repeated_reopened_and_undone(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (entry_id, reopening) = scene.closed_deal().await;
    let before = scene.entry(entry_id).await;
    let id = scene.upload(&lower("B1")).await.statement.id;
    let expected = ConfirmedStatement {
        entries: 0,
        settled: 1,
        newest_on: date!(2026 - 12 - 22),
        other_amounts: vec![OtherAmount {
            entry_id,
            description: before.data().description.clone(),
            expected: 100,
            amount: 90,
        }],
    };
    for _ in 0..2 {
        assert_eq!(scene.settle_other(id, entry_id).await.unwrap(), expected);
    }
    let settled = scene.entry(entry_id).await;
    assert_eq!(settled.version(), before.version() + 1);
    let data = EntryData {
        date: expected.newest_on,
        amount: cents(90),
        status: EntryStatus::Settled,
        account_id: Some(scene.catalog.account),
        ..before.data().clone()
    };
    assert!(*settled.data() == data);
    let again = scene.upload(&lower("B1")).await;
    assert_eq!(situations(&again), [LineSituation::AlreadyImported]);

    let closing_id = reopening.closing_id;
    scene.reopening().handle(reopening).await.unwrap();
    let status = scene.commission_status(closing_id).await;
    assert_eq!(status, CommissionStatus::Issue);
    assert!(scene.entry(entry_id).await == settled);

    scene.turn(entry_id, EntryStatus::Pending).await;
    let undone = scene.entry(entry_id).await;
    assert_eq!(
        undone.data().amount,
        cents(90),
        "the amount came back alone"
    );
    let again = scene.upload(&lower("B1")).await;
    assert_eq!(situations(&again), [LineSituation::Similar]);
}

/// The line enters as a new income, and answers its entry.
async fn import_as_new(scene: &Scene, situation: LineSituation) -> Uuid {
    let id = scene.upload(&lower("B1")).await.statement.id;
    let mut request = scene.confirmation(id, 1);
    request.lines[0].situation = situation;
    request.lines[0].category_id = Some(scene.catalog.category(EntryGroup::Income));
    let import = ConfirmStatementImportUseCase::new(desk(&scene.pool));
    import.handle(&scene.actor, request).await.unwrap();
    let newest = "SELECT entry_id FROM finance.imported_lines ORDER BY entry_id DESC LIMIT 1";
    sqlx::query_scalar(newest)
        .fetch_one(&scene.pool)
        .await
        .unwrap()
}

/// Imported as a new income by mistake, and sent back to Aguardando, before the person chose the installment.
#[sqlx::test(migrations = false)]
async fn a_line_that_settled_an_older_installment_is_not_offered_to_a_newer_entry(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let installment = scene.store(scene.awaited(Uuid::now_v7())).await.id();
    let mistake = import_as_new(&scene, LineSituation::New).await;
    assert!(installment < mistake);
    scene.turn(mistake, EntryStatus::Pending).await;

    let id = scene.upload(&lower("B1")).await.statement.id;
    let mut request = scene.settling_other(id, installment);
    request.lines[0].situation = LineSituation::Similar;
    let import = ConfirmStatementImportUseCase::new(desk(&scene.pool));
    import.handle(&scene.actor, request).await.unwrap();

    let again = scene.upload(&lower("B1")).await;
    assert_eq!(situations(&again), [LineSituation::AlreadyImported]);
    let refused = scene.settle(again.statement.id, mistake).await;
    assert!(refused.is_err());
    let status = |entry: Entry| entry.data().status;
    assert_eq!(
        [
            status(scene.entry(installment).await),
            status(scene.entry(mistake).await)
        ],
        [EntryStatus::Settled, EntryStatus::Pending]
    );
}

#[sqlx::test(migrations = false)]
async fn a_cancelled_entry_of_the_line_does_not_hide_the_one_that_waits(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let older = import_as_new(&scene, LineSituation::New).await;
    scene.turn(older, EntryStatus::Pending).await;
    let newer = import_as_new(&scene, LineSituation::Similar).await;
    assert!(older < newer);
    for (cancelled, waiting) in [(older, newer), (newer, older)] {
        scene.turn(cancelled, EntryStatus::Cancelled).await;
        scene.turn(waiting, EntryStatus::Pending).await;
        let again = scene.upload(&lower("B1")).await;
        assert_eq!(situations(&again), [LineSituation::Similar]);
        let settled = scene.settle(again.statement.id, waiting).await.unwrap();
        assert_eq!(settled.settled, 1);
        let again = scene.upload(&lower("B1")).await;
        assert_eq!(situations(&again), [LineSituation::AlreadyImported]);
    }
}

#[sqlx::test(migrations = false)]
async fn another_amount_never_reaches_what_is_not_awaited_in_this_account(pool: PgPool) {
    let scene = Scene::new(pool.clone()).await;
    let other = Scene::new(pool.clone()).await;
    let theirs = other.store(other.awaited(Uuid::now_v7())).await.id();
    let another_book = Catalog::stored(&pool, scene.actor.workspace_id()).await;
    let data = EntryData {
        category_id: another_book.category(EntryGroup::Income),
        ..scene.awaited(Uuid::now_v7())
    };
    let entry = Entry::new(&another_book.book, data).unwrap();
    let of_another_book = entry.id();
    let batch = EntryBatch::new(&scene.actor).create([entry]);
    let entries = PostgresEntryRepository::new(pool.clone());
    entries.save(&batch).await.unwrap();
    let other_account = scene.other_account().await;
    let of_another_account = scene.store(scene.awaited(Uuid::now_v7())).await.id();
    sqlx::query("UPDATE finance.entries SET account_id = $2 WHERE id = $1")
        .bind(of_another_account)
        .bind(other_account)
        .execute(&pool)
        .await
        .unwrap();
    let id = scene.upload(&lower("B1")).await.statement.id;
    let before = scene.counts().await;
    for sent in [theirs, of_another_book, of_another_account, Uuid::now_v7()] {
        let refused = scene.settle_other(id, sent).await;
        assert!(matches!(refused, Err(UseCaseError::CommissionChanged)));
    }
    assert_eq!(scene.counts().await, before);
}

/// It is in no history of the statement: only its version, read again under the lock, stops the import.
#[sqlx::test(migrations = false)]
async fn an_installment_changed_while_the_import_waits_keeps_what_was_typed(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let entry_id = scene.store(scene.awaited(Uuid::now_v7())).await.id();
    let id = scene.upload(&lower("B1")).await.statement.id;
    let before = scene.entry(entry_id).await;
    let data = EntryData {
        amount: cents(80),
        ..before.data().clone()
    };
    let after = before.changed(&scene.catalog.book, before.version(), data);
    let batch = EntryBatch::new(&scene.actor).update(before, after.unwrap());
    let mut typing = scene.pool.begin().await.unwrap();
    write_entries(&mut typing, &batch).await.unwrap();
    let waiting = scene.blocked(scene.settling_other(id, entry_id)).await;
    typing.commit().await.unwrap();
    let refused = waiting.await.unwrap();
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    let kept = scene.entry(entry_id).await;
    assert_eq!(kept.data().amount, cents(80));
    assert_eq!(kept.data().status, EntryStatus::Pending);
    let (entries, lines, previews, _) = scene.counts().await;
    assert_eq!((entries, lines, previews), (1, 0, 1));
}

#[sqlx::test(migrations = false)]
async fn a_deal_reopened_while_the_import_waits_stops_it(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (entry_id, _) = scene.closed_deal().await;
    let id = scene.upload(&credit("B1")).await.statement.id;
    let before = scene.entry(entry_id).await;
    let data = EntryData {
        status: EntryStatus::Cancelled,
        ..before.data().clone()
    };
    let after = before.changed(&scene.catalog.book, before.version(), data);
    let batch = EntryBatch::from_event(scene.actor.workspace_id()).update(before, after.unwrap());
    let mut reopening = scene.pool.begin().await.unwrap();
    write_entries(&mut reopening, &batch).await.unwrap();
    let waiting = scene.blocked(scene.settling(id, entry_id)).await;
    reopening.commit().await.unwrap();
    let refused = waiting.await.unwrap();
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    let status = scene.entry(entry_id).await.data().status;
    assert_eq!(status, EntryStatus::Cancelled);
    let (entries, lines, previews, _) = scene.counts().await;
    assert_eq!((entries, lines, previews), (1, 0, 1));
}

/// The event finds the installment settled meanwhile: it fails whole, and is delivered again.
#[sqlx::test(migrations = false)]
async fn a_reopening_that_waits_for_the_import_never_cancels_what_it_settled(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (entry_id, reopening) = scene.closed_deal().await;
    let before = scene.entry(entry_id).await;
    let data = EntryData {
        status: EntryStatus::Settled,
        account_id: Some(scene.catalog.account),
        ..before.data().clone()
    };
    let after = before.changed(&scene.catalog.book, before.version(), data);
    let batch = EntryBatch::new(&scene.actor).update(before, after.unwrap());
    let mut importing = scene.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.books WHERE id = $1 FOR NO KEY UPDATE")
        .bind(scene.catalog.book.book_id)
        .execute(&mut *importing)
        .await
        .unwrap();
    let use_case = scene.reopening();
    let waiting = tokio::spawn(async move { use_case.handle(reopening).await });
    scene.until_blocked(&waiting).await;
    write_entries(&mut importing, &batch).await.unwrap();
    importing.commit().await.unwrap();
    assert!(matches!(
        waiting.await.unwrap(),
        Err(UseCaseError::Conflict(_))
    ));
    let closing_id = reopening.closing_id;
    let status = scene.commission_status(closing_id).await;
    assert_eq!(status, CommissionStatus::Confirmed);
    scene.reopening().handle(reopening).await.unwrap();
    let status = scene.commission_status(closing_id).await;
    assert_eq!(status, CommissionStatus::Issue);
    let status = scene.entry(entry_id).await.data().status;
    assert_eq!(status, EntryStatus::Settled);
}

#[sqlx::test(migrations = false)]
async fn an_account_removed_after_the_preview_takes_no_line(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(1)).await.statement.id;
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(scene.catalog.account)
        .execute(&scene.pool)
        .await
        .unwrap();
    let error = scene.confirm(id, 1).await.unwrap_err();
    assert_eq!(error.status().as_u16(), 422);
    assert_eq!(error.body().error.field.as_deref(), Some("account"));
    assert_eq!(scene.counts().await, (0, 0, 1, 0));
}

#[sqlx::test(migrations = false)]
async fn two_confirmations_at_once_create_the_entries_once(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(20)).await.statement.id;
    let (first, second, third) = tokio::join!(
        scene.confirm(id, 20),
        scene.confirm(id, 20),
        scene.confirm(id, 20)
    );
    for answer in [first, second, third] {
        assert_eq!(answer.unwrap().entries, 20);
    }
    assert_eq!(scene.confirm(id, 20).await.unwrap().entries, 20);
    assert_eq!(scene.counts().await, (20, 20, 0, 21));
}

#[sqlx::test(migrations = false)]
async fn a_confirmation_overtaken_by_its_repetition_gives_the_same_answer(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(1)).await.statement.id;
    let created = EntryData {
        origin: EntryOrigin::Statement,
        ..scene.catalog.entry(EntryGroup::Expense)
    };
    let entry = scene.store(created).await;
    let mut overtaking = scene.pool.begin().await.unwrap();
    sqlx::raw_sql("LOCK TABLE finance.statement_imports IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *overtaking)
        .await
        .unwrap();
    let waiting = scene.blocked(scene.confirmation(id, 1)).await;
    let action = Action::new(&scene.actor, "statement_import.confirm", id);
    let claimed = claim_action(&mut overtaking, &action, &[entry.id()]).await;
    assert_eq!(claimed.unwrap(), None);
    sqlx::query("DELETE FROM finance.statement_imports")
        .execute(&mut *overtaking)
        .await
        .unwrap();
    overtaking.commit().await.unwrap();
    let answer = waiting.await.unwrap().unwrap().data;
    assert_eq!(answer.entries, 1);
    assert_eq!(answer.newest_on, entry.data().date);
    assert_eq!(scene.counts().await, (1, 0, 0, 1));
}

#[sqlx::test(migrations = false)]
async fn two_previews_of_one_file_confirmed_at_once_enter_once(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let first = scene.upload(&ofx(20)).await.statement.id;
    let second = scene.upload(&ofx(20)).await.statement.id;
    let answers = tokio::join!(scene.confirm(first, 20), scene.confirm(second, 20));
    let answers = [answers.0, answers.1];
    assert_eq!(answers.iter().filter(|answer| answer.is_ok()).count(), 1);
    let refused = answers.into_iter().find_map(Result::err).unwrap();
    assert_eq!(refused.status().as_u16(), 409);
    assert_eq!(scene.counts().await, (20, 20, 1, 21));
}

async fn saved_while_the_confirmation_waits(scene: &Scene, line: &str, data: EntryData) {
    let id = scene.upload(line).await.statement.id;
    let category_id = data.category_id;
    let request = || {
        let mut request = scene.confirmation(id, 1);
        request.lines[0].category_id = Some(category_id);
        request
    };
    let batch =
        EntryBatch::new(&scene.actor).create([Entry::new(&scene.catalog.book, data).unwrap()]);
    let mut saving = scene.pool.begin().await.unwrap();
    write_entries(&mut saving, &batch).await.unwrap();
    let waiting = scene.blocked(request()).await;
    saving.commit().await.unwrap();
    let refused = waiting.await.unwrap();
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert_eq!(scene.counts().await, (1, 0, 1, 1));
    let retry = ConfirmStatementImportUseCase::new(desk(&scene.pool));
    let changed = retry.handle(&scene.actor, request()).await;
    assert!(matches!(changed, Err(UseCaseError::Refused(_))));
}

#[sqlx::test(migrations = false)]
async fn an_entry_typed_while_the_confirmation_waits_stops_it(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let data = EntryData {
        date: date!(2026 - 12 - 21),
        amount: cents(100),
        account_id: Some(scene.catalog.account),
        ..scene.catalog.entry(EntryGroup::Expense)
    };
    saved_while_the_confirmation_waits(&scene, &ofx(1), data).await;
}

/// It has no account, so only the book makes the import wait.
#[sqlx::test(migrations = false)]
async fn a_commission_confirmed_while_the_import_is_confirmed_stops_it(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let data = EntryData {
        date: date!(2026 - 11 - 10),
        amount: cents(100),
        account_id: None,
        status: EntryStatus::Pending,
        origin: EntryOrigin::Commission(Uuid::now_v7()),
        ..scene.catalog.entry(EntryGroup::Income)
    };
    saved_while_the_confirmation_waits(&scene, &ofx(1).replace("-1.00", "1.00"), data).await;
}

#[sqlx::test(migrations = false)]
async fn a_failure_in_the_middle_saves_nothing_and_keeps_the_preview(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(3)).await.statement.id;
    sqlx::raw_sql(
        "ALTER TABLE finance.imported_lines ADD CONSTRAINT broken CHECK (signed_cents <> -300)",
    )
    .execute(&scene.pool)
    .await
    .unwrap();
    assert!(scene.confirm(id, 3).await.is_err());
    assert_eq!(scene.counts().await, (0, 0, 1, 0));
    sqlx::raw_sql("ALTER TABLE finance.imported_lines DROP CONSTRAINT broken")
        .execute(&scene.pool)
        .await
        .unwrap();
    assert_eq!(scene.confirm(id, 3).await.unwrap().entries, 3);
}

#[sqlx::test(migrations = false)]
async fn a_removed_account_takes_no_entry(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let statement = scene.upload(&ofx(1)).await.statement;
    let history = scene.repository.history(&statement).await.unwrap();
    let data = EntryData {
        account_id: Some(scene.catalog.account),
        ..scene.catalog.entry(EntryGroup::Expense)
    };
    let entry = Entry::new(&scene.catalog.book, data).unwrap();
    sqlx::query("UPDATE finance.accounts SET deleted_at = now()")
        .execute(&scene.pool)
        .await
        .unwrap();
    let actor = &scene.actor;
    let refused = scene
        .repository
        .confirm(&StatementConfirmation {
            statement: &statement,
            known_history: &history,
            batch: &EntryBatch::new(actor).create([entry]),
            imported: &[],
            action: &crate::application::action::Action::new(actor, "test", statement.id),
            event: &crate::application::audit::created(
                actor,
                crate::application::audit::FinanceEntity::StatementImport,
                statement.id,
                vec![],
            )
            .unwrap(),
            now: NOW,
        })
        .await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert_eq!(scene.counts().await, (0, 0, 1, 0));
}

#[sqlx::test(migrations = false)]
async fn nothing_crosses_workspaces_books_accounts_or_people(pool: PgPool) {
    let scene = Scene::new(pool.clone()).await;
    let statement = scene.upload(&ofx(2)).await.statement;
    let (workspace_id, book_id) = (statement.workspace_id, statement.book_id);
    let (user_id, id, other) = (statement.user_id, statement.id, Uuid::now_v7());
    let find = async |workspace_id, book_id, user_id| {
        let found = scene
            .repository
            .find(workspace_id, book_id, user_id, id, NOW)
            .await;
        found.unwrap().is_some()
    };
    assert!(find(workspace_id, book_id, user_id).await);
    assert!(!find(other, book_id, user_id).await);
    assert!(!find(workspace_id, other, user_id).await);
    assert!(!find(workspace_id, book_id, other).await);
    scene.confirm(id, 2).await.unwrap();

    let stranger = Scene {
        repository: PostgresStatementImportRepository::new(pool.clone()),
        actor: owner(Uuid::now_v7()),
        catalog: Catalog::new(),
        pool: pool.clone(),
    };
    let catalog = Catalog::stored(&pool, stranger.actor.workspace_id()).await;
    let stranger = Scene {
        catalog,
        ..stranger
    };
    let preview = stranger.upload(&ofx(2)).await;
    assert_eq!(situations(&preview), [LineSituation::New; 2]);
    let refused = stranger.confirm(id, 2).await;
    assert!(matches!(refused, Err(UseCaseError::NotFound(_))));

    for stolen in [
        StatementImport {
            workspace_id: stranger.actor.workspace_id(),
            ..statement.clone()
        },
        StatementImport {
            book_id: stranger.catalog.book.book_id,
            ..statement.clone()
        },
    ] {
        let history = scene.repository.history(&stolen).await.unwrap();
        assert!(history.imported.is_empty() && history.entries.is_empty());
        assert!(scene.repository.create(&stolen, NOW).await.is_err());
    }
    let elsewhere = StatementImport {
        account_id: Uuid::now_v7(),
        ..statement
    };
    let history = scene.repository.history(&elsewhere).await.unwrap();
    assert!(history.imported.is_empty() && history.entries.is_empty());
}

#[sqlx::test(migrations = false)]
async fn what_looks_the_same_is_of_this_account_or_of_none_and_is_active(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let other_account = scene.other_account().await;
    let base = EntryData {
        date: date!(2026 - 12 - 22),
        amount: cents(100),
        status: EntryStatus::Pending,
        ..scene.catalog.entry(EntryGroup::Expense)
    };
    let stored = [
        (EntryStatus::Pending, None, date!(2026 - 12 - 22)),
        (
            EntryStatus::Settled,
            Some(scene.catalog.account),
            date!(2026 - 12 - 19),
        ),
        (
            EntryStatus::Settled,
            Some(scene.catalog.account),
            date!(2026 - 12 - 18),
        ),
        (EntryStatus::Cancelled, None, date!(2026 - 12 - 22)),
    ];
    let mut ids = Vec::new();
    for (status, account_id, date) in stored {
        let data = EntryData {
            status,
            account_id,
            date,
            ..base.clone()
        };
        ids.push(scene.store(data).await.id());
    }
    sqlx::query(
        "INSERT INTO finance.entries (id, workspace_id, book_id, entry_date, description, \
         category_id, entry_group, payment_method, account_id, amount_cents, status, frequency, \
         origin, version) SELECT gen_random_uuid(), workspace_id, book_id, entry_date, \
         description, category_id, entry_group, payment_method, $2, amount_cents, 'settled', \
         frequency, origin, 1 FROM finance.entries WHERE id = $1",
    )
    .bind(ids[0])
    .bind(other_account)
    .execute(&scene.pool)
    .await
    .unwrap();
    let statement = scene.upload(&ofx(1)).await.statement;
    let history = scene.repository.history(&statement).await.unwrap();
    let found: Vec<Uuid> = history.entries.iter().map(Entry::id).collect();
    assert_eq!(found, ids[..2]);
}

#[sqlx::test(migrations = false)]
async fn only_an_awaited_commission_is_read_up_to_60_days_apart(pool: PgPool) {
    use EntryStatus::{Pending, Settled};
    let scene = Scene::new(pool).await;
    let commission = EntryOrigin::Commission(Uuid::now_v7());
    let (this, other) = (scene.catalog.account, scene.other_account().await);
    let (first, last) = (date!(2026 - 10 - 23), date!(2027 - 02 - 20));
    let mut ids = Vec::new();
    for (date, account_id, status, origin) in [
        (first, None, Pending, commission),
        (last, Some(this), Pending, commission),
        (first.previous_day().unwrap(), None, Pending, commission),
        (last.next_day().unwrap(), None, Pending, commission),
        (first, None, Pending, commission),
        (first, None, Settled, commission),
        (first, None, Pending, EntryOrigin::Manual),
    ] {
        let data = EntryData {
            date,
            account_id,
            status,
            origin,
            amount: cents(100),
            ..scene.catalog.entry(EntryGroup::Income)
        };
        ids.push(scene.store(data).await.id());
    }
    sqlx::query("UPDATE finance.entries SET account_id = $1 WHERE id = $2")
        .bind(other)
        .bind(ids[4])
        .execute(&scene.pool)
        .await
        .unwrap();
    let received = ofx(1).replace("-1.00", "1.00");
    let preview = scene.upload(&received).await;
    let history = scene.repository.history(&preview.statement).await.unwrap();
    let found: Vec<Uuid> = history.entries.iter().map(Entry::id).collect();
    assert_eq!(found, ids[..2]);
    assert_eq!(situations(&preview), [LineSituation::Similar]);
    assert_eq!(preview.checked[0].similar, Some(ids[0]));
}

#[sqlx::test(migrations = false)]
async fn payments_are_read_up_to_10_days_apart_and_purchases_on_a_card_never(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (charge, loan) = (
        EntryOrigin::Charge(Uuid::now_v7()),
        EntryOrigin::Loan(Uuid::now_v7()),
    );
    let (first, last) = (date!(2026 - 12 - 12), date!(2027 - 01 - 01));
    let mut ids = Vec::new();
    for (date, origin) in [
        (first, charge),
        (last, loan),
        (first.previous_day().unwrap(), charge),
        (last.next_day().unwrap(), loan),
        (first, EntryOrigin::Manual),
    ] {
        let data = EntryData {
            date,
            origin,
            amount: cents(100),
            status: EntryStatus::Settled,
            ..scene.catalog.entry(EntryGroup::Expense)
        };
        ids.push(scene.store(data).await.id());
    }
    for origin in [EntryOrigin::Manual, charge] {
        let data = EntryData {
            date: date!(2026 - 12 - 22),
            origin,
            amount: cents(100),
            status: EntryStatus::Pending,
            ..scene.catalog.card_entry()
        };
        scene.store(data).await;
    }
    let preview = scene.upload(&ofx(1)).await;
    let history = scene.repository.history(&preview.statement).await.unwrap();
    let found: Vec<Uuid> = history.entries.iter().map(Entry::id).collect();
    assert_eq!(found, ids[..2]);
    assert_eq!(situations(&preview), [LineSituation::Similar]);
}

impl Scene {
    async fn paid_invoice(&self, account_id: Uuid, paid_on: Date, amounts: &[i64]) -> Uuid {
        let card = &self.catalog.book.cards[0];
        let id = insert_invoice_payment(&self.pool, card, account_id, paid_on).await;
        for amount in amounts {
            let data = EntryData {
                date: date!(2026 - 11 - 20),
                amount: cents(*amount),
                status: EntryStatus::Settled,
                invoice_payment_id: Some(id),
                ..self.catalog.card_entry()
            };
            self.store(data).await;
        }
        id
    }
}

#[sqlx::test(migrations = false)]
async fn an_invoice_is_read_by_its_total_its_account_and_the_day_it_was_paid(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (this, other) = (scene.catalog.account, scene.other_account().await);
    let (first, last) = (date!(2026 - 12 - 19), date!(2026 - 12 - 25));
    let whole = scene.paid_invoice(this, first, &[60, 40]).await;
    let single = scene.paid_invoice(this, last, &[100]).await;
    let before = first.previous_day().unwrap();
    scene.paid_invoice(this, before, &[100]).await;
    let after = last.next_day().unwrap();
    scene.paid_invoice(this, after, &[100]).await;
    scene.paid_invoice(this, first, &[60, 41]).await;
    scene.paid_invoice(other, first, &[100]).await;
    let undone = scene.paid_invoice(this, first, &[100]).await;
    sqlx::query("UPDATE finance.invoice_payments SET deleted_at = now() WHERE id = $1")
        .bind(undone)
        .execute(&scene.pool)
        .await
        .unwrap();

    let preview = scene.upload(&ofx(1)).await;
    assert_eq!(situations(&preview), [LineSituation::Similar]);
    let statement = preview.statement;
    let read = async |statement: &StatementImport| -> Vec<(Uuid, i64)> {
        let history = scene.repository.history(statement).await.unwrap();
        let invoices = history.invoices.iter();
        invoices
            .map(|invoice| (invoice.payment_id, invoice.total))
            .collect()
    };
    assert_eq!(read(&statement).await, [(whole, 100), (single, 100)]);
    for elsewhere in [
        StatementImport {
            workspace_id: Uuid::now_v7(),
            ..statement.clone()
        },
        StatementImport {
            book_id: Uuid::now_v7(),
            ..statement.clone()
        },
    ] {
        assert!(read(&elsewhere).await.is_empty());
    }
}

#[sqlx::test(migrations = false)]
async fn an_invoice_paid_after_the_preview_stops_the_import(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(1)).await.statement.id;
    let account = scene.catalog.account;
    scene
        .paid_invoice(account, date!(2026 - 12 - 22), &[100])
        .await;
    let refused = scene.confirm(id, 1).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    let still_there = scene.upload(&ofx(1)).await;
    assert_eq!(situations(&still_there), [LineSituation::Similar]);
}

#[sqlx::test(migrations = false)]
async fn an_invoice_undone_after_the_preview_stops_the_import(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (account, day) = (scene.catalog.account, date!(2026 - 12 - 22));
    let paid = scene.paid_invoice(account, day, &[100]).await;
    let preview = scene.upload(&ofx(1)).await;
    assert_eq!(preview.checked[0].similar, Some(paid));

    let invoices = PostgresInvoiceRepository::new(scene.pool.clone());
    let card = &scene.catalog.book.cards[0];
    let payment = invoices.payment(card, paid).await.unwrap().unwrap();
    invoices.undo(&scene.actor, card, &payment).await.unwrap();

    let id = preview.statement.id;
    let mut ticked = scene.confirmation(id, 1);
    ticked.lines[0].situation = LineSituation::Similar;
    let refused = ConfirmStatementImportUseCase::new(desk(&scene.pool))
        .handle(&scene.actor, ticked)
        .await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    assert_eq!(scene.confirm(id, 1).await.unwrap().entries, 1);
}

#[sqlx::test(migrations = false)]
async fn a_movement_between_accounts_looks_the_same_in_the_statement_of_each_one(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (this, other) = (scene.catalog.account, scene.other_account().await);
    let moved = async |sender: Uuid, receiver: Uuid, date: Date| -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.account_moves (id, workspace_id, book_id, from_account_id, \
             to_account_id, moved_on, amount_cents) VALUES ($1, $2, $3, $4, $5, $6, 100)",
        )
        .bind(id)
        .bind(scene.actor.workspace_id())
        .bind(scene.catalog.book.book_id)
        .bind(sender)
        .bind(receiver)
        .bind(date)
        .execute(&scene.pool)
        .await
        .unwrap();
        id
    };
    let sent = moved(this, other, date!(2026 - 12 - 21)).await;
    let received = moved(other, this, date!(2026 - 12 - 23)).await;
    moved(this, other, date!(2026 - 12 - 18)).await;
    let preview = scene.upload(&ofx(1)).await;
    assert_eq!(situations(&preview), [LineSituation::Similar]);
    assert_eq!(preview.checked[0].similar, Some(sent));
    let found: Vec<_> = preview
        .moves
        .iter()
        .map(|moved| (moved.id, moved.other_account.as_str(), moved.cents))
        .collect();
    assert_eq!(
        found,
        [(sent, "Outra conta", -100), (received, "Outra conta", 100)]
    );
    let came_in = scene.upload(&ofx(1).replace("-1.00", "1.00")).await;
    assert_eq!(came_in.checked[0].similar, Some(received));

    sqlx::query("UPDATE finance.account_moves SET deleted_at = now()")
        .execute(&scene.pool)
        .await
        .unwrap();
    let again = scene.upload(&ofx(1)).await;
    assert_eq!(situations(&again), [LineSituation::New]);
}

#[sqlx::test(migrations = false)]
async fn a_commission_confirmed_after_the_preview_stops_the_import(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(1).replace("-1.00", "1.00")).await;
    let id = id.statement.id;
    let data = EntryData {
        date: date!(2026 - 11 - 10),
        amount: cents(100),
        status: EntryStatus::Pending,
        origin: EntryOrigin::Commission(Uuid::now_v7()),
        ..scene.catalog.entry(EntryGroup::Income)
    };
    scene.store(data).await;
    let mut request = scene.confirmation(id, 1);
    request.lines[0].category_id = Some(scene.catalog.category(EntryGroup::Income));
    let confirm = ConfirmStatementImportUseCase::new(desk(&scene.pool));
    let refused = confirm.handle(&scene.actor, request).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    assert_eq!(scene.counts().await, (1, 0, 1, 1));
}

#[sqlx::test(migrations = false)]
async fn previews_expire_have_a_limit_and_only_they_are_deleted(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(2)).await.statement.id;
    scene.confirm(id, 2).await.unwrap();
    let before = scene.counts().await;
    for _ in 1..OPEN_PREVIEWS_MAX {
        scene.upload(&ofx(1)).await;
    }
    let (workspace_id, user_id) = (scene.actor.workspace_id(), scene.actor.user_id());
    let full = async |user_id, now| {
        let until = scene.repository.full_until(workspace_id, user_id, now);
        until.await.unwrap()
    };
    assert_eq!(full(user_id, NOW).await, None);
    scene.upload(&ofx(1)).await;
    let expiry = NOW + Duration::hours(24);
    assert_eq!(full(user_id, NOW).await, Some(expiry));
    assert_eq!(full(user_id, expiry).await, None);
    assert_eq!(full(Uuid::now_v7(), NOW).await, None);

    let almost = expiry - Duration::SECOND;
    scene.repository.clean_up(almost).await.unwrap();
    assert_eq!(scene.counts().await.2, i64::from(OPEN_PREVIEWS_MAX));
    scene.repository.clean_up(expiry).await.unwrap();
    assert_eq!(scene.counts().await, before);
}

#[sqlx::test(migrations = false)]
async fn two_uploads_at_the_same_time_share_the_last_place(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let statement = scene.upload(&ofx(1)).await.statement;
    for _ in 2..OPEN_PREVIEWS_MAX {
        scene.upload(&ofx(1)).await;
    }
    let another = || StatementImport {
        id: Uuid::now_v7(),
        ..statement.clone()
    };
    let (first, second) = (another(), another());
    let (first, second) = tokio::join!(
        scene.repository.create(&first, NOW),
        scene.repository.create(&second, NOW),
    );
    assert_ne!(first.is_ok(), second.is_ok());
    let refused = first.and(second);
    let Err(UseCaseError::DailyLimitReached { retry_after }) = refused else {
        panic!("no limit");
    };
    assert_eq!(retry_after, Duration::hours(24));
    assert_eq!(scene.counts().await.2, i64::from(OPEN_PREVIEWS_MAX));
}

#[sqlx::test(migrations = false)]
async fn the_largest_file_is_imported_whole(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let preview = scene.upload(&ofx(5_000)).await;
    assert_eq!(preview.checked.len(), 5_000);
    let confirmed = scene.confirm(preview.statement.id, 5_000).await.unwrap();
    assert_eq!(confirmed.entries, 5_000);
    assert_eq!(scene.counts().await, (5_000, 5_000, 0, 5_001));
}
