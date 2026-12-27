use std::time::Instant;

use shared_kernel::PageRequest;

use super::*;
use crate::application::repositories::traits::ConfirmedImportRepository;
use crate::application::usecases::statement_import::undo::{
    UndoStatementImportRequest, UndoStatementImportUseCase,
};
use crate::enterprise::entities::{
    AmountColumns, ConfirmedImport, CsvColumns, ImportedEntry, UndoObstacle,
};
use crate::infra::database::PostgresConfirmedImportRepository;
use crate::test_support::insert_transfer;

impl Scene {
    fn undoing(&self) -> UndoStatementImportUseCase {
        let imports = PostgresConfirmedImportRepository::new(self.pool.clone());
        UndoStatementImportUseCase::new(desk(&self.pool), Arc::new(imports))
    }

    fn undo_request(&self, id: Uuid) -> UndoStatementImportRequest {
        UndoStatementImportRequest {
            book_id: self.catalog.book.book_id,
            id,
        }
    }

    async fn undo(&self, id: Uuid) -> Result<ConfirmedImport, UseCaseError> {
        self.undoing()
            .handle(&self.actor, self.undo_request(id))
            .await
            .map(|response| response.data)
    }

    async fn group(&self, id: Uuid) -> (ConfirmedImport, Vec<ImportedEntry>) {
        let (workspace_id, book_id) = (self.actor.workspace_id(), self.catalog.book.book_id);
        PostgresConfirmedImportRepository::new(self.pool.clone())
            .find(workspace_id, book_id, id)
            .await
            .unwrap()
            .unwrap()
    }

