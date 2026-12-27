pub mod fictional_year;

use shared_kernel::{Actor, Channel};
use sqlx::PgPool;
use time::Date;
use time::macros::date;
use uuid::Uuid;

use crate::application::ports::FinanceMember;
use crate::enterprise::entities::{
    Account, AccountData, AssetData, Book, BookCatalog, Card, CardData, CardDebtData, Category,
    CategoryData, ChargeData, EntryData, LoanData, Subcategory, SubcategoryData,
};
use crate::enterprise::value_objects::{
    Amount, AssetKind, BillingDay, BookKind, ChargeSchedule, EntryGroup, EntryOrigin, EntryStatus,
    Frequency, LastDigits, MonthlyRate, PaymentMethod, Risk,
};

pub async fn migrated(pool: &PgPool) {
    shared_kernel::migrate(pool).await.unwrap();
    crate::migrate(pool).await.unwrap();
}

pub fn actor(workspace_id: Uuid, permissions: &[&str]) -> Actor {
    let permissions = permissions.iter().map(ToString::to_string).collect();
    Actor::new(Uuid::now_v7(), workspace_id, permissions, Channel::Web)
}

pub fn owner(workspace_id: Uuid) -> Actor {
    actor(workspace_id, &["finance:access", "finance:manage"])
}

pub fn member(user_id: Uuid) -> FinanceMember {
    FinanceMember {
        id: Uuid::now_v7(),
        user_id,
        name: "Pessoa Inventada".into(),
        is_owner: false,
        is_person_removed: false,
    }
}

pub fn cents(cents: i64) -> Amount {
    Amount::new("amount", cents).unwrap()
}

pub struct Catalog {
    pub book: BookCatalog,
    pub subcategory: Uuid,
    pub account: Uuid,
    pub card: Uuid,
}

impl Catalog {
    pub fn new() -> Self {
        Self::for_book(Uuid::now_v7(), Uuid::now_v7())
    }

    pub fn for_book(workspace_id: Uuid, book_id: Uuid) -> Self {
        let categories = EntryGroup::ALL
            .iter()
            .map(|group| {
                let data = CategoryData {
                    name: format!("Categoria {}", group.as_str()),
                    group: *group,
                    risk: group.has_risk().then_some(Risk::Low),
                    external_reference: None,
                };
                Category::new(workspace_id, book_id, data).unwrap()
            })
            .collect();
        let data = SubcategoryData {
            category_id: None,
            name: "Subcategoria".into(),
        };
        let subcategory = Subcategory::new(workspace_id, book_id, data).unwrap();
        let data = AccountData {
            name: "Conta".into(),
            bank: Some("Banco Exemplo".into()),
            last_digits: Some(LastDigits::parse("0042").unwrap()),
        };
        let account = Account::new(workspace_id, book_id, data).unwrap();
        let card = Card::new(workspace_id, book_id, card("Cartão", 1_000_000, 25, 5)).unwrap();
        Self {
            subcategory: subcategory.id(),
            account: account.id(),
            card: card.id(),
            book: BookCatalog {
                workspace_id,
                book_id,
                categories,
                subcategories: vec![subcategory],
                accounts: vec![account],
                cards: vec![card],
            },
        }
    }

    pub async fn stored(pool: &PgPool, workspace_id: Uuid) -> Self {
        let book = insert_book(pool, workspace_id, "Empresa", BookKind::Business).await;
        let catalog = Self::for_book(workspace_id, book.id());
        insert_catalog(pool, &catalog.book).await.unwrap();
        catalog
    }

    pub fn category(&self, group: EntryGroup) -> Uuid {
        self.book
            .categories
            .iter()
            .find(|category| category.data().group == group)
            .unwrap()
            .id()
    }

    pub fn entry(&self, group: EntryGroup) -> EntryData {
        entry_data(self.category(group))
    }

    pub fn card_entry(&self) -> EntryData {
        EntryData {
            payment_method: PaymentMethod::CreditCard,
            card_id: Some(self.card),
            ..self.entry(EntryGroup::Expense)
        }
    }
}

pub fn card(name: &str, limit: i64, closing_day: i64, due_day: i64) -> CardData {
    CardData {
        name: name.into(),
        limit: cents(limit),
        closing_day: BillingDay::new("closing_day", closing_day).unwrap(),
        due_day: BillingDay::new("due_day", due_day).unwrap(),
        last_digits: None,
        external_reference: None,
    }
}

pub fn monthly(due_day: i64, notice_day: i64) -> ChargeSchedule {
    ChargeSchedule::new(
        Frequency::Monthly,
        None,
        BillingDay::new("due_day", due_day).unwrap(),
        BillingDay::new("notice_day", notice_day).unwrap(),
    )
    .unwrap()
}

pub fn charge_data(catalog: &Catalog) -> ChargeData {
    ChargeData {
        name: "Cobrança inventada".into(),
        payment_method: PaymentMethod::Boleto,
        card_id: None,
        amount: cents(15_000),
        schedule: monthly(10, 5),
        category_id: catalog.category(EntryGroup::Expense),
        subcategory_id: None,
        responsible_id: Uuid::now_v7(),
        is_active: true,
        notify: true,
        starts_on: date!(2026 - 01 - 15),
        paid_until: None,
        ended_on: None,
        external_reference: None,
        enters_on_due: false,
        enters_from: None,
    }
}

