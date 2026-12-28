use std::collections::BTreeMap;

use shared_kernel::Actor;
use sqlx::PgPool;
use time::Date;
use time::macros::{date, format_description};
use uuid::Uuid;

use super::desk::Desk;
use crate::application::usecases::charge::ChargeFields;
use crate::application::usecases::charge::end::{EndChargeRequest, EndChargeUseCase};
use crate::application::usecases::charge::register::{
    RegisterChargeRequest, RegisterChargeUseCase,
};
use crate::application::usecases::charge::set_active::{
    SetChargeActiveRequest, SetChargeActiveUseCase,
};
use crate::application::usecases::entry::EntryFields;
use crate::application::usecases::entry::settle::{SettleEntryRequest, SettleEntryUseCase};
use crate::application::usecases::transfer::register::{
    RegisterTransferRequest, RegisterTransferUseCase,
};
use crate::application::usecases::transfer::register_personal_money::{
    RegisterPersonalMoneyRequest, RegisterPersonalMoneyUseCase,
};
use crate::application::usecases::transfer::{NewSide, SideFields};
use crate::enterprise::entities::{
    AssetData, BillingCalendar, BillingDays, BookCatalog, CardDebtData, LoanData,
};
use crate::enterprise::value_objects::{
    BillingDay, BookKind, ChargeSchedule, EntryGroup, EntryStatus, Frequency, MonthlyRate,
    PaymentMethod,
};
use crate::test_support::fictional_year::{
    FictionalYear, OPENING_BALANCES, Row, TODAY, expected_table, reais, rows,
};
use crate::test_support::{asset_data, card, cents, loan_data, migrated, owner};

const NEXT_INSTALLMENT: Date = date!(2026 - 02 - 15);

pub struct Year {
    pub desk: Desk,
    pub business: Uuid,
    pub personal: Uuid,
}

impl Year {
    pub async fn loaded(pool: &PgPool) -> Self {
        let loaded = FictionalYear::load(pool).await;
        let year = Self {
            desk: Desk::new(pool, loaded.owner),
            business: loaded.business.book.id(),
            personal: loaded.personal.book.id(),
        };
        year.add_records().await;
        year
    }

    pub async fn by_actions(pool: &PgPool) -> Self {
        migrated(pool).await;
        let desk = Desk::new(pool, owner(Uuid::now_v7()));
        let business = desk.open_book("Empresa", BookKind::Business).await;
        let personal = desk.open_book("Pessoal", BookKind::Personal).await;
        let year = Self {
            desk,
            business,
            personal,
        };
        let cards = [
            (business, card("Cartão PJ", 1_000_000, 25, 5)),
            (personal, card("Cartão PF", 300_000, 31, 10)),
        ];
        for (book_id, card) in cards {
            year.desk.add_account_and_card(book_id, card).await;
        }
        for kind in [BookKind::Business, BookKind::Personal] {
            year.register_entries(kind).await;
            year.pay_settled_invoices(kind).await;
        }
        year.register_transfers().await;
        year.add_records().await;
        year
    }

    pub fn book(&self, kind: BookKind) -> Uuid {
        match kind {
            BookKind::Business => self.business,
            BookKind::Personal => self.personal,
        }
    }

    fn actor(&self) -> &Actor {
        &self.desk.actor
    }

    async fn category(&self, book_id: Uuid, name: &str) -> Uuid {
        category(&self.desk.catalog(book_id).await, name)
    }

    async fn register_entries(&self, kind: BookKind) {
        let book_id = self.book(kind);
        let catalog = self.desk.catalog(book_id).await;
        let rows = rows();
        for row in rows
            .iter()
            .filter(|row| row.book == kind && !row.is_transferred())
        {
            let mut fields = EntryFields {
                date: row.date,
                description: row.description.into(),
                category_id: category(&catalog, row.category),
                subcategory_id: None,
                payment_method: row.payment_method,
                account_id: None,
                card_id: (!row.card.is_empty()).then(|| catalog.cards[0].id()),
                amount: cents(row.amount_cents),
                status: row.status,
                frequency: Frequency::Once,
                note: None,
            };
            if row.is_paid_on_card() {
                fields.status = EntryStatus::Pending;
            }
            if row.link.is_empty() {
                self.desk.register(book_id, fields, None).await;
            } else if row.description.ends_with("(1/3)") {
                let parts: Vec<&Row> = rows.iter().filter(|part| part.link == row.link).collect();
                assert_eq!(parts.len(), 3);
                fields.description = row.description.replace(" (1/3)", "");
                fields.amount = cents(parts.iter().map(|part| part.amount_cents).sum());
                let created = self.desk.register(book_id, fields, Some(3)).await;
                let (id, version) = created[1];
                let request = SettleEntryRequest {
                    book_id,
                    id,
                    version,
                    date: parts[1].date,
                };
                let use_case = SettleEntryUseCase::new(self.desk.entries());
                use_case.handle(self.actor(), request).await.unwrap();
            }
        }
    }

