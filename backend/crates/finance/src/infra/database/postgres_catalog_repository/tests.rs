use std::time::Duration;

use time::macros::date;
use uuid::Uuid;

use super::*;
use crate::application::audit;
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{
    AccountData, BookCatalog, Card, Category, CategoryData, Entry, EntryData, SubcategoryData,
};
use crate::enterprise::value_objects::{EntryGroup, EntryStatus, Risk};
use crate::infra::database::PostgresEntryRepository;
use crate::infra::database::entry_store::write_entries;
use crate::test_support::{Catalog, card, migrated, owner};

const TODAY: Date = date!(2026 - 01 - 15);

struct Scene {
    pool: PgPool,
    actor: shared_kernel::Actor,
    catalog: Catalog,
}

impl Scene {
    async fn new(pool: PgPool) -> Self {
        migrated(&pool).await;
        let actor = owner(Uuid::now_v7());
        Self {
            catalog: Catalog::stored(&pool, actor.workspace_id()).await,
            actor,
            pool,
        }
    }

    fn records(&self) -> PostgresCatalogRepository {
        PostgresCatalogRepository::new(self.pool.clone())
    }

    fn event<D: StoredRecord>(&self, record: &BookRecord<D>) -> OutboxEvent {
        audit::updated(&self.actor, D::ENTITY, record.id(), vec![], vec![]).unwrap()
    }

    async fn create<D: StoredRecord>(&self, data: D) -> Result<BookRecord<D>, UseCaseError> {
        let book = &self.catalog.book;
        let record = BookRecord::new(book.workspace_id, book.book_id, data)?;
        let event = self.event(&record);
        self.records().create(&record, &event).await?;
        Ok(record)
    }

    async fn update<D: StoredRecord>(
        &self,
        before: &BookRecord<D>,
        today: Date,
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
        self.records().update(before, &after, today, &event).await?;
        Ok(after)
    }

    async fn remove<D: StoredRecord>(&self, record: &BookRecord<D>) -> Result<(), UseCaseError> {
        self.records().remove(record, &self.event(record)).await
    }

    async fn add_entry(&self, data: EntryData) -> Entry {
        let entry = Entry::new(&self.catalog.book, data).unwrap();
        self.entries(EntryBatch::new(&self.actor).create([entry.clone()]))
            .await;
        entry
    }

    async fn entries(&self, batch: EntryBatch) {
        PostgresEntryRepository::new(self.pool.clone())
            .save(&batch)
            .await
            .unwrap();
    }

    async fn stored(&self) -> BookCatalog {
        let book = &self.catalog.book;
        PostgresEntryRepository::new(self.pool.clone())
            .catalog(book.workspace_id, book.book_id)
            .await
            .unwrap()
    }

    fn category(&self, group: EntryGroup) -> &Category {
        let id = self.catalog.category(group);
        self.catalog.book.category(id).unwrap()
    }

    fn card(&self) -> &Card {
        &self.catalog.book.cards[0]
    }

