use std::sync::Arc;

use shared_kernel::Actor;
use time::Date;
use time::macros::date;

use super::*;
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::{EntryRepository, EntrySearch};
use crate::enterprise::entities::{EntryData, InstallmentPart};
use crate::enterprise::value_objects::{BookKind, EntryOrigin, Month};
use crate::infra::database::PostgresEntryRepository;
use crate::test_support::fictional_year::{FictionalYear, expected_table, reais};
use crate::test_support::{Catalog, cents, insert_catalog, insert_transfer, migrated, owner};

struct Scene {
    list: PostgresEntryListRepository,
    entries: Arc<PostgresEntryRepository>,
    catalog: Catalog,
    actor: Actor,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let actor = owner(Uuid::now_v7());
        Self {
            list: PostgresEntryListRepository::new(pool.clone()),
            entries: Arc::new(PostgresEntryRepository::new(pool.clone())),
            catalog: Catalog::stored(pool, actor.workspace_id()).await,
            actor,
        }
    }

    async fn store(&self, catalog: &Catalog, data: EntryData) -> Entry {
        let entry = Entry::new(&catalog.book, data).unwrap();
        let batch = EntryBatch::new(&self.actor).create([entry.clone()]);
        self.entries.save(&batch).await.unwrap();
        entry
    }

    async fn ids(&self, filter: &EntryFilter) -> Vec<Uuid> {
        let book = &self.catalog.book;
        let page = PageRequest::default();
        let list = self
            .list
            .list(book.workspace_id, book.book_id, filter, page);
        let found = list.await.unwrap();
        assert_eq!(found.total, found.entries.len() as u64);
        found.entries.iter().map(Entry::id).collect()
    }
}

fn everything() -> EntryFilter {
    EntryFilter {
        first_day: date!(1900 - 01 - 01),
        last_day: date!(2199 - 12 - 31),
        groups: vec![],
        statuses: vec![],
        category_id: None,
        subcategory_id: None,
        payment_method: None,
        account_id: None,
        card_id: None,
        commission_id: None,
        awaited_in: None,
        search: None,
    }
}

fn search(text: &str, visible_books: &[Uuid]) -> EntryFilter {
    EntryFilter {
        search: Some(EntrySearch {
            text: text.into(),
            visible_books: visible_books.to_vec(),
        }),
        ..everything()
    }
}

#[sqlx::test(migrations = false)]
async fn each_filter_finds_only_what_it_says(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let catalog = &scene.catalog;
    let commission_id = Uuid::now_v7();
    let plain = scene
        .store(catalog, catalog.entry(EntryGroup::Income))
        .await;
    let full = EntryData {
        date: date!(2026 - 02 - 01),
        subcategory_id: Some(catalog.subcategory),
        account_id: Some(catalog.account),
        payment_method: PaymentMethod::Boleto,
        status: EntryStatus::Settled,
        ..catalog.entry(EntryGroup::Redemption)
    };
    let full = scene.store(catalog, full).await;
    let card = EntryData {
        status: EntryStatus::Cancelled,
        ..catalog.card_entry()
    };
    let card = scene.store(catalog, card).await;
    let commission = EntryData {
        date: date!(2025 - 12 - 31),
        origin: EntryOrigin::Commission(commission_id),
        ..catalog.entry(EntryGroup::Income)
    };
    let commission = scene.store(catalog, commission).await;
    let charge = EntryData {
        origin: EntryOrigin::Charge(commission_id),
        ..catalog.entry(EntryGroup::Expense)
    };
    let charge = scene.store(catalog, charge).await;

    for (name, filter, expected) in [
        (
            "nothing",
            everything(),
            vec![&full, &charge, &card, &plain, &commission],
        ),
        (
            "period",
            EntryFilter {
                first_day: date!(2025 - 12 - 31),
                last_day: date!(2026 - 01 - 15),
                ..everything()
            },
            vec![&charge, &card, &plain, &commission],
        ),
        (
            "several groups",
            EntryFilter {
                groups: vec![EntryGroup::Redemption, EntryGroup::Expense],
                ..everything()
            },
            vec![&full, &charge, &card],
        ),
        (
            "counted",
            EntryFilter {
                statuses: vec![EntryStatus::Settled, EntryStatus::Pending],
                ..everything()
            },
            vec![&full, &charge, &plain, &commission],
        ),
        (
            "category",
            EntryFilter {
                category_id: Some(catalog.category(EntryGroup::Income)),
                ..everything()
            },
            vec![&plain, &commission],
        ),
        (
            "subcategory",
            EntryFilter {
                subcategory_id: Some(catalog.subcategory),
                ..everything()
            },
            vec![&full],
        ),
        (
            "payment method",
            EntryFilter {
                payment_method: Some(PaymentMethod::Boleto),
                ..everything()
            },
            vec![&full],
        ),
        (
            "account",
            EntryFilter {
                account_id: Some(catalog.account),
                ..everything()
            },
            vec![&full],
        ),
        (
            "card",
            EntryFilter {
                card_id: Some(catalog.card),
                ..everything()
            },
            vec![&card],
        ),
        (
            "commission",
            EntryFilter {
                commission_id: Some(commission_id),
                ..everything()
            },
            vec![&commission],
        ),
    ] {
        let expected: Vec<Uuid> = expected.into_iter().map(Entry::id).collect();
        assert_eq!(scene.ids(&filter).await, expected, "{name}");
    }

    let batch = EntryBatch::new(&scene.actor).remove(plain.clone());
    scene.entries.save(&batch).await.unwrap();
    assert!(!scene.ids(&everything()).await.contains(&plain.id()));
}

