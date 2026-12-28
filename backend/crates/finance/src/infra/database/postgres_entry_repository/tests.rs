use std::sync::Arc;

use shared_kernel::Actor;

use super::*;
use crate::enterprise::entities::{EntryData, EntryRecord, Installment, InstallmentPart};
use crate::enterprise::value_objects::{
    BookKind, EntryOrigin, EntryStatus, Frequency, PaymentMethod,
};
use crate::test_support::{
    Catalog, cents, insert_book, insert_catalog, insert_invoice_payment, insert_transfer, migrated,
    owner,
};

const OPERATION: &str = "entry.create";

struct Scene {
    pool: PgPool,
    repository: Arc<PostgresEntryRepository>,
    catalog: Catalog,
    actor: Actor,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let actor = owner(Uuid::now_v7());
        Self {
            pool: pool.clone(),
            repository: Arc::new(PostgresEntryRepository::new(pool.clone())),
            catalog: Catalog::stored(pool, actor.workspace_id()).await,
            actor,
        }
    }

    fn entry(&self, data: EntryData) -> Entry {
        Entry::new(&self.catalog.book, data).unwrap()
    }

    fn income(&self) -> Entry {
        self.entry(self.catalog.entry(EntryGroup::Income))
    }

    async fn save(&self, batch: EntryBatch) -> Result<(), UseCaseError> {
        self.repository.save(&batch).await
    }

    async fn stored(&self, id: Uuid) -> Option<Entry> {
        let book = &self.catalog.book;
        self.repository
            .find(book.workspace_id, book.book_id, &[id])
            .await
            .unwrap()
            .pop()
    }

    async fn counts(&self) -> (i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM finance.entries), (SELECT count(*) FROM kernel.outbox)",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn is_conflict(result: Result<impl Sized, UseCaseError>) -> bool {
    matches!(result, Err(UseCaseError::Conflict(_)))
}

#[sqlx::test(migrations = false)]
async fn every_field_of_an_entry_and_of_the_catalog_survives_the_database(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let book = &scene.catalog.book;
    let found = scene
        .repository
        .catalog(book.workspace_id, book.book_id)
        .await
        .unwrap();
    for category in &book.categories {
        assert_eq!(found.category(category.id()), Some(category));
    }
    assert_eq!(found.categories.len(), book.categories.len());
    assert_eq!(found.subcategories, book.subcategories);
    assert_eq!(found.accounts, book.accounts);
    assert_eq!(found.cards, book.cards);

    let full = scene.entry(EntryData {
        subcategory_id: Some(scene.catalog.subcategory),
        account_id: Some(scene.catalog.account),
        note: Some("Observação".into()),
        external_reference: Some("linha 12".into()),
        origin: EntryOrigin::Charge(Uuid::now_v7()),
        transfer_id: Some(insert_transfer(&pool, book.workspace_id).await),
        ..scene.catalog.entry(EntryGroup::Expense)
    });
    let closing_on = time::macros::date!(2026 - 01 - 25);
    let account = scene.catalog.account;
    let payment_id = insert_invoice_payment(&pool, &book.cards[0], account, closing_on).await;
    let paid = scene.entry(EntryData {
        status: EntryStatus::Settled,
        invoice_payment_id: Some(payment_id),
        ..scene.catalog.card_entry()
    });
    let parts = InstallmentPart::split(full.data().date, cents(1_000), 3).unwrap();
    let data = scene.catalog.entry(EntryGroup::Income);
    let mut entries = Entry::installments(book, data, &parts).unwrap();
    entries.extend([full, paid]);
    scene
        .save(EntryBatch::new(&scene.actor).create(entries.clone()))
        .await
        .unwrap();
    for entry in entries {
        assert!(scene.stored(entry.id()).await == Some(entry));
    }
    assert_eq!(scene.counts().await, (5, 5));
}