    async fn previous_days(&self) -> Vec<(Date, i16, i16)> {
        sqlx::query_as(
            "SELECT valid_until, closing_day, due_day FROM finance.card_previous_days \
             ORDER BY valid_until",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

fn account(name: &str) -> AccountData {
    AccountData {
        name: name.into(),
        bank: None,
        last_digits: None,
    }
}

fn subcategory(category_id: Option<Uuid>, name: &str) -> SubcategoryData {
    SubcategoryData {
        category_id,
        name: name.into(),
    }
}

fn field(error: UseCaseError) -> Option<String> {
    assert_eq!(error.status().as_u16(), 422, "{error}");
    error.body().error.field
}

#[sqlx::test(migrations = false)]
async fn a_name_repeats_only_after_the_other_is_removed_whatever_the_case(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let category = |name: &str| CategoryData {
        name: name.into(),
        group: EntryGroup::Expense,
        risk: None,
        external_reference: None,
    };
    let first = scene.create(category("Água")).await.unwrap();
    let repeated = scene.create(category("ÁGUA")).await;
    assert_eq!(field(repeated.err().unwrap()).as_deref(), Some("name"));
    let other = scene.create(category("Luz")).await.unwrap();
    let renamed = scene.update(&other, TODAY, category("água")).await;
    assert_eq!(field(renamed.err().unwrap()).as_deref(), Some("name"));
    scene.remove(&first).await.unwrap();
    scene.create(category("ÁGUA")).await.unwrap();

    scene.create(account("Reserva")).await.unwrap();
    let repeated = scene.create(account("reserva")).await;
    assert_eq!(field(repeated.err().unwrap()).as_deref(), Some("name"));
    scene.create(card("Azul", 1, 1, 1)).await.unwrap();
    let repeated = scene.create(card("AZUL", 1, 1, 1)).await;
    assert_eq!(field(repeated.err().unwrap()).as_deref(), Some("name"));

    let expense = Some(scene.catalog.category(EntryGroup::Expense));
    let income = Some(scene.catalog.category(EntryGroup::Income));
    for (category_id, name, accepted) in [
        (expense, "Detalhe", true),
        (expense, "DETALHE", false),
        (income, "Detalhe", true),
        (None, "Detalhe", true),
        (None, "detalhe", false),
    ] {
        let result = scene.create(subcategory(category_id, name)).await;
        assert_eq!(result.is_ok(), accepted, "{name}");
    }
}

#[sqlx::test(migrations = false)]
async fn group_and_risk_stay_once_an_entry_used_the_category_even_a_removed_one(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let investment = scene.category(EntryGroup::Investment);
    let data = |group, risk, name: &str| CategoryData {
        name: name.into(),
        group,
        risk,
        external_reference: None,
    };
    let high = data(EntryGroup::Investment, Some(Risk::High), "Fundo");
    let changed = scene.update(investment, TODAY, high).await.unwrap();

    let entry = scene
        .add_entry(scene.catalog.entry(EntryGroup::Investment))
        .await;
    let batch = EntryBatch::new(&scene.actor).remove(entry);
    scene.entries(batch).await;
    for (group, risk) in [
        (EntryGroup::Investment, Some(Risk::Low)),
        (EntryGroup::Redemption, Some(Risk::High)),
        (EntryGroup::Expense, None),
    ] {
        let refused = scene
            .update(&changed, TODAY, data(group, risk, "Fundo"))
            .await;
        assert!(
            matches!(refused, Err(UseCaseError::Refused(_))),
            "{group:?}"
        );
    }
    let renamed = data(EntryGroup::Investment, Some(Risk::High), "Ações");
    let renamed = scene.update(&changed, TODAY, renamed).await.unwrap();
    assert_eq!(scene.stored().await.category(renamed.id()), Some(&renamed));
}

#[sqlx::test(migrations = false)]
async fn a_change_of_group_waits_for_an_entry_being_saved_and_then_refuses(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let category = scene.category(EntryGroup::Income).clone();
    let entry = Entry::new(&scene.catalog.book, scene.catalog.entry(EntryGroup::Income)).unwrap();
    let mut saving = scene.pool.begin().await.unwrap();
    let batch = EntryBatch::new(&scene.actor).create([entry]);
    write_entries(&mut saving, &batch).await.unwrap();

    let data = CategoryData {
        group: EntryGroup::Expense,
        ..category.data().clone()
    };
    let commit = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        saving.commit().await.unwrap();
    };
    let (refused, ()) = tokio::join!(scene.update(&category, TODAY, data), commit);
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
}

#[sqlx::test(migrations = false)]
async fn a_subcategory_is_renamed_but_never_changes_category(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let general = scene.catalog.book.subcategories[0].clone();
    let expense = Some(scene.catalog.category(EntryGroup::Expense));
    let own = scene.create(subcategory(expense, "Detalhe")).await.unwrap();
    for (before, category_id) in [(&general, expense), (&own, None)] {
        let moved = subcategory(category_id, "Outro");
        let refused = scene.update(before, TODAY, moved).await;
        assert_eq!(field(refused.err().unwrap()).as_deref(), Some("category"));
        let renamed = subcategory(before.data().category_id, "Outro");
        scene.update(before, TODAY, renamed).await.unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_subcategory_is_not_created_in_a_category_removed_meanwhile(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let category = scene.category(EntryGroup::Expense);
    let mut removal = scene.pool.begin().await.unwrap();
    sqlx::query("UPDATE finance.categories SET deleted_at = now() WHERE id = $1")
        .bind(category.id())
        .execute(&mut *removal)
        .await
        .unwrap();
    let commit = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        removal.commit().await.unwrap();
    };
    let data = subcategory(Some(category.id()), "Detalhe");
    let (refused, ()) = tokio::join!(scene.create(data), commit);
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
}

#[sqlx::test(migrations = false)]
async fn the_old_days_of_a_card_with_entries_are_kept_until_yesterday(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let days = |closing, due| card("Cartão", 1_000_000, closing, due);
    let saved = scene
        .update(scene.card(), TODAY, days(20, 5))
        .await
        .unwrap();
    assert_eq!(scene.previous_days().await, []);

    scene.add_entry(scene.catalog.card_entry()).await;
    let limit = card("Cartão", 5, 20, 5);
    let saved = scene.update(&saved, TODAY, limit).await.unwrap();
    assert_eq!(scene.previous_days().await, []);
    let saved = scene.update(&saved, TODAY, days(10, 5)).await.unwrap();
    let saved = scene.update(&saved, TODAY, days(11, 6)).await.unwrap();
    let first = (date!(2026 - 01 - 14), 20, 5);
    assert_eq!(scene.previous_days().await, [first]);
    let tomorrow = date!(2026 - 01 - 16);
    scene.update(&saved, tomorrow, days(12, 6)).await.unwrap();
    assert_eq!(scene.previous_days().await, [first, (TODAY, 11, 6)]);
}

#[sqlx::test(migrations = false)]
async fn a_card_leaves_only_without_pending_entries_and_old_entries_keep_its_name(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let entry = scene.add_entry(scene.catalog.card_entry()).await;
    let refused = scene.remove(scene.card()).await;
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));

    let cancelled = EntryData {
        status: EntryStatus::Cancelled,
        ..entry.data().clone()
    };
    let after = entry.changed(&scene.catalog.book, 1, cancelled).unwrap();
    let batch = EntryBatch::new(&scene.actor).update(entry, after);
    scene.entries(batch).await;
    scene.remove(scene.card()).await.unwrap();
    let stored = scene.stored().await;
    let removed = stored.card(scene.catalog.card).unwrap();
    assert!(removed.is_removed());
    assert_eq!(removed.data().name, "Cartão");
}

#[sqlx::test(migrations = false)]
async fn a_removed_entry_neither_keeps_a_card_nor_its_old_days(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let entry = scene.add_entry(scene.catalog.card_entry()).await;
    let batch = EntryBatch::new(&scene.actor).remove(entry);
    scene.entries(batch).await;
    let days = card("Cartão", 1_000_000, 10, 5);
    let saved = scene.update(scene.card(), TODAY, days).await.unwrap();
    assert_eq!(scene.previous_days().await, []);
    scene.remove(&saved).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_card_removal_waits_for_an_entry_being_saved_and_then_refuses(pool: PgPool) {
    let scene = Scene::new(pool).await;
    let entry = Entry::new(&scene.catalog.book, scene.catalog.card_entry()).unwrap();
    let mut saving = scene.pool.begin().await.unwrap();
    let batch = EntryBatch::new(&scene.actor).create([entry]);
    write_entries(&mut saving, &batch).await.unwrap();
    let commit = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        saving.commit().await.unwrap();
    };
    let (refused, ()) = tokio::join!(scene.remove(scene.card()), commit);
    assert!(matches!(refused, Err(UseCaseError::Refused(_))));
}

#[sqlx::test(migrations = false)]
async fn a_stale_record_a_foreign_one_and_a_removed_book_are_conflicts_that_write_nothing(
    pool: PgPool,
) {
    let scene = Scene::new(pool).await;
    let before = &scene.catalog.book.accounts[0];
    scene.update(before, TODAY, account("Nova")).await.unwrap();
    let foreign = BookRecord::restore(
        before.id(),
        Uuid::now_v7(),
        before.book_id(),
        before.data().clone(),
        2,
        false,
    );
    for record in [before, &foreign] {
        for refused in [
            scene
                .update(record, TODAY, account("Outra"))
                .await
                .map(|_| ()),
            scene.remove(record).await,
        ] {
            assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        }
    }
    sqlx::query("UPDATE finance.books SET deleted_at = now()")
        .execute(&scene.pool)
        .await
        .unwrap();
    let current = scene.stored().await.accounts[0].clone();
    for refused in [
        scene.create(account("Tardia")).await.map(|_| ()),
        scene
            .update(&current, TODAY, account("Tardia"))
            .await
            .map(|_| ()),
        scene.remove(&current).await,
    ] {
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
    }
    let stored = scene.stored().await;
    assert_eq!(stored.accounts.len(), 1);
    assert_eq!(stored.accounts[0].data().name, "Nova");
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&scene.pool)
        .await
        .unwrap();
    assert_eq!(events, 1);
}
