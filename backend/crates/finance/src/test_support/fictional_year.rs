use std::collections::HashMap;

use shared_kernel::Actor;
use sqlx::PgPool;
use time::Date;
use time::macros::{date, format_description};
use uuid::Uuid;

use super::{
    card, cents, entry_data, insert_book, insert_catalog, insert_invoice_payment, insert_transfer,
    migrated, owner,
};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{
    Account, AccountData, BillingCalendar, BillingDays, Book, BookCatalog, Card, Category,
    CategoryData, Entry, EntryData, EntryRecord, Installment, Subcategory, SubcategoryData,
};
use crate::enterprise::value_objects::{
    BookKind, EntryGroup, EntryOrigin, EntryStatus, PaymentMethod, Risk,
};
use crate::infra::database::PostgresEntryRepository;

pub const TODAY: Date = date!(2026 - 01 - 15);
pub const OPENING_BALANCES: [(BookKind, i64); 2] =
    [(BookKind::Business, 250_000), (BookKind::Personal, -35_000)];

const ENTRIES: &str = include_str!("../../../../../docs/product/phase-3-year/entries.csv");
const README: &str = include_str!("../../../../../docs/product/phase-3-year/README.md");
const HEADER: &str = "id,book,date,description,group,category,subcategory,payment_method,card,amount_cents,status,link";

pub struct FictionalYear {
    pub owner: Actor,
    pub business: YearBook,
    pub personal: YearBook,
    ids: HashMap<&'static str, Uuid>,
    payments: HashMap<&'static str, Uuid>,
}

pub struct YearBook {
    pub book: Book,
    pub catalog: BookCatalog,
}

impl YearBook {
    pub fn category(&self, name: &str) -> Uuid {
        let mut categories = self.catalog.categories.iter();
        categories
            .find(|category| category.data().name == name)
            .unwrap()
            .id()
    }

    pub fn card(&self) -> Uuid {
        self.catalog.cards[0].id()
    }
}

impl FictionalYear {
    pub async fn load(pool: &PgPool) -> Self {
        migrated(pool).await;
        let owner = owner(Uuid::now_v7());
        let mut year = Self {
            business: year_book(pool, &owner, BookKind::Business).await,
            personal: year_book(pool, &owner, BookKind::Personal).await,
            ids: HashMap::new(),
            payments: HashMap::new(),
            owner,
        };
        let mut links = HashMap::new();
        let mut payments = HashMap::new();
        for row in rows().iter().filter(|row| row.is_paid_on_card()) {
            let catalog = &year.book(row.book).catalog;
            let card = &catalog.cards[0];
            let days = BillingDays {
                closing: card.data().closing_day,
                due: card.data().due_day,
            };
            let closing_on = BillingCalendar::new(days, [])
                .invoice_of(row.date)
                .closing_on;
            let id = match payments.get(&(row.card, closing_on)) {
                Some(id) => *id,
                None => {
                    let account = catalog.accounts[0].id();
                    insert_invoice_payment(pool, card, account, closing_on).await
                }
            };
            payments.insert((row.card, closing_on), id);
            year.payments.insert(row.id, id);
        }
        for row in rows().iter().filter(|row| row.is_transferred()) {
            if !links.contains_key(row.link) {
                let id = insert_transfer(pool, year.owner.workspace_id()).await;
                links.insert(row.link, id);
            }
        }
        let entries: Vec<Entry> = rows()
            .iter()
            .map(|row| {
                let link = *links.entry(row.link).or_insert_with(Uuid::now_v7);
                let payment = year.payments.get(row.id).copied();
                let entry = row.entry(&year.book(row.book).catalog, link, payment);
                year.ids.insert(row.id, entry.id());
                entry
            })
            .collect();
        PostgresEntryRepository::new(pool.clone())
            .save(&EntryBatch::new(&year.owner).create(entries))
            .await
            .unwrap();
        year
    }

    pub fn book(&self, kind: BookKind) -> &YearBook {
        match kind {
            BookKind::Business => &self.business,
            BookKind::Personal => &self.personal,
        }
    }