/// They are written together, each beside one with the opposite fields: a column in the place of another, or a value
/// that slips to the next entry, changes what is read back.
#[sqlx::test(migrations = false)]
async fn entries_changed_together_keep_each_field_filled_or_empty_as_its_own(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let catalog = &scene.catalog;
    let other = Catalog::stored(&pool, catalog.book.workspace_id).await;
    let closing_on = time::macros::date!(2026 - 01 - 25);
    let payment_id =
        insert_invoice_payment(&pool, &catalog.book.cards[0], catalog.account, closing_on).await;
    let full = EntryData {
        date: time::macros::date!(2026 - 03 - 11),
        description: "Cheio".into(),
        subcategory_id: Some(catalog.subcategory),
        payment_method: PaymentMethod::Boleto,
        account_id: Some(catalog.account),
        amount: cents(111),
        status: EntryStatus::Settled,
        frequency: Frequency::Monthly,
        note: Some("Observação do cheio".into()),
        external_reference: Some("referência do cheio".into()),
        origin: EntryOrigin::Charge(Uuid::now_v7()),
        transfer_id: Some(insert_transfer(&pool, catalog.book.workspace_id).await),
        ..catalog.entry(EntryGroup::Income)
    };
    let empty = EntryData {
        date: time::macros::date!(2026 - 04 - 12),
        description: "Vazio".into(),
        amount: cents(222),
        ..catalog.entry(EntryGroup::Investment)
    };
    let on_card = EntryData {
        date: time::macros::date!(2026 - 01 - 13),
        description: "No cartão".into(),
        amount: cents(333),
        status: EntryStatus::Settled,
        frequency: Frequency::Yearly,
        external_reference: Some("referência do cartão".into()),
        origin: EntryOrigin::Loan(Uuid::now_v7()),
        invoice_payment_id: Some(payment_id),
        ..catalog.card_entry()
    };
    let cancelled = EntryData {
        date: time::macros::date!(2026 - 05 - 14),
        description: "Cancelado".into(),
        payment_method: PaymentMethod::Cash,
        amount: cents(444),
        status: EntryStatus::Cancelled,
        note: Some("Observação do cancelado".into()),
        ..catalog.entry(EntryGroup::Withdrawal)
    };
    let same_account = EntryData {
        account_id: Some(other.account),
        status: EntryStatus::Settled,
        note: Some("Observação do outro livro".into()),
        ..other.entry(EntryGroup::Expense)
    };
    let same_account_changed = EntryData {
        description: "Outro livro".into(),
        subcategory_id: Some(other.subcategory),
        note: None,
        external_reference: Some("referência do outro livro".into()),
        ..same_account.clone()
    };
    // The last one says if the account of the entry has another amount, or one on another day.
    let changes = [
        (&catalog.book, &full, &empty, true),
        (&catalog.book, &empty, &full, true),
        (&catalog.book, &on_card, &cancelled, false),
        (&catalog.book, &cancelled, &on_card, false),
        (&other.book, &same_account, &same_account_changed, false),
    ];
    let before: Vec<Entry> = changes
        .iter()
        .map(|(book, data, ..)| Entry::new(book, (*data).clone()).unwrap())
        .collect();
    scene
        .save(EntryBatch::new(&scene.actor).create(before.clone()))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE finance.entries SET updated_at = '2026-01-01', account_changed_at = '2026-01-01'",
    )
    .execute(&pool)
    .await
    .unwrap();

    let mut batch = EntryBatch::new(&scene.actor);
    let mut expected = Vec::new();
    for (entry, (book, _, data, _)) in before.iter().zip(&changes) {
        let after = entry.changed(book, 1, (*data).clone()).unwrap();
        expected.push(Entry::restore(EntryRecord {
            id: after.id(),
            workspace_id: after.workspace_id(),
            book_id: after.book_id(),
            group: after.group(),
            installment: after.installment(),
            version: 2,
            data: after.data().clone(),
        }));
        batch = batch.update(entry.clone(), after);
    }
    scene.save(batch).await.unwrap();

    for (entry, (.., moves_account)) in expected.iter().zip(&changes) {
        let found = scene
            .repository
            .find(entry.workspace_id(), entry.book_id(), &[entry.id()])
            .await
            .unwrap();
        let name = &entry.data().description;
        assert!(found == [entry.clone()], "{name}");
        let moments: (bool, bool, bool) = sqlx::query_as(
            "SELECT updated_at > '2026-01-01', account_changed_at = updated_at, \
             account_changed_at = '2026-01-01' FROM finance.entries WHERE id = $1",
        )
        .bind(entry.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(moments, (true, *moves_account, !moves_account), "{name}");
    }
}