    async fn pay_settled_invoices(&self, kind: BookKind) {
        let book_id = self.book(kind);
        let catalog = self.desk.catalog(book_id).await;
        let card = catalog.cards[0].data();
        let days = BillingDays {
            closing: card.closing_day,
            due: card.due_day,
        };
        let calendar = BillingCalendar::new(days, []);
        let mut invoices: BTreeMap<Date, (Date, i64)> = BTreeMap::new();
        for row in rows()
            .iter()
            .filter(|row| row.book == kind && row.is_paid_on_card())
        {
            let period = calendar.invoice_of(row.date);
            let invoice = invoices.entry(period.closing_on);
            invoice.or_insert((period.due_on, 0)).1 += row.amount_cents;
        }
        assert!(!invoices.is_empty());
        for (closing_on, (due_on, total)) in invoices {
            self.desk
                .pay_invoice(book_id, closing_on, due_on, total)
                .await;
        }
    }

    async fn register_transfers(&self) {
        let mut links: BTreeMap<&str, Vec<Row>> = BTreeMap::new();
        for row in rows().into_iter().filter(Row::is_transferred) {
            links.entry(row.link).or_default().push(row);
        }
        assert_eq!(links.len(), 18);
        let catalogs = [
            self.desk.catalog(self.business).await,
            self.desk.catalog(self.personal).await,
        ];
        let side = |row: &Row| {
            let catalog = &catalogs[usize::from(row.book == BookKind::Personal)];
            let mut subcategories = catalog.subcategories.iter();
            let subcategory = subcategories.find(|item| item.data().name == row.subcategory);
            assert_eq!(subcategory.is_none(), row.subcategory.is_empty());
            NewSide {
                book_id: catalog.book_id,
                fields: SideFields {
                    category_id: category(catalog, row.category),
                    subcategory_id: subcategory.map(crate::enterprise::entities::Subcategory::id),
                    account_id: None,
                },
            }
        };
        for (link, rows) in links {
            let receives =
                |row: &&Row| matches!(row.group, EntryGroup::Income | EntryGroup::Contribution);
            let received = rows.iter().find(receives).unwrap();
            let mut others = rows.iter().filter(|row| row.book != received.book);
            let sender = others.next().map(side);
            let action_id = Uuid::now_v7();
            let amount = cents(received.amount_cents);
            let description = received.description.to_string();
            if link.starts_with("owner-paid-") {
                let mut rows = rows.iter();
                let expense = rows
                    .find(|row| row.book == received.book && row.group == EntryGroup::Expense)
                    .unwrap();
                let request = RegisterPersonalMoneyRequest {
                    action_id,
                    book_id: self.business,
                    date: received.date,
                    amount,
                    status: received.status,
                    description,
                    note: None,
                    expense: side(expense).fields,
                    receiver: side(received).fields,
                    sender,
                };
                let use_case = RegisterPersonalMoneyUseCase::new(self.desk.transfers());
                use_case.handle(self.actor(), request).await.unwrap();
            } else {
                let request = RegisterTransferRequest {
                    action_id,
                    date: received.date,
                    amount,
                    status: received.status,
                    description,
                    sender: sender.unwrap(),
                    receiver: side(received),
                };
                let use_case = RegisterTransferUseCase::new(self.desk.transfers());
                use_case.handle(self.actor(), request).await.unwrap();
            }
        }
    }