    pub fn entry_id(&self, id: &str) -> Uuid {
        self.ids[id]
    }
}

pub struct Row {
    pub id: &'static str,
    pub book: BookKind,
    pub date: Date,
    pub description: &'static str,
    pub group: EntryGroup,
    pub category: &'static str,
    pub subcategory: &'static str,
    pub payment_method: PaymentMethod,
    pub card: &'static str,
    pub amount_cents: i64,
    pub status: EntryStatus,
    pub link: &'static str,
}

pub fn rows() -> Vec<Row> {
    let mut lines = ENTRIES.lines();
    assert_eq!(lines.next(), Some(HEADER));
    lines
        .map(|line| {
            let columns: Vec<&str> = line.split(',').collect();
            let [
                id,
                book,
                date,
                description,
                group,
                category,
                subcategory,
                payment_method,
                card,
                amount,
                status,
                link,
            ] = columns[..]
            else {
                panic!("{line}");
            };
            Row {
                id,
                book: BookKind::parse(book).unwrap(),
                date: Date::parse(date, format_description!("[year]-[month]-[day]")).unwrap(),
                description,
                group: EntryGroup::parse(group).unwrap(),
                category,
                subcategory,
                payment_method: PaymentMethod::parse(payment_method).unwrap(),
                card,
                amount_cents: amount.parse().unwrap(),
                status: EntryStatus::parse(status).unwrap(),
                link,
            }
        })
        .collect()
}

impl Row {
    pub fn is_paid_on_card(&self) -> bool {
        !self.card.is_empty() && self.status == EntryStatus::Settled
    }

    pub fn is_transferred(&self) -> bool {
        self.link.starts_with("transfer-") || self.link.starts_with("owner-paid-")
    }

    fn entry(&self, catalog: &BookCatalog, link: Uuid, invoice_payment_id: Option<Uuid>) -> Entry {
        let category = catalog
            .categories
            .iter()
            .find(|category| category.data().name == self.category)
            .unwrap();
        let subcategory_id = catalog
            .subcategories
            .iter()
            .find(|subcategory| subcategory.data().name == self.subcategory)
            .map(Subcategory::id);
        let card_id = catalog
            .cards
            .iter()
            .find(|card| card.data().name == self.card)
            .map(Card::id);
        assert_eq!(subcategory_id.is_none(), self.subcategory.is_empty());
        assert_eq!(card_id.is_none(), self.card.is_empty());
        let transferred = self.is_transferred();
        let data = EntryData {
            date: self.date,
            description: self.description.into(),
            subcategory_id,
            payment_method: self.payment_method,
            card_id,
            amount: cents(self.amount_cents),
            status: self.status,
            origin: if transferred {
                EntryOrigin::Transfer
            } else {
                EntryOrigin::Manual
            },
            transfer_id: transferred.then_some(link),
            invoice_payment_id,
            ..entry_data(category.id())
        };
        let entry = Entry::new(catalog, data).unwrap();
        assert_eq!(entry.group(), self.group, "{}", self.id);
        let installment = self.link.starts_with("installments-").then(|| {
            let (_, part) = self.description.rsplit_once(" (").unwrap();
            let (number, count) = part.trim_end_matches(')').split_once('/').unwrap();
            Installment {
                series_id: link,
                number: number.parse().unwrap(),
                count: count.parse().unwrap(),
            }
        });
        Entry::restore(EntryRecord {
            id: entry.id(),
            workspace_id: entry.workspace_id(),
            book_id: entry.book_id(),
            group: entry.group(),
            installment,
            version: entry.version(),
            data: entry.data().clone(),
        })
    }
}