#[sqlx::test(migrations = false)]
async fn another_workspace_or_book_neither_reads_nor_changes_an_entry(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let book = &scene.catalog.book;
    let entry = scene.income();
    scene
        .save(EntryBatch::new(&scene.actor).create([entry.clone()]))
        .await
        .unwrap();
    let sibling = insert_book(&pool, book.workspace_id, "Pessoal", BookKind::Personal).await;
    let stranger = owner(Uuid::now_v7());
    for (workspace_id, book_id) in [
        (stranger.workspace_id(), book.book_id),
        (book.workspace_id, sibling.id()),
    ] {
        let found = scene
            .repository
            .find(workspace_id, book_id, &[entry.id()])
            .await
            .unwrap();
        assert_eq!(found, []);
        let catalog = scene
            .repository
            .catalog(workspace_id, book_id)
            .await
            .unwrap();
        assert!(catalog.categories.is_empty() && catalog.subcategories.is_empty());
        assert!(catalog.accounts.is_empty() && catalog.cards.is_empty());
    }

    let before = scene.counts().await;
    let changed = entry
        .changed(
            book,
            1,
            EntryData {
                amount: cents(1),
                ..entry.data().clone()
            },
        )
        .unwrap();
    for batch in [
        EntryBatch::new(&stranger).create([scene.income()]),
        EntryBatch::new(&stranger).update(entry.clone(), changed),
        EntryBatch::new(&stranger).remove(entry.clone()),
    ] {
        assert!(is_conflict(scene.save(batch).await));
    }
    assert!(scene.stored(entry.id()).await == Some(entry));
    assert_eq!(scene.counts().await, before);
}