#[sqlx::test(migrations = false)]
async fn what_a_line_of_an_account_may_be_is_the_same_in_the_list_and_in_the_rule(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let catalog = &scene.catalog;
    let awaited = EntryData {
        origin: EntryOrigin::Commission(Uuid::now_v7()),
        status: EntryStatus::Pending,
        ..catalog.entry(EntryGroup::Income)
    };
    let transfer_id = insert_transfer(&pool, catalog.book.workspace_id).await;
    let mut stored = Vec::new();
    for data in [
        awaited.clone(),
        EntryData {
            account_id: Some(catalog.account),
            ..awaited.clone()
        },
        EntryData {
            category_id: catalog.category(EntryGroup::Contribution),
            ..awaited.clone()
        },
        EntryData {
            category_id: catalog.category(EntryGroup::Expense),
            ..awaited.clone()
        },
        EntryData {
            transfer_id: Some(transfer_id),
            ..awaited.clone()
        },
        EntryData {
            status: EntryStatus::Settled,
            ..awaited.clone()
        },
        EntryData {
            status: EntryStatus::Cancelled,
            ..awaited.clone()
        },
        EntryData {
            origin: EntryOrigin::Manual,
            ..awaited
        },
    ] {
        stored.push(scene.store(catalog, data).await);
    }
    for (account_id, expected) in [(catalog.account, 3), (Uuid::now_v7(), 2)] {
        let filter = EntryFilter {
            awaited_in: Some(account_id),
            ..everything()
        };
        let mut found = scene.ids(&filter).await;
        found.sort();
        let mut by_the_rule: Vec<Uuid> = stored
            .iter()
            .filter(|entry| entry.is_awaited_in(account_id))
            .map(Entry::id)
            .collect();
        by_the_rule.sort();
        assert_eq!(found, by_the_rule);
        assert_eq!(found.len(), expected);
    }
}