async fn year_book(pool: &PgPool, owner: &Actor, kind: BookKind) -> YearBook {
    let (name, card) = match kind {
        BookKind::Business => ("Empresa", card("Cartão PJ", 1_000_000, 25, 5)),
        BookKind::Personal => ("Pessoal", card("Cartão PF", 300_000, 31, 10)),
    };
    let workspace_id = owner.workspace_id();
    let book = insert_book(pool, workspace_id, name, kind).await;
    let account = AccountData {
        name: "Conta".into(),
        bank: None,
        last_digits: None,
    };
    let mut catalog = BookCatalog {
        workspace_id,
        book_id: book.id(),
        categories: Vec::new(),
        subcategories: Vec::new(),
        accounts: vec![Account::new(workspace_id, book.id(), account).unwrap()],
        cards: vec![Card::new(workspace_id, book.id(), card).unwrap()],
    };
    for row in rows().iter().filter(|row| row.book == kind) {
        let known = catalog
            .categories
            .iter()
            .find(|category| category.data().name == row.category)
            .map(Category::id);
        let category_id = known.unwrap_or_else(|| {
            let data = CategoryData {
                name: row.category.into(),
                group: row.group,
                risk: match row.category {
                    "Alto risco" => Some(Risk::High),
                    "Médio risco" => Some(Risk::Medium),
                    "Baixo risco" => Some(Risk::Low),
                    _ => None,
                },
                external_reference: None,
            };
            let category = Category::new(workspace_id, book.id(), data).unwrap();
            let id = category.id();
            catalog.categories.push(category);
            id
        });
        let is_new = !row.subcategory.is_empty()
            && !catalog
                .subcategories
                .iter()
                .any(|subcategory| subcategory.data().name == row.subcategory);
        if is_new {
            let data = SubcategoryData {
                category_id: Some(category_id),
                name: row.subcategory.into(),
            };
            let subcategory = Subcategory::new(workspace_id, book.id(), data).unwrap();
            catalog.subcategories.push(subcategory);
        }
    }
    insert_catalog(pool, &catalog).await.unwrap();
    YearBook { book, catalog }
}

pub fn expected_table(section: &str, position: usize) -> Vec<Vec<&'static str>> {
    let lines = README
        .lines()
        .skip_while(|line| line.strip_prefix("## ") != Some(section))
        .skip(1)
        .take_while(|line| !line.starts_with("## "));
    let mut tables: Vec<Vec<Vec<&str>>> = vec![Vec::new()];
    for line in lines {
        if let Some(row) = line
            .strip_prefix("| ")
            .and_then(|row| row.strip_suffix(" |"))
        {
            let cells = row.split(" | ").map(str::trim).collect();
            tables.last_mut().unwrap().push(cells);
        } else if !line.starts_with('|') && !tables.last().unwrap().is_empty() {
            tables.push(Vec::new());
        }
    }
    let table = tables.into_iter().nth(position).unwrap_or_default();
    assert!(table.len() > 1, "{section} {position}");
    table.into_iter().skip(1).collect()
}