#[sqlx::test(migrations = false)]
async fn the_database_itself_refuses_references_to_another_book_or_workspace(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entry = scene.entry(EntryData {
        subcategory_id: Some(scene.catalog.subcategory),
        account_id: Some(scene.catalog.account),
        ..scene.catalog.entry(EntryGroup::Expense)
    });
    let on_card = scene.entry(scene.catalog.card_entry());
    scene
        .save(EntryBatch::new(&scene.actor).create([entry.clone(), on_card.clone()]))
        .await
        .unwrap();
    let workspace_id = scene.actor.workspace_id();
    for other in [
        Catalog::stored(&pool, workspace_id).await,
        Catalog::stored(&pool, Uuid::now_v7()).await,
    ] {
        for (sql, id, target) in [
            (
                "UPDATE finance.entries SET category_id = $2 WHERE id = $1",
                entry.id(),
                other.category(EntryGroup::Expense),
            ),
            (
                "UPDATE finance.entries SET subcategory_id = $2 WHERE id = $1",
                entry.id(),
                other.subcategory,
            ),
            (
                "UPDATE finance.entries SET account_id = $2 WHERE id = $1",
                entry.id(),
                other.account,
            ),
            (
                "UPDATE finance.entries SET card_id = $2 WHERE id = $1",
                on_card.id(),
                other.card,
            ),
            (
                "UPDATE finance.entries SET book_id = $2 WHERE id = $1",
                entry.id(),
                other.book.book_id,
            ),
            (
                "UPDATE finance.subcategories SET category_id = $2 WHERE id = $1",
                scene.catalog.subcategory,
                other.category(EntryGroup::Expense),
            ),
        ] {
            let error = sqlx::query(sql)
                .bind(id)
                .bind(target)
                .execute(&pool)
                .await
                .unwrap_err();
            assert!(
                error
                    .as_database_error()
                    .unwrap()
                    .is_foreign_key_violation(),
                "{sql}: {error}"
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_category_with_entries_cannot_change_group_even_past_the_use_case(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entry = scene.income();
    scene
        .save(EntryBatch::new(&scene.actor).create([entry.clone()]))
        .await
        .unwrap();
    let change = |id: Uuid| {
        sqlx::query("UPDATE finance.categories SET entry_group = 'withdrawal' WHERE id = $1")
            .bind(id)
            .execute(&pool)
    };
    let refused = change(entry.data().category_id).await.unwrap_err();
    assert!(
        refused
            .as_database_error()
            .unwrap()
            .is_foreign_key_violation()
    );
    let unused = scene.catalog.category(EntryGroup::Expense);
    assert_eq!(change(unused).await.unwrap().rows_affected(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_batch_is_saved_whole_with_its_audit_or_not_at_all(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let [kept, removed] = [scene.income(), scene.income()];
    scene
        .save(EntryBatch::new(&scene.actor).create([kept.clone(), removed.clone()]))
        .await
        .unwrap();
    scene
        .save(EntryBatch::new(&scene.actor).remove(removed.clone()))
        .await
        .unwrap();
    assert!(scene.stored(removed.id()).await.is_none());
    let before = scene.counts().await;
    assert_eq!(before, (2, 3));

    let after = kept
        .changed(
            &scene.catalog.book,
            1,
            EntryData {
                amount: cents(1),
                ..kept.data().clone()
            },
        )
        .unwrap();
    let batch = EntryBatch::new(&scene.actor)
        .create([scene.income()])
        .update(kept.clone(), after)
        .remove(removed);
    assert!(is_conflict(scene.save(batch).await));
    assert_eq!(scene.counts().await, before);
    assert!(scene.stored(kept.id()).await == Some(kept));
}

#[sqlx::test(migrations = false)]
async fn of_two_simultaneous_changes_only_one_wins(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entry = scene.income();
    scene
        .save(EntryBatch::new(&scene.actor).create([entry.clone()]))
        .await
        .unwrap();
    let tasks: Vec<_> = (1..=5)
        .map(|amount| {
            let data = EntryData {
                amount: cents(amount),
                ..entry.data().clone()
            };
            let after = entry.changed(&scene.catalog.book, 1, data).unwrap();
            let batch = EntryBatch::new(&scene.actor).update(entry.clone(), after);
            let repository = scene.repository.clone();
            tokio::spawn(async move { repository.save(&batch).await })
        })
        .collect();
    let mut saved = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(()) => saved += 1,
            Err(error) => assert!(matches!(error, UseCaseError::Conflict(_)), "{error}"),
        }
    }
    assert_eq!(saved, 1);
    assert_eq!(scene.stored(entry.id()).await.unwrap().version(), 2);
    assert_eq!(scene.counts().await, (1, 2));
}

#[sqlx::test(migrations = false)]
async fn a_repeated_action_creates_once_even_at_the_same_time(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let action = Action::new(&scene.actor, OPERATION, Uuid::now_v7());
    let tasks: Vec<_> = (0..5)
        .map(|_| {
            let batch = EntryBatch::new(&scene.actor).create([scene.income()]);
            let (repository, action) = (scene.repository.clone(), action.clone());
            tokio::spawn(async move { repository.create(&batch, &action).await.unwrap() })
        })
        .collect();
    let mut answers = Vec::new();
    for task in tasks {
        answers.push(task.await.unwrap());
    }
    assert!(answers.iter().all(|ids| ids == &answers[0]));
    assert!(scene.stored(answers[0][0]).await.is_some());
    assert_eq!(scene.counts().await, (1, 1));

    let colleague = Actor::new(
        Uuid::now_v7(),
        scene.actor.workspace_id(),
        vec![],
        scene.actor.channel(),
    );
    for (actor, operation) in [(&colleague, OPERATION), (&scene.actor, "transfer.create")] {
        let entry = scene.income();
        let batch = EntryBatch::new(actor).create([entry.clone()]);
        let action = Action::new(actor, operation, action.id);
        let ids = scene.repository.create(&batch, &action).await.unwrap();
        assert_eq!(ids, [entry.id()]);
    }
}

#[sqlx::test(migrations = false)]
async fn a_failed_action_can_be_tried_again_with_the_same_id(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let action = Action::new(&scene.actor, OPERATION, Uuid::now_v7());
    let missing = scene.income();
    let failing = EntryBatch::new(&scene.actor)
        .create([scene.income()])
        .remove(missing);
    assert!(is_conflict(
        scene.repository.create(&failing, &action).await
    ));
    let entry = scene.income();
    let batch = EntryBatch::new(&scene.actor).create([entry.clone()]);
    let ids = scene.repository.create(&batch, &action).await.unwrap();
    assert_eq!(ids, [entry.id()]);
}

#[sqlx::test(migrations = false)]
async fn what_was_removed_since_the_form_opened_takes_no_new_entry(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let old = scene.entry(EntryData {
        subcategory_id: Some(scene.catalog.subcategory),
        account_id: Some(scene.catalog.account),
        ..scene.catalog.entry(EntryGroup::Expense)
    });
    let old_on_card = scene.entry(scene.catalog.card_entry());
    let used = [old.clone(), old_on_card.clone()];
    scene
        .save(EntryBatch::new(&scene.actor).create(used))
        .await
        .unwrap();
    for sql in [
        "UPDATE finance.categories SET deleted_at = now()",
        "UPDATE finance.subcategories SET deleted_at = now()",
        "UPDATE finance.accounts SET deleted_at = now()",
        "UPDATE finance.cards SET deleted_at = now()",
        "UPDATE finance.books SET deleted_at = now()",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
        let entry = if sql.contains("cards") {
            &old_on_card
        } else {
            &old
        };
        let new = scene.entry(entry.data().clone());
        let batch = EntryBatch::new(&scene.actor).create([new]);
        assert!(is_conflict(scene.save(batch).await), "{sql}");

        if !sql.contains("books") {
            let current = scene.stored(entry.id()).await.unwrap();
            let data = EntryData {
                amount: cents(current.data().amount.cents() + 1),
                ..current.data().clone()
            };
            let after = current
                .changed(&scene.catalog.book, current.version(), data)
                .unwrap();
            let batch = EntryBatch::new(&scene.actor).update(current, after);
            scene.save(batch).await.unwrap();
        }
        let table = sql.split(' ').nth(1).unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET deleted_at = NULL"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_removal_in_progress_holds_the_new_entry_until_it_is_decided(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let full = EntryData {
        subcategory_id: Some(scene.catalog.subcategory),
        account_id: Some(scene.catalog.account),
        ..scene.catalog.entry(EntryGroup::Expense)
    };
    for (removal, data) in [
        ("UPDATE finance.books SET deleted_at = now()", &full),
        ("UPDATE finance.categories SET deleted_at = now()", &full),
        ("UPDATE finance.subcategories SET deleted_at = now()", &full),
        ("UPDATE finance.accounts SET deleted_at = now()", &full),
        (
            "UPDATE finance.cards SET deleted_at = now()",
            &scene.catalog.card_entry(),
        ),
    ] {
        for removed in [false, true] {
            let mut tx = pool.begin().await.unwrap();
            sqlx::query(removal).execute(&mut *tx).await.unwrap();
            let batch = EntryBatch::new(&scene.actor).create([scene.entry(data.clone())]);
            let repository = scene.repository.clone();
            let waiting = tokio::spawn(async move { repository.save(&batch).await });
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            assert!(!waiting.is_finished(), "{removal}");
            if removed {
                tx.commit().await.unwrap();
            } else {
                tx.rollback().await.unwrap();
            }
            let saved = waiting.await.unwrap();
            assert_eq!(is_conflict(saved), removed, "{removal}");
        }
        let table = removal.split(' ').nth(1).unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET deleted_at = NULL"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    assert_eq!(scene.counts().await, (5, 5));
}

#[sqlx::test(migrations = false)]
async fn whoever_holds_the_card_holds_every_change_to_its_entries(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let pending = scene.entry(scene.catalog.card_entry());
    let cancelled = scene.entry(EntryData {
        status: EntryStatus::Cancelled,
        ..scene.catalog.card_entry()
    });
    scene
        .save(EntryBatch::new(&scene.actor).create([pending.clone(), cancelled.clone()]))
        .await
        .unwrap();
    let mut removal = pool.begin().await.unwrap();
    sqlx::query("UPDATE finance.cards SET deleted_at = now()")
        .execute(&mut *removal)
        .await
        .unwrap();
    let mut waiting = Vec::new();
    for (entry, data) in [
        (
            &pending,
            EntryData {
                date: time::macros::date!(2025 - 12 - 01),
                ..pending.data().clone()
            },
        ),
        (
            &cancelled,
            EntryData {
                status: EntryStatus::Pending,
                ..cancelled.data().clone()
            },
        ),
    ] {
        let after = entry.changed(&scene.catalog.book, 1, data).unwrap();
        let batch = EntryBatch::new(&scene.actor).update(entry.clone(), after);
        let repository = scene.repository.clone();
        waiting.push(tokio::spawn(async move { repository.save(&batch).await }));
    }
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(waiting.iter().all(|task| !task.is_finished()));
    removal.commit().await.unwrap();
    let mut results = Vec::new();
    for task in waiting {
        results.push(is_conflict(task.await.unwrap()));
    }
    assert_eq!(results, [false, true]);
}

#[sqlx::test(migrations = false)]
async fn an_entry_that_leaves_a_card_waits_for_whoever_holds_it(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entry = scene.entry(scene.catalog.card_entry());
    scene
        .save(EntryBatch::new(&scene.actor).create([entry.clone()]))
        .await
        .unwrap();
    let mut payment = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM finance.cards FOR UPDATE")
        .execute(&mut *payment)
        .await
        .unwrap();
    let data = EntryData {
        payment_method: crate::enterprise::value_objects::PaymentMethod::Pix,
        card_id: None,
        ..entry.data().clone()
    };
    let after = entry.changed(&scene.catalog.book, 1, data).unwrap();
    let batch = EntryBatch::new(&scene.actor).update(entry, after);
    let repository = scene.repository.clone();
    let waiting = tokio::spawn(async move { repository.save(&batch).await });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(!waiting.is_finished());
    payment.commit().await.unwrap();
    waiting.await.unwrap().unwrap();
}

#[sqlx::test(migrations = false)]
async fn crossed_changes_and_removals_give_a_conflict_and_not_a_deadlock(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let (first, second) = (scene.income(), scene.income());
    scene
        .save(EntryBatch::new(&scene.actor).create([first.clone(), second.clone()]))
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE FUNCTION finance.slow() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN PERFORM pg_sleep(0.3); RETURN NEW; END $$; \
         CREATE TRIGGER slow AFTER UPDATE ON finance.entries \
         FOR EACH ROW EXECUTE FUNCTION finance.slow()",
    )
    .execute(&pool)
    .await
    .unwrap();
    let crossed = [(&first, &second), (&second, &first)].map(|(changed, removed)| {
        let data = EntryData {
            amount: cents(7),
            ..changed.data().clone()
        };
        let after = changed.changed(&scene.catalog.book, 1, data).unwrap();
        let batch = EntryBatch::new(&scene.actor)
            .update(changed.clone(), after)
            .remove(removed.clone());
        let repository = scene.repository.clone();
        tokio::spawn(async move { repository.save(&batch).await })
    });
    let mut conflicts = 0;
    for task in crossed {
        match task.await.unwrap() {
            Ok(()) => {}
            Err(UseCaseError::Conflict(_)) => conflicts += 1,
            Err(error) => panic!("{error:?}"),
        }
    }
    assert_eq!(conflicts, 1);
}

#[sqlx::test(migrations = false)]
async fn a_category_that_changed_group_meanwhile_is_a_conflict(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let income = scene.income();
    let expense = scene.entry(scene.catalog.entry(EntryGroup::Expense));
    scene
        .save(EntryBatch::new(&scene.actor).create([expense.clone()]))
        .await
        .unwrap();
    let after = expense
        .changed(&scene.catalog.book, 1, income.data().clone())
        .unwrap();
    sqlx::query("UPDATE finance.categories SET entry_group = 'contribution' WHERE id = $1")
        .bind(income.data().category_id)
        .execute(&pool)
        .await
        .unwrap();

    let batch = || EntryBatch::new(&scene.actor);
    assert!(is_conflict(scene.save(batch().create([income])).await));
    assert!(is_conflict(
        scene.save(batch().update(expense, after)).await
    ));
    assert_eq!(scene.counts().await, (1, 1));
}

#[sqlx::test(migrations = false)]
async fn saving_without_changes_still_refuses_an_old_version(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entry = scene.income();
    scene
        .save(EntryBatch::new(&scene.actor).create([entry.clone()]))
        .await
        .unwrap();
    let same = || EntryBatch::new(&scene.actor).update(entry.clone(), entry.clone());
    scene.save(same()).await.unwrap();
    assert_eq!(scene.counts().await, (1, 1));
    let data = EntryData {
        amount: cents(7),
        ..entry.data().clone()
    };
    let after = entry.changed(&scene.catalog.book, 1, data).unwrap();
    scene
        .save(EntryBatch::new(&scene.actor).update(entry.clone(), after))
        .await
        .unwrap();
    assert!(is_conflict(scene.save(same()).await));
}

#[sqlx::test(migrations = false)]
async fn a_database_error_carries_no_amount_nor_text(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let entry = scene.entry(EntryData {
        description: "Consulta sigilosa".into(),
        note: Some("Nota sigilosa".into()),
        amount: cents(98_765_432_101),
        ..scene.catalog.entry(EntryGroup::Expense)
    });
    let batch = EntryBatch::new(&scene.actor).create([entry.clone(), entry]);
    let error = scene.save(batch).await.unwrap_err();
    assert!(matches!(error, UseCaseError::Internal(_)));
    for text in [error.to_string(), format!("{error:?}")] {
        assert!(
            !text.contains("sigilosa") && !text.contains("98765432101"),
            "{text}"
        );
    }
    assert_eq!(scene.counts().await, (0, 0));
}

#[sqlx::test(migrations = false)]
async fn names_are_unique_among_the_active_ones_ignoring_case(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let mut copy = Catalog::for_book(scene.catalog.book.workspace_id, scene.catalog.book.book_id);
    copy.book.subcategories.clear();
    copy.book.accounts.clear();
    copy.book.cards.clear();
    copy.book.categories.truncate(1);
    let name = copy.book.categories[0].data().name.to_uppercase();
    let data = CategoryData {
        name,
        ..copy.book.categories[0].data().clone()
    };
    copy.book.categories =
        vec![Category::new(copy.book.workspace_id, copy.book.book_id, data).unwrap()];
    let refused = insert_catalog(&pool, &copy.book).await.unwrap_err();
    assert!(refused.as_database_error().unwrap().is_unique_violation());
    sqlx::query("UPDATE finance.categories SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    insert_catalog(&pool, &copy.book).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn one_refused_entry_in_the_middle_leaves_no_entry_and_no_event(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let broken = |change: fn(&mut EntryRecord)| {
        let entry = scene.income();
        let mut record = EntryRecord {
            id: entry.id(),
            workspace_id: entry.workspace_id(),
            book_id: entry.book_id(),
            group: entry.group(),
            installment: None,
            version: 1,
            data: entry.data().clone(),
        };
        change(&mut record);
        Entry::restore(record)
    };
    let wrong_group = broken(|record| record.group = EntryGroup::Expense);
    let wrong_part = broken(|record| {
        record.installment = Some(Installment {
            series_id: Uuid::now_v7(),
            number: 3,
            count: 2,
        });
    });
    for (refused, expected) in [
        (wrong_group, "conflict: entry category"),
        (wrong_part, "entries_installment_rule"),
    ] {
        let batch = EntryBatch::new(&scene.actor).create([scene.income(), refused, scene.income()]);
        let error = scene.save(batch).await.unwrap_err().to_string();
        assert!(error.contains(expected), "{error}");
        assert_eq!(scene.counts().await, (0, 0));
    }
}

#[sqlx::test(migrations = false)]
async fn the_events_of_a_batch_are_stored_in_its_order(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let [before, removed] = [scene.income(), scene.income()];
    let stored = [before.clone(), removed.clone()];
    scene
        .save(EntryBatch::new(&scene.actor).create(stored))
        .await
        .unwrap();
    let data = EntryData {
        amount: cents(77),
        ..before.data().clone()
    };
    let after = before.changed(&scene.catalog.book, 1, data).unwrap();
    let created = [scene.income(), scene.income()];
    let expected = [
        ("created", created[0].id()),
        ("created", created[1].id()),
        ("updated", before.id()),
        ("deleted", removed.id()),
    ]
    .map(|(action, id)| (action.to_string(), id.to_string()));
    let batch = EntryBatch::new(&scene.actor)
        .create(created)
        .update(before, after)
        .remove(removed);
    scene.save(batch).await.unwrap();
    let events: Vec<(String, String)> = sqlx::query_as(
        "SELECT payload ->> 'action', payload ->> 'entity_id' FROM kernel.outbox \
         ORDER BY ctid OFFSET 2",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(events, expected);
}