#[sqlx::test(migrations = false)]
async fn the_search_reads_description_and_note_without_accents_case_or_wildcards(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let catalog = &scene.catalog;
    let described = EntryData {
        description: "Comissão  da CASA 100%".into(),
        ..catalog.entry(EntryGroup::Income)
    };
    let described = scene.store(catalog, described).await.id();
    let noted = EntryData {
        description: "Venda".into(),
        note: Some("Casa de praia\nno litoral".into()),
        ..catalog.entry(EntryGroup::Income)
    };
    let noted = scene.store(catalog, noted).await.id();
    let books = [catalog.book.book_id];
    for (text, expected) in [
        ("comissao da casa", vec![described]),
        ("CASA", vec![noted, described]),
        ("praia no", vec![noted]),
        ("0%", vec![described]),
        ("%", vec![described]),
        ("c_sa", vec![]),
        ("\u{301}", vec![]),
        ("venda casa", vec![]),
    ] {
        assert_eq!(scene.ids(&search(text, &books)).await, expected, "{text}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_transfer_shows_its_text_only_to_who_opens_every_book_of_it(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let workspace_id = scene.actor.workspace_id();
    let other =
        crate::test_support::insert_book(&pool, workspace_id, "Pessoal", BookKind::Personal);
    let other = Catalog::for_book(workspace_id, other.await.id());
    insert_catalog(&pool, &other.book).await.unwrap();
    let transfer_id = insert_transfer(&pool, workspace_id).await;
    let side = |catalog: &Catalog| EntryData {
        origin: EntryOrigin::Transfer,
        transfer_id: Some(transfer_id),
        ..catalog.entry(EntryGroup::Expense)
    };
    let sent = scene.store(&scene.catalog, side(&scene.catalog)).await;
    scene.store(&other, side(&other)).await;
    let [here, there] = [scene.catalog.book.book_id, other.book.book_id];
    for (books, expected) in [(vec![here, there], vec![sent.id()]), (vec![here], vec![])] {
        assert_eq!(scene.ids(&search("lançamento", &books)).await, expected);
        let hidden = scene
            .list
            .transfers_with_hidden_side(workspace_id, &books, &[transfer_id])
            .await
            .unwrap();
        assert_eq!(hidden.is_empty(), !expected.is_empty());
    }
    let elsewhere = scene
        .list
        .transfers_with_hidden_side(Uuid::now_v7(), &[here], &[transfer_id])
        .await
        .unwrap();
    assert_eq!(elsewhere, Vec::<Uuid>::new());
}

#[sqlx::test(migrations = false)]
async fn another_workspace_or_book_lists_nothing_and_reaches_no_installment(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let book = &scene.catalog.book;
    let parts = InstallmentPart::split(date!(2026 - 01 - 31), cents(900), 3).unwrap();
    let data = scene.catalog.entry(EntryGroup::Income);
    let entries = Entry::installments(book, data, &parts).unwrap();
    let batch = EntryBatch::new(&scene.actor).create(entries.clone());
    scene.entries.save(&batch).await.unwrap();
    let second = entries[1].installment().unwrap();
    for (workspace_id, book_id, expected) in [
        (book.workspace_id, book.book_id, &entries[1..]),
        (Uuid::now_v7(), book.book_id, &[]),
        (book.workspace_id, Uuid::now_v7(), &[]),
    ] {
        let found = scene
            .list
            .installments_from(workspace_id, book_id, second)
            .await
            .unwrap();
        assert_eq!(found, expected);
        let page = PageRequest::default();
        let filter = everything();
        let list = scene.list.list(workspace_id, book_id, &filter, page);
        let listed = list.await.unwrap();
        assert_eq!(listed.total == 0, expected.is_empty());
        assert_eq!(listed.counted_totals.is_empty(), expected.is_empty());
    }
    let batch = EntryBatch::new(&scene.actor).remove(entries[2].clone());
    scene.entries.save(&batch).await.unwrap();
    let left = scene
        .list
        .installments_from(book.workspace_id, book.book_id, second)
        .await
        .unwrap();
    assert_eq!(left, entries[1..2]);
}

#[sqlx::test(migrations = false)]
async fn pages_never_repeat_and_the_totals_are_those_of_the_fictional_year(pool: PgPool) {
    let year = FictionalYear::load(&pool).await;
    let list = PostgresEntryListRepository::new(pool.clone());
    let workspace_id = year.owner.workspace_id();
    let groups = [
        EntryGroup::Income,
        EntryGroup::Expense,
        EntryGroup::Investment,
        EntryGroup::Contribution,
        EntryGroup::Withdrawal,
    ];
    for (position, kind) in [BookKind::Business, BookKind::Personal]
        .into_iter()
        .enumerate()
    {
        let book_id = year.book(kind).book.id();
        let table = expected_table("Rules 1 to 6: every entry that is not cancelled", position);
        for (row, number) in table.iter().zip(1..) {
            let (first, last) = if number == 13 {
                (1, 12)
            } else {
                (number, number)
            };
            let filter = EntryFilter {
                first_day: Month::new(2025, first).unwrap().first_day(),
                last_day: Month::new(2025, last).unwrap().last_day(),
                ..everything()
            };
            let page = PageRequest::new(None, Some(1)).unwrap();
            let found = list
                .list(workspace_id, book_id, &filter, page)
                .await
                .unwrap();
            for (group, expected) in groups.iter().zip(&row[1..]) {
                let mut totals = found.counted_totals.iter();
                let total = totals
                    .find(|(found, _)| found == group)
                    .map_or(0, |(_, cents)| *cents);
                assert_eq!(total, reais(expected), "{kind:?} {number} {group:?}");
            }
        }
    }

    let mut seen: Vec<(Date, Uuid)> = Vec::new();
    for page in 1..=8 {
        let page = PageRequest::new(Some(page), Some(10)).unwrap();
        let book_id = year.business.book.id();
        let found = list
            .list(workspace_id, book_id, &everything(), page)
            .await
            .unwrap();
        assert_eq!(found.total, 77);
        seen.extend(
            found
                .entries
                .iter()
                .map(|entry| (entry.data().date, entry.id())),
        );
    }
    assert_eq!(seen.len(), 77);
    assert!(seen.windows(2).all(|pair| pair[0] > pair[1]));
}
