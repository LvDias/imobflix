use shared_kernel::PageRequest;

use super::*;
use crate::application::repositories::traits::ConfirmedImportRepository;
use crate::application::usecases::statement_import::undo::{
    UndoStatementImportRequest, UndoStatementImportUseCase,
};
use crate::enterprise::entities::{ConfirmedImport, ImportedEntry, UndoObstacle};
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
        sqlx::raw_sql(&change).execute(&scene.pool).await.unwrap();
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