pub fn reais(value: &str) -> i64 {
    let (whole, fraction) = value.split_once(',').unwrap();
    assert_eq!(fraction.len(), 2, "{value}");
    format!("{}{fraction}", whole.replace('.', ""))
        .parse()
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUPS: [EntryGroup; 5] = [
        EntryGroup::Income,
        EntryGroup::Expense,
        EntryGroup::Investment,
        EntryGroup::Contribution,
        EntryGroup::Withdrawal,
    ];

    async fn months(pool: &PgPool, book: &Book, statuses: &[&str]) -> Vec<Vec<i64>> {
        let mut accumulated = OPENING_BALANCES
            .into_iter()
            .find(|(kind, _)| *kind == book.kind())
            .unwrap()
            .1;
        let mut table = Vec::new();
        let mut year = vec![0; 7];
        for month in 1..=12 {
            let mut line = Vec::new();
            for group in GROUPS {
                let sum: i64 = sqlx::query_scalar(
                    "SELECT coalesce(sum(amount_cents), 0)::bigint FROM finance.entries \
                     WHERE book_id = $1 AND entry_group = $2 AND status = ANY ($3) \
                     AND extract(year FROM entry_date) = 2025 \
                     AND extract(month FROM entry_date) = $4",
                )
                .bind(book.id())
                .bind(group.as_str())
                .bind(statuses)
                .bind(month)
                .fetch_one(pool)
                .await
                .unwrap();
                line.push(sum);
            }
            let result = line[0] - line[1];
            let balance = result - line[2] + line[3] - line[4];
            accumulated += balance;
            line.extend([result, balance]);
            for (total, value) in year.iter_mut().zip(&line) {
                *total += value;
            }
            line.push(accumulated);
            table.push(line);
        }
        year.push(accumulated);
        table.push(year);
        table
    }

    fn numbers(cells: &[&str]) -> Vec<i64> {
        cells.iter().map(|cell| reais(cell)).collect()
    }

    #[sqlx::test(migrations = false)]
    async fn the_loaded_year_matches_the_hand_calculated_tables(pool: PgPool) {
        let year = FictionalYear::load(&pool).await;
        let section = "Rules 1 to 6: every entry that is not cancelled";
        let mut settled_expected = Vec::new();
        for (position, kind) in [BookKind::Business, BookKind::Personal]
            .into_iter()
            .enumerate()
        {
            let expected: Vec<Vec<i64>> = expected_table(section, position)
                .iter()
                .map(|row| numbers(&row[1..]))
                .collect();
            let book = &year.book(kind).book;
            let counted = months(&pool, book, &["settled", "pending"]).await;
            assert_eq!(counted, expected, "{kind:?}");
            settled_expected.push(expected);
        }
        for row in expected_table("The settled part", 0) {
            let index = usize::from(row[0] == "PF");
            let month: usize = row[1].parse().unwrap_or(13);
            settled_expected[index][month - 1] = numbers(&row[2..]);
        }
        for (expected, kind) in settled_expected
            .iter()
            .zip([BookKind::Business, BookKind::Personal])
        {
            let settled = months(&pool, &year.book(kind).book, &["settled"]).await;
            assert_eq!(&settled, expected, "{kind:?}");
        }

        for row in expected_table("By category, year, not cancelled", 0) {
            let kind = if row[0] == "PJ" {
                BookKind::Business
            } else {
                BookKind::Personal
            };
            let sum: i64 = sqlx::query_scalar(
                "SELECT sum(amount_cents)::bigint FROM finance.entries \
                 WHERE category_id = $1 AND status <> 'cancelled'",
            )
            .bind(year.book(kind).category(row[2]))
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(sum, reais(row[3]), "{row:?}");
        }
    }

    #[sqlx::test(migrations = false)]
    async fn the_loader_keeps_links_cards_and_installments(pool: PgPool) {
        let year = FictionalYear::load(&pool).await;
        let repository = PostgresEntryRepository::new(pool.clone());
        let find = async |book: &YearBook, id: &str| {
            let ids = [year.entry_id(id)];
            let workspace_id = year.owner.workspace_id();
            let found = repository.find(workspace_id, book.book.id(), &ids).await;
            found.unwrap().pop().unwrap()
        };
        let sent = find(&year.business, "PJ-001").await;
        let received: Vec<Uuid> = sqlx::query_scalar(
            "SELECT book_id FROM finance.entries WHERE transfer_id = $1 AND id <> $2",
        )
        .bind(sent.data().transfer_id)
        .bind(sent.id())
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(received, [year.personal.book.id()]);

        let part = find(&year.business, "PJ-068").await.installment().unwrap();
        assert_eq!((part.number, part.count), (2, 3));
        let used: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT card_id, sum(amount_cents)::bigint FROM finance.entries \
             WHERE card_id IS NOT NULL AND status = 'pending' GROUP BY card_id ORDER BY 2",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        let expected = [
            (year.personal.card(), 91_019),
            (year.business.card(), 288_715),
        ];
        assert_eq!(used, expected);
        let counts: (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE book_id = $1), count(*) FILTER (WHERE book_id = $2) \
             FROM finance.entries",
        )
        .bind(year.business.book.id())
        .bind(year.personal.book.id())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(counts, (77, 58));
    }
}