    async fn upload_csv(&self) -> StatementPreview {
        let request = RegisterStatementImportRequest {
            book_id: self.catalog.book.book_id,
            account_id: self.catalog.account,
            columns: Some(CsvColumns {
                has_header: true,
                date: 0,
                description: 1,
                amount: AmountColumns::Signed(2),
            }),
            bytes: "Data;Descrição;Valor\n22/12/2026;Compra inventada;-1,00\n\
                22/12/2026;Outra compra;-2,00\n"
                .into(),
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

    async fn statuses(&self) -> String {
        sqlx::query_scalar(
            "SELECT string_agg(status || ' ' || total, ', ' ORDER BY status) \
             FROM (SELECT status, count(*) AS total FROM finance.entries GROUP BY status) AS found",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn what_an_import_created_is_cancelled_and_the_same_file_enters_again(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(3)).await.statement.id;
    scene.confirm(id, 3).await.unwrap();
    let (import, entries) = scene.group(id).await;
    assert_eq!((import.created, import.settled), (3, 0));
    assert_eq!(import.undone_at, None);
    assert!(entries.iter().all(|one| one.obstacle().is_none()));

    let undone = scene.undo(id).await.unwrap();
    assert!(undone.undone_at.is_some());
    assert_eq!(scene.statuses().await, "cancelled 3");
    // Four of the import and four of the undoing.
    assert_eq!(scene.counts().await, (3, 0, 0, 8));
    assert_eq!(scene.undo(id).await.unwrap(), undone);
    assert_eq!(scene.counts().await, (3, 0, 0, 8));

    let again = scene.upload(&ofx(3)).await;
    assert_eq!(situations(&again), [LineSituation::New; 3]);
    let second = again.statement.id;
    scene.confirm(second, 3).await.unwrap();
    assert_eq!(scene.statuses().await, "cancelled 3, settled 3");

    let page = PageRequest::new(None, Some(1)).unwrap();
    let (listed, total) = PostgresConfirmedImportRepository::new(scene.pool.clone())
        .list(scene.actor.workspace_id(), scene.catalog.book.book_id, page)
        .await
        .unwrap();
    assert_eq!(total, 2);
    let ids: Vec<Uuid> = listed.iter().map(|import| import.id).collect();
    assert_eq!(ids, [second]);
}

#[sqlx::test(migrations = false)]
async fn what_an_import_only_settled_waits_again_exactly_as_it_was(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (entry_id, reopening) = scene.closed_deal().await;
    let before = scene.entry(entry_id).await;
    let id = scene.upload(&lower("B1")).await.statement.id;
    scene.settle_other(id, entry_id).await.unwrap();
    let settled = scene.entry(entry_id).await;
    assert_eq!(settled.data().amount, cents(90));
    assert_eq!(settled.data().account_id, Some(scene.catalog.account));

    let undone = scene.undo(id).await.unwrap();
    assert_eq!((undone.created, undone.settled), (0, 1));
    let after = scene.entry(entry_id).await;
    assert!(after.data() == before.data());
    let status = scene.commission_status(reopening.closing_id).await;
    assert_eq!(status, CommissionStatus::Confirmed);
    let again = scene.upload(&lower("B1")).await;
    assert_eq!(situations(&again), [LineSituation::New]);
}

#[sqlx::test(migrations = false)]
async fn an_entry_of_an_earlier_import_gets_its_line_back(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let entry_id = scene.store(scene.awaited(Uuid::now_v7())).await.id();
    let first = scene.upload(&credit("B1")).await.statement.id;
    scene.settle(first, entry_id).await.unwrap();
    scene.turn(entry_id, EntryStatus::Pending).await;
    let second = scene.upload(&credit("B2")).await.statement.id;
    scene.settle(second, entry_id).await.unwrap();

    scene.undo(second).await.unwrap();
    let lines: Vec<String> =
        sqlx::query_scalar("SELECT bank_id FROM finance.imported_lines WHERE entry_id = $1")
            .bind(entry_id)
            .fetch_all(&scene.pool)
            .await
            .unwrap();
    assert_eq!(lines, ["B1"]);
    // The first one left it in another version.
    let refused = scene.undo(first).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
}

#[sqlx::test(migrations = false)]
async fn any_change_since_the_import_stops_the_whole_undoing(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let transfer = insert_transfer(&scene.pool, scene.actor.workspace_id()).await;
    let in_transfer = format!("transfer_id = '{transfer}', version = version + 1");
    for (change, expected) in [
        ("note = 'x', version = version + 1", UndoObstacle::Changed),
        (
            "deleted_at = now(), version = version + 1",
            UndoObstacle::Removed,
        ),
        (in_transfer.as_str(), UndoObstacle::InTransfer),
    ] {
        sqlx::raw_sql(
            "DELETE FROM finance.confirmed_import_entries; DELETE FROM finance.confirmed_imports; \
             DELETE FROM finance.imported_lines; DELETE FROM finance.entries",
        )
        .execute(&scene.pool)
        .await
        .unwrap();
        let id = scene.upload(&ofx(2)).await.statement.id;
        scene.confirm(id, 2).await.unwrap();
        let change = format!("UPDATE finance.entries SET {change} WHERE amount_cents = 200");
        sqlx::raw_sql(sqlx::AssertSqlSafe(change.as_str()))
            .execute(&scene.pool)
            .await
            .unwrap();
        let counts = scene.counts().await;

        let refused = scene.undo(id).await;
        assert!(matches!(refused, Err(UseCaseError::Refused(_))), "{change}");
        assert_eq!(scene.counts().await, counts, "{change}");
        assert_eq!(scene.statuses().await, "settled 2", "{change}");
        let (import, entries) = scene.group(id).await;
        assert_eq!(import.undone_at, None);
        let obstacles: Vec<_> = entries.iter().map(ImportedEntry::obstacle).collect();
        assert_eq!(obstacles.len(), 2);
        assert!(obstacles.contains(&None) && obstacles.contains(&Some(expected)));
    }
}

#[sqlx::test(migrations = false)]
async fn a_commission_that_changed_stops_the_undoing(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let (entry_id, _) = scene.closed_deal().await;
    let id = scene.upload(&credit("B1")).await.statement.id;
    scene.settle(id, entry_id).await.unwrap();
    sqlx::query("UPDATE finance.commissions SET version = version + 1")
        .execute(&scene.pool)
        .await
        .unwrap();
    let refused = scene.undo(id).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
    let (_, entries) = scene.group(id).await;
    assert_eq!(entries[0].obstacle(), Some(UndoObstacle::CommissionChanged));
}

#[sqlx::test(migrations = false)]
async fn two_people_undo_it_once_and_get_the_same_answer(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(20)).await.statement.id;
    scene.confirm(id, 20).await.unwrap();
    let (first, second) = tokio::join!(scene.undo(id), scene.undo(id));
    assert_eq!(first.unwrap(), second.unwrap());
    assert_eq!(scene.counts().await, (20, 0, 0, 42));
}

#[sqlx::test(migrations = false)]
async fn an_entry_changed_while_the_undoing_waits_stops_it(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(2)).await.statement.id;
    scene.confirm(id, 2).await.unwrap();
    let mut change = scene.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.books FOR SHARE")
        .execute(&mut *change)
        .await
        .unwrap();
    let (undoing, actor, request) = (scene.undoing(), scene.actor.clone(), scene.undo_request(id));
    let waiting = tokio::spawn(async move { undoing.handle(&actor, request).await.map(|_| ()) });
    scene.until_blocked(&waiting).await;
    sqlx::query("UPDATE finance.entries SET version = version + 1 WHERE amount_cents = 200")
        .execute(&mut *change)
        .await
        .unwrap();
    change.commit().await.unwrap();
    let answer = waiting.await.unwrap();
    assert!(matches!(answer, Err(UseCaseError::Conflict(_))));
    assert_eq!(scene.statuses().await, "settled 2");
}

/// Its lines have no identifier of the bank: what is in the book is all that recognizes them.
#[sqlx::test(migrations = false)]
async fn an_import_of_a_csv_is_undone_and_its_file_is_new_again(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload_csv().await.statement.id;
    scene.confirm(id, 2).await.unwrap();
    assert_eq!(scene.counts().await, (2, 0, 0, 3));
    let again = scene.upload_csv().await;
    assert_eq!(situations(&again), [LineSituation::Similar; 2]);

    let undone = scene.undo(id).await.unwrap();
    assert_eq!((undone.created, undone.settled), (2, 0));
    assert_eq!(scene.statuses().await, "cancelled 2");
    let again = scene.upload_csv().await;
    assert_eq!(situations(&again), [LineSituation::New; 2]);
}

#[sqlx::test(migrations = false)]
async fn many_entries_are_undone_in_one_write(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(300)).await.statement.id;
    scene.confirm(id, 300).await.unwrap();
    sqlx::raw_sql(
        "CREATE TABLE public.writes (at TIMESTAMPTZ); \
         CREATE FUNCTION public.count_write() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN INSERT INTO public.writes VALUES (now()); RETURN NULL; END $$; \
         CREATE TRIGGER counted AFTER UPDATE ON finance.entries \
         FOR EACH STATEMENT EXECUTE FUNCTION public.count_write()",
    )
    .execute(&scene.pool)
    .await
    .unwrap();
    scene.undo(id).await.unwrap();
    let writes: i64 = sqlx::query_scalar("SELECT count(*) FROM public.writes")
        .fetch_one(&scene.pool)
        .await
        .unwrap();
    assert_eq!(writes, 1);
    let kept: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.entries WHERE status = 'cancelled' AND version = 2 \
         AND account_changed_at IS NOT NULL \
         AND description = 'Compra inventada ' || amount_cents / 100",
    )
    .fetch_one(&scene.pool)
    .await
    .unwrap();
    assert_eq!(kept, 300);
}

