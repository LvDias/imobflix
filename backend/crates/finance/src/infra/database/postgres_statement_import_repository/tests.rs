use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use shared_kernel::Actor;
use sqlx::postgres::PgPoolOptions;
use time::Duration;
use time::macros::{date, datetime};
use tokio::task::JoinHandle;

use super::*;
use crate::application::action::Action;
use crate::application::book_access::BookAccess;
use crate::application::entry_batch::EntryBatch;
use crate::application::ports::InMemoryFinanceMembers;
use crate::application::repositories::traits::EntryRepository;
use crate::application::usecases::statement_import::confirm::{
    ChosenLine, ConfirmStatementImportRequest, ConfirmStatementImportResponse,
    ConfirmStatementImportUseCase, ConfirmedStatement,
};
use crate::application::usecases::statement_import::register::{
    RegisterStatementImportRequest, RegisterStatementImportUseCase, RegisteredStatement,
};
use crate::application::usecases::statement_import::{StatementImportDesk, StatementPreview};
use crate::enterprise::entities::{Entry, EntryData};
use crate::enterprise::value_objects::{EntryGroup, EntryOrigin, EntryStatus, LineSituation};
use crate::infra::database::{
    PostgresBookRepository, PostgresEntryListRepository, PostgresEntryRepository,
};
use crate::test_support::{Catalog, cents, migrated, owner};
use crate::year_tests::desk::Desk;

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
            Ok(RegisteredStatement::Preview(preview)) => preview,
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

    async fn blocked(
        &self,
        request: ConfirmStatementImportRequest,
    ) -> JoinHandle<ConfirmationAnswer> {
        let confirm = ConfirmStatementImportUseCase::new(desk(&self.pool));
        let actor = self.actor.clone();
        let waiting = tokio::spawn(async move { confirm.handle(&actor, request).await });
        let is_blocked = "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
            WHERE datname = current_database() AND wait_event_type = 'Lock')";
        while !sqlx::query_scalar::<_, bool>(is_blocked)
            .fetch_one(&self.pool)
            .await
            .unwrap()
        {
            assert!(!waiting.is_finished());
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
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
    let entry = scene.store(scene.catalog.entry(EntryGroup::Expense)).await;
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
        (first, Some(other), Pending, commission),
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
    let received = ofx(1).replace("-1.00", "1.00");
    let preview = scene.upload(&received).await;
    let history = scene.repository.history(&preview.statement).await.unwrap();
    let found: Vec<Uuid> = history.entries.iter().map(Entry::id).collect();
    assert_eq!(found, ids[..2]);
    assert_eq!(situations(&preview), [LineSituation::Similar]);
    assert_eq!(preview.checked[0].similar, Some(ids[0]));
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

const OLD_ENTRIES: i64 = 20_000;

async fn filled(pool: &PgPool) -> Arc<Scene> {
    let scene = Scene::new(pool.clone()).await;
    sqlx::query(
        "INSERT INTO finance.entries (id, workspace_id, book_id, entry_group, category_id, \
         entry_date, description, payment_method, amount_cents, status, frequency, origin, \
         version) \
         SELECT gen_random_uuid(), $1, $2, 'expense', $3, date '2025-01-01' + (n % 365)::int, \
         'Lançamento inventado ' || n, 'pix', 1000 + n, 'settled', 'once', 'manual', 1 \
         FROM generate_series(1, $4) AS n",
    )
    .bind(scene.actor.workspace_id())
    .bind(scene.catalog.book.book_id)
    .bind(scene.catalog.category(EntryGroup::Expense))
    .bind(OLD_ENTRIES)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("ANALYZE finance.entries")
        .execute(pool)
        .await
        .unwrap();
    Arc::new(scene)
}

/// Calls again and again until the import ends, so one call always starts right after the lock.
fn slowest_until<F>(
    is_over: &Arc<AtomicBool>,
    call: impl Fn() -> F + Send + Sync + 'static,
) -> JoinHandle<(std::time::Duration, usize)>
where
    F: Future<Output = ()> + Send + 'static,
{
    let is_over = is_over.clone();
    tokio::spawn(async move {
        let (mut slowest, mut calls) = (std::time::Duration::ZERO, 0);
        while !is_over.load(Ordering::Relaxed) {
            let start = Instant::now();
            call().await;
            slowest = slowest.max(start.elapsed());
            calls += 1;
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        (slowest, calls)
    })
}

/// Run by measure-import-lock.yml, with the pool of the API: 10 connections.
#[ignore = "only measures"]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn measures_how_long_an_import_holds_the_book() {
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPoolOptions::new().connect(&url).await.unwrap();
    let elsewhere = filled(&pool).await;
    let reader = Arc::new(Desk::new(&pool, elsewhere.actor.clone()));
    let other_book = elsewhere.catalog.book.book_id;

    for (lines, writers) in [(300, 1), (5_000, 1), (5_000, 12)] {
        for round in 1..=3 {
            let scene = filled(&pool).await;
            let id = scene.upload(&ofx(lines)).await.statement.id;
            let write = |scene: Arc<Scene>| async move {
                let data = EntryData {
                    amount: cents(1),
                    ..scene.catalog.entry(EntryGroup::Expense)
                };
                scene.store(data).await;
            };
            let read = move |reader: Arc<Desk>| async move {
                assert_eq!(
                    reader.list(other_book, None, vec![]).await.meta.total,
                    20_000
                );
            };
            println!("{lines} lines, {writers} saving in the same book, round {round}");
            let start = Instant::now();
            write(scene.clone()).await;
            let quiet_write = start.elapsed();
            let start = Instant::now();
            read(reader.clone()).await;
            println!(
                "  alone: save {quiet_write:?}, read elsewhere {:?}",
                start.elapsed()
            );

            let is_over = Arc::new(AtomicBool::new(false));
            let saving: Vec<_> = (0..writers)
                .map(|_| {
                    let scene = scene.clone();
                    slowest_until(&is_over, move || write(scene.clone()))
                })
                .collect();
            let reader = reader.clone();
            let reading = slowest_until(&is_over, move || read(reader.clone()));
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let start = Instant::now();
            let confirmed = scene.confirm(id, lines).await.unwrap();
            let whole = start.elapsed();
            is_over.store(true, Ordering::Relaxed);
            assert_eq!(confirmed.entries, lines);
            let mut slowest_save = std::time::Duration::ZERO;
            for writer in saving {
                slowest_save = slowest_save.max(writer.await.unwrap().0);
            }
            let (slowest_read, reads) = reading.await.unwrap();
            println!(
                "  whole confirmation {whole:?}, slowest save in the book {slowest_save:?}, \
                 slowest read elsewhere {slowest_read:?} of {reads}"
            );
        }
    }
}