    async fn add_records(&self) {
        for (kind, amount) in OPENING_BALANCES {
            self.desk.set_opening(self.book(kind), 2025, amount).await;
        }
        for (book_id, name, amounts) in [
            (self.business, "Marketing", &[(1, 125_000)][..]),
            (self.business, "Administrativo", &[(1, 65_000)][..]),
            (
                self.personal,
                "Essencial",
                &[(1, 250_000), (12, 260_000)][..],
            ),
        ] {
            let category_id = self.category(book_id, name).await;
            self.desk.set_budget(book_id, category_id, amounts).await;
        }
        for row in expected_table("Recurring charges on 2026-01-15", 0) {
            self.add_charge(&row).await;
        }
        for row in expected_table("Rule 10: loans, PF", 0) {
            let remaining: u16 = row[2].parse().unwrap();
            let loan = LoanData {
                name: row[0].into(),
                installment: cents(reais(row[1])),
                total_installments: remaining + 5,
                paid_installments: 5,
                next_due_on: NEXT_INSTALLMENT,
                due_day: Some(BillingDay::new("due_day", 15).unwrap()),
                monthly_rate: (row[3] != "none").then(|| rate(row[3])),
                ..loan_data()
            };
            self.desk.add_position(self.personal, loan).await;
        }
        let personal_card = self.desk.catalog(self.personal).await.cards[0].id();
        for row in expected_table("Rule 11: card debts, PF", 0) {
            let debt = CardDebtData {
                name: row[0].into(),
                balance: cents(reais(row[1])),
                monthly_rate: rate(row[2]),
                monthly_payment: cents(reais(row[3])),
                card_id: Some(personal_card),
                external_reference: None,
            };
            self.desk.add_position(self.personal, debt).await;
        }
        for (book_id, value) in [
            (self.business, 1_200_000),
            (self.personal, 42_000_000),
            (self.personal, 5_850_000),
        ] {
            let asset: AssetData = asset_data(value);
            self.desk.add_position(book_id, asset).await;
        }
    }

    async fn add_charge(&self, row: &[&str]) {
        let is_yearly = row[1] == "yearly, January";
        let frequency = if is_yearly {
            Frequency::Yearly
        } else {
            Frequency::Monthly
        };
        let billing_day = |cell: &str| BillingDay::new("day", cell.parse().unwrap()).unwrap();
        let schedule = ChargeSchedule::new(
            frequency,
            is_yearly.then_some(1),
            billing_day(row[3]),
            billing_day(row[2]),
        );
        let book_id = self.business;
        let request = RegisterChargeRequest {
            book_id,
            action_id: Uuid::now_v7(),
            today: TODAY,
            fields: ChargeFields {
                name: row[0].split(" (").next().unwrap().into(),
                payment_method: PaymentMethod::Boleto,
                card_id: None,
                amount: cents(reais(row[4])),
                schedule: schedule.unwrap(),
                category_id: self.category(book_id, "Administrativo").await,
                subcategory_id: None,
                responsible_id: self.desk.responsible.id,
                notify: true,
                paid_until: Some(day(row[5])),
                enters_on_due: None,
            },
            external_reference: None,
        };
        let desk = self.desk.context.charge_desk();
        let use_case = RegisterChargeUseCase::new(desk.clone());
        let charge = use_case.handle(self.actor(), request).await.unwrap();
        let charge = charge.data.charge;
        let (id, version) = (charge.id(), charge.version());
        if row[0].contains("deactivated") {
            let request = SetChargeActiveRequest {
                book_id,
                id,
                version,
                is_active: false,
                today: TODAY,
            };
            let use_case = SetChargeActiveUseCase::new(desk);
            use_case.handle(self.actor(), request).await.unwrap();
        } else if let Some((_, ended_on)) = row[0].split_once("ended on ") {
            let request = EndChargeRequest {
                book_id,
                id,
                version,
                today: day(ended_on.trim_end_matches(')')),
            };
            let use_case = EndChargeUseCase::new(desk);
            use_case.handle(self.actor(), request).await.unwrap();
        }
    }
}

pub fn day(cell: &str) -> Date {
    Date::parse(cell, format_description!("[day]/[month]/[year]")).unwrap()
}

fn rate(cell: &str) -> MonthlyRate {
    let number = cell.trim_end_matches('%').replace(',', ".");
    MonthlyRate::parse("monthly_rate", &number).unwrap()
}

fn category(catalog: &BookCatalog, name: &str) -> Uuid {
    let mut categories = catalog.categories.iter();
    let found = categories.find(|category| category.data().name == name);
    found.unwrap().id()
}