#[sqlx::test(migrations = false)]
async fn one_entry_in_another_version_stops_the_write_of_them_all(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let id = scene.upload(&ofx(3)).await.statement.id;
    scene.confirm(id, 3).await.unwrap();
    let (_, entries) = scene.group(id).await;
    let book = &scene.catalog.book;
    let mut batch = EntryBatch::new(&scene.actor);
    for one in &entries {
        batch = batch.update(one.entry.clone(), one.undone(book).unwrap());
    }
    sqlx::query("UPDATE finance.entries SET version = version + 1 WHERE amount_cents = 200")
        .execute(&scene.pool)
        .await
        .unwrap();
    let repository = PostgresEntryRepository::new(scene.pool.clone());
    let refused = repository.save(&batch).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    assert_eq!(scene.statuses().await, "settled 3");
}

#[ignore = "a measure, to read: cargo test -p finance --release measure_the_undoing -- --ignored --nocapture"]
#[sqlx::test(migrations = false)]
async fn measure_the_undoing_of_5_000_entries(pool: PgPool) {
    let scene = Scene::new(pool).await;
    for round in 1..=5 {
        let id = scene.upload(&ofx(5_000)).await.statement.id;
        let start = Instant::now();
        scene.confirm(id, 5_000).await.unwrap();
        let confirmed = start.elapsed();
        let start = Instant::now();
        scene.undo(id).await.unwrap();
        println!(
            "round {round}: confirmed in {confirmed:?}, undone in {:?}",
            start.elapsed()
        );
    }
}