pub fn card_debt_data() -> CardDebtData {
    CardDebtData {
        name: "Dívida inventada".into(),
        balance: cents(320_000),
        monthly_rate: MonthlyRate::parse("monthly_rate", "12.5").unwrap(),
        monthly_payment: cents(60_000),
        card_id: None,
        external_reference: None,
    }
}

pub fn loan_data() -> LoanData {
    LoanData {
        name: "Carro".into(),
        installment: cents(125_000),
        total_installments: 48,
        paid_installments: 30,
        next_due_on: date!(2026 - 02 - 10),
        due_day: Some(BillingDay::new("due_day", 10).unwrap()),
        monthly_rate: Some(MonthlyRate::parse("monthly_rate", "1.5").unwrap()),
        external_reference: None,
    }
}

pub fn asset_data(value: i64) -> AssetData {
    AssetData {
        name: "Bem inventado".into(),
        kind: AssetKind::Equipment,
        value: cents(value),
        valued_on: date!(2026 - 01 - 10),
        note: None,
        external_reference: None,
    }
}

pub fn entry_data(category_id: Uuid) -> EntryData {
    EntryData {
        date: date!(2026 - 01 - 15),
        description: "Lançamento".into(),
        category_id,
        subcategory_id: None,
        payment_method: PaymentMethod::Pix,
        account_id: None,
        card_id: None,
        amount: cents(10_000),
        status: EntryStatus::Pending,
        frequency: Frequency::Once,
        note: None,
        external_reference: None,
        origin: EntryOrigin::Manual,
        transfer_id: None,
        invoice_payment_id: None,
    }
}

pub async fn insert_book(pool: &PgPool, workspace_id: Uuid, name: &str, kind: BookKind) -> Book {
    let book = Book::new(workspace_id, name, kind).unwrap();
    sqlx::query(
        "INSERT INTO finance.books (id, workspace_id, name, kind, version) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(book.id())
    .bind(workspace_id)
    .bind(book.name())
    .bind(kind.as_str())
    .bind(book.version())
    .execute(pool)
    .await
    .unwrap();
    book
}

pub async fn grant(pool: &PgPool, book: &Book, member_id: Uuid) {
    sqlx::query(
        "INSERT INTO finance.book_access (workspace_id, book_id, member_id) VALUES ($1, $2, $3)",
    )
    .bind(book.workspace_id())
    .bind(book.id())
    .bind(member_id)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn insert_invoice_payment(
    pool: &PgPool,
    card: &Card,
    account_id: Uuid,
    closing_on: Date,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.invoice_payments \
         (id, workspace_id, book_id, card_id, closing_on, paid_on, account_id) \
         VALUES ($1, $2, $3, $4, $5, $5, $6)",
    )
    .bind(id)
    .bind(card.workspace_id())
    .bind(card.book_id())
    .bind(card.id())
    .bind(closing_on)
    .bind(account_id)
    .execute(pool)
    .await
    .unwrap();
    id
}

pub async fn insert_transfer(pool: &PgPool, workspace_id: Uuid) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO finance.transfers (id, workspace_id) VALUES ($1, $2)")
        .bind(id)
        .bind(workspace_id)
        .execute(pool)
        .await
        .unwrap();
    id
}

pub async fn insert_catalog(pool: &PgPool, catalog: &BookCatalog) -> Result<(), sqlx::Error> {
    for category in &catalog.categories {
        let data = category.data();
        sqlx::query(
            "INSERT INTO finance.categories (id, workspace_id, book_id, name, entry_group, risk, external_reference, version) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(category.id())
        .bind(catalog.workspace_id)
        .bind(catalog.book_id)
        .bind(&data.name)
        .bind(data.group.as_str())
        .bind(data.risk.map(Risk::as_str))
        .bind(&data.external_reference)
        .bind(category.version())
        .execute(pool)
        .await?;
    }
    for subcategory in &catalog.subcategories {
        sqlx::query(
            "INSERT INTO finance.subcategories (id, workspace_id, book_id, category_id, name, version) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(subcategory.id())
        .bind(catalog.workspace_id)
        .bind(catalog.book_id)
        .bind(subcategory.data().category_id)
        .bind(&subcategory.data().name)
        .bind(subcategory.version())
        .execute(pool)
        .await?;
    }
    for account in &catalog.accounts {
        let data = account.data();
        sqlx::query(
            "INSERT INTO finance.accounts (id, workspace_id, book_id, name, bank, last_digits, version) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(account.id())
        .bind(catalog.workspace_id)
        .bind(catalog.book_id)
        .bind(&data.name)
        .bind(&data.bank)
        .bind(data.last_digits.as_ref().map(LastDigits::as_str))
        .bind(account.version())
        .execute(pool)
        .await?;
    }
    for card in &catalog.cards {
        let data = card.data();
        sqlx::query(
            "INSERT INTO finance.cards (id, workspace_id, book_id, name, limit_cents, closing_day, due_day, last_digits, external_reference, version) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(card.id())
        .bind(catalog.workspace_id)
        .bind(catalog.book_id)
        .bind(&data.name)
        .bind(data.limit.cents())
        .bind(i16::from(data.closing_day.get()))
        .bind(i16::from(data.due_day.get()))
        .bind(data.last_digits.as_ref().map(LastDigits::as_str))
        .bind(&data.external_reference)
        .bind(card.version())
        .execute(pool)
        .await?;
    }
    Ok(())
}
