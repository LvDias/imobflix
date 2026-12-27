use rust_decimal::Decimal;
use shared_kernel::Actor;
use time::macros::{date, datetime};

use super::*;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{EntryData, PartnerData, ShareInput};
use crate::enterprise::value_objects::{EntryGroup, EntryOrigin, EntryStatus};
use crate::test_support::{Catalog, cents, insert_transfer, migrated, owner};

const NOW: OffsetDateTime = datetime!(2026-12-23 12:00 UTC);

fn deal() -> ClosedDeal {
    ClosedDeal {
        deal_id: Uuid::now_v7(),
        closing_id: Uuid::now_v7(),
        closed_on: date!(2026 - 12 - 22),
        sale_value: 35_000_000,
        fee: 910_000,
        fee_percentage: Decimal::new(26_000, 4),
    }
}

struct Stored {
    repository: PostgresCommissionRepository,
    actor: Actor,
    catalog: Catalog,
    commission: Commission,
}

async fn stored(pool: &PgPool) -> Stored {
    migrated(pool).await;
    let actor = owner(Uuid::now_v7());
    let catalog = Catalog::stored(pool, actor.workspace_id()).await;
    let repository = PostgresCommissionRepository::new(pool.clone());
    let commission = Commission::new(actor.workspace_id(), deal());
    repository.create(&commission).await.unwrap();
    Stored {
        repository,
        actor,
        catalog,
        commission,
    }
}

impl Stored {
    async fn save(
        &self,
        before: &Commission,
        after: &Commission,
        batch: &EntryBatch,
    ) -> Result<(), UseCaseError> {
        let change = CommissionChange {
            before,
            after,
            batch,
            action: None,
            event: None,
        };
        self.repository.save(&change).await
    }

    async fn confirm(&self) -> Commission {
        let book_id = self.catalog.book.book_id;
        let before = &self.commission;
        let after = before.confirmed(book_id, cents(910_000), NOW).unwrap();
        let data = EntryData {
            origin: EntryOrigin::Commission(before.record().id),
            ..self.catalog.entry(EntryGroup::Income)
        };
        let entry = Entry::new(&self.catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.actor).create([entry]);
        self.save(before, &after, &batch).await.unwrap();
        after
    }
}

#[sqlx::test(migrations = false)]
async fn a_commission_reads_back_as_written_only_in_its_workspace_and_book(pool: PgPool) {
    let stored = stored(&pool).await;
    let confirmed = stored.confirm().await;
    let entries = [stored.commission.record().id];
    let found = stored
        .repository
        .entries_of(stored.actor.workspace_id(), &entries)
        .await
        .unwrap();
    let issue = confirmed
        .reopened(
            &[{
                let data = EntryData {
                    transfer_id: Some(Uuid::now_v7()),
                    ..found[0].data().clone()
                };
                found[0].changed(&stored.catalog.book, 1, data).unwrap()
            }],
            NOW,
        )
        .unwrap();
    let nothing = EntryBatch::from_event(stored.actor.workspace_id());
    stored.save(&confirmed, &issue, &nothing).await.unwrap();

    let record = issue.record().clone();
    let book = stored.catalog.book.book_id;
    let repository = &stored.repository;
    for (workspace_id, books, by_id, listed) in [
        (record.workspace_id, vec![book], true, 1),
        (record.workspace_id, vec![Uuid::now_v7()], true, 0),
        (record.workspace_id, vec![], true, 0),
        (Uuid::now_v7(), vec![book], false, 0),
    ] {
        let expected = by_id.then(|| issue.clone());
        let found = repository.find(workspace_id, record.id).await.unwrap();
        assert!(found == expected);
        let closing = record.deal.closing_id;
        let found = repository.find_by_closing(workspace_id, closing).await;
        assert!(found.unwrap() == expected);
        let entries = repository.entries_of(workspace_id, &[record.id]).await;
        assert_eq!(entries.unwrap().len(), usize::from(by_id));
        let page = PageRequest::default();
        let found = repository
            .list(workspace_id, &books, &[CommissionStatus::Issue], page)
            .await
            .unwrap();
        assert_eq!(found.len(), listed);
        let counts = repository.counts(workspace_id, &books).await.unwrap();
        assert_eq!(counts.len(), listed);
        let deals = [record.deal.deal_id];
        let with_issue = repository.deals_with_issue(workspace_id, &books, &deals);
        assert_eq!(with_issue.await.unwrap().len(), listed);
    }
}

#[sqlx::test(migrations = false)]
async fn only_income_that_may_be_of_the_commission_is_read_and_only_of_its_book(pool: PgPool) {
    let stored = stored(&pool).await;
    let workspace_id = stored.actor.workspace_id();
    let catalog = &stored.catalog;
    let transfer_id = insert_transfer(&pool, workspace_id).await;
    let days = (date!(2026 - 10 - 01), date!(2026 - 12 - 30));
    let base = || EntryData {
        date: days.0,
        amount: cents(910_000),
        ..catalog.entry(EntryGroup::Income)
    };
    let entries = [
        base(),
        EntryData {
            date: days.1,
            status: EntryStatus::Settled,
            account_id: Some(catalog.account),
            ..base()
        },
        // The one removed below.
        base(),
        EntryData {
            date: date!(2026 - 09 - 30),
            ..base()
        },
        EntryData {
            date: date!(2026 - 12 - 31),
            ..base()
        },
        EntryData {
            amount: cents(909_999),
            ..base()
        },
        EntryData {
            status: EntryStatus::Cancelled,
            ..base()
        },
        EntryData {
            transfer_id: Some(transfer_id),
            ..base()
        },
        EntryData {
            origin: EntryOrigin::Commission(stored.commission.record().id),
            ..base()
        },
        EntryData {
            category_id: catalog.category(EntryGroup::Expense),
            ..base()
        },
    ]
    .map(|data| Entry::new(&catalog.book, data).unwrap());
    let batch = EntryBatch::new(&stored.actor).create(entries.clone());
    let mut conn = pool.acquire().await.unwrap();
    write_entries(&mut conn, &batch).await.unwrap();
    sqlx::query("UPDATE finance.entries SET deleted_at = now() WHERE id = $1")
        .bind(entries[2].id())
        .execute(&mut *conn)
        .await
        .unwrap();

    let book_id = catalog.book.book_id;
    let read = async |workspace_id, book_id| -> Vec<Uuid> {
        let found = stored
            .repository
            .income_like(workspace_id, book_id, &[1, 910_000], days);
        let mut ids: Vec<Uuid> = found.await.unwrap().iter().map(Entry::id).collect();
        ids.sort();
        ids
    };
    let mut expected = vec![entries[0].id(), entries[1].id()];
    expected.sort();
    assert_eq!(read(workspace_id, book_id).await, expected);
    assert!(read(workspace_id, Uuid::now_v7()).await.is_empty());
    assert!(read(Uuid::now_v7(), book_id).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_change_from_another_workspace_or_an_old_version_writes_nothing(pool: PgPool) {
    let stored = stored(&pool).await;
    let stranger = Commission::restore(CommissionRecord {
        workspace_id: Uuid::now_v7(),
        ..stored.commission.record().clone()
    });
    let nothing = EntryBatch::from_event(stranger.record().workspace_id);
    let after = stranger.discarded(NOW).unwrap();
    let refused = stored.save(&stranger, &after, &nothing).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));

    stored.confirm().await;
    let after = stored.commission.discarded(NOW).unwrap();
    let nothing = EntryBatch::from_event(stored.actor.workspace_id());
    let refused = stored.save(&stored.commission, &after, &nothing).await;
    assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
}

#[sqlx::test(migrations = false)]
async fn the_same_closing_of_another_workspace_is_another_commission(pool: PgPool) {
    let stored = stored(&pool).await;
    let deal = stored.commission.record().deal.clone();
    let other = Commission::new(Uuid::now_v7(), deal.clone());
    let reopening = DealReopening {
        workspace_id: other.record().workspace_id,
        deal_id: deal.deal_id,
        closing_id: deal.closing_id,
        reopened_at: NOW,
    };
    let repository = &stored.repository;
    assert!(repository.keep_early_reopening(&reopening).await.unwrap());
    assert!(!repository.keep_early_reopening(&reopening).await.unwrap());
    repository.create(&other).await.unwrap();
    let hidden = repository
        .find_by_closing(reopening.workspace_id, deal.closing_id)
        .await;
    assert!(hidden.unwrap().is_none());
    let kept = repository
        .find_by_closing(stored.actor.workspace_id(), deal.closing_id)
        .await;
    assert!(kept.unwrap() == Some(stored.commission.clone()));
}

#[sqlx::test(migrations = false)]
async fn a_partner_reads_back_with_one_live_share_and_the_database_keeps_the_limits(pool: PgPool) {
    let stored = stored(&pool).await;
    let confirmed = stored.confirm().await;
    let partner = |percentage: &str| {
        let data = PartnerData {
            name: "Corretora Inventada".into(),
            creci: "12345-F".into(),
            creci_state: "GO".into(),
            share: ShareInput::Percentage(percentage.into()),
        };
        Partner::new(data, cents(910_000)).unwrap()
    };
    let id = confirmed.record().id;
    let share = || {
        let data = EntryData {
            origin: EntryOrigin::CommissionShare(id),
            amount: partner("33.3333").share,
            ..stored.catalog.entry(EntryGroup::Expense)
        };
        Entry::new(&stored.catalog.book, data).unwrap()
    };
    let shared = confirmed.with_partner(partner("33.3333")).unwrap();
    let batch = EntryBatch::new(&stored.actor).create([share()]);
    stored.save(&confirmed, &shared, &batch).await.unwrap();
    let workspace_id = stored.actor.workspace_id();
    let found = stored.repository.find(workspace_id, id).await.unwrap();
    assert!(found.unwrap() == shared);
    let entries = stored.repository.entries_of(workspace_id, &[id]).await;
    assert_eq!(entries.unwrap().len(), 2);

    let changed = shared.with_partner(partner("50")).unwrap();
    let batch = EntryBatch::new(&stored.actor).create([share()]);
    assert!(stored.save(&shared, &changed, &batch).await.is_err());
    let found = stored.repository.find(workspace_id, id).await.unwrap();
    assert!(found.unwrap() == shared, "a second share saves nothing");

    for wrong in [
        "partner_share_cents = amount_cents + 1",
        "partner_share_cents = 0",
        "partner_percentage = 0",
        "partner_percentage = 100.0001",
        "partner_name = NULL",
        "partner_creci = NULL",
        "partner_creci_state = NULL",
        "partner_name = NULL, partner_creci = NULL, partner_creci_state = NULL, \
         partner_share_cents = NULL",
    ] {
        let update = format!("UPDATE finance.commissions SET {wrong}");
        let refused = sqlx::raw_sql(sqlx::AssertSqlSafe(update))
            .execute(&pool)
            .await;
        assert!(refused.is_err(), "{wrong}");
    }
}
