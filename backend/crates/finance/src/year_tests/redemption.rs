use sqlx::PgPool;
use time::Date;
use time::macros::date;
use uuid::Uuid;

use super::desk::Desk;
use super::tables::month;
use crate::application::usecases::entry::EntryFields;
use crate::enterprise::entities::{Statement, Totals};
use crate::enterprise::value_objects::{
    BookKind, EntryGroup, EntryStatus, Frequency, PaymentMethod,
};
use crate::test_support::fictional_year::reais;
use crate::test_support::{cents, migrated, owner};

fn line(statement: &Statement, part: fn(Totals) -> i64) -> [i64; 6] {
    [
        part(statement.group(EntryGroup::Income)),
        part(statement.group(EntryGroup::Investment)),
        part(statement.group(EntryGroup::Redemption)),
        part(statement.result()),
        part(statement.balance()),
        part(statement.accumulated()),
    ]
}

#[sqlx::test(migrations = false)]
async fn a_redemption_moves_the_balance_and_its_own_risk_but_never_the_result(pool: PgPool) {
    use EntryStatus::{Pending, Settled};
    migrated(&pool).await;
    let desk = Desk::new(&pool, owner(Uuid::now_v7()));
    let book_id = desk.open_book("Pessoal", BookKind::Personal).await;
    desk.set_opening(book_id, 2025, 0).await;
    let catalog = desk.catalog(book_id).await;
    let entries: [(Date, &str, &str, EntryStatus); 7] = [
        (date!(2025 - 11 - 10), "Trabalho", "5.000,00", Settled),
        (date!(2025 - 11 - 12), "Baixo risco", "2.000,00", Settled),
        (date!(2025 - 11 - 13), "Alto risco", "1.000,00", Settled),
        (
            date!(2025 - 12 - 05),
            "Resgate de baixo risco",
            "500,00",
            Settled,
        ),
        (date!(2025 - 12 - 05), "Outras receitas", "50,00", Settled),
        (
            date!(2025 - 12 - 10),
            "Resgate de alto risco",
            "1.200,00",
            Settled,
        ),
        (
            date!(2025 - 12 - 20),
            "Resgate de baixo risco",
            "300,00",
            Pending,
        ),
    ];
    for (date, name, amount, status) in entries {
        let mut categories = catalog.categories.iter();
        let category = categories.find(|category| category.data().name == name);
        let fields = EntryFields {
            date,
            description: name.into(),
            category_id: category.unwrap().id(),
            subcategory_id: None,
            payment_method: PaymentMethod::Transfer,
            account_id: None,
            card_id: None,
            amount: cents(reais(amount)),
            status,
            frequency: Frequency::Once,
            note: None,
        };
        desk.register(book_id, fields, None).await;
    }

    let november = [
        "5.000,00", "3.000,00", "0,00", "5.000,00", "2.000,00", "2.000,00",
    ];
    let counted = ["50,00", "0,00", "2.000,00", "50,00", "2.050,00", "4.050,00"];
    let settled = ["50,00", "0,00", "1.700,00", "50,00", "1.750,00", "3.750,00"];
    let flow = desk.cash_flow(book_id, 2025).await;
    for (number, expected_counted, expected_settled) in
        [(11, november, november), (12, counted, settled)]
    {
        let summary = desk.summary(book_id, month(number)).await;
        for statement in [&summary.month, &flow.months[number - 1].1] {
            let shown = line(statement, |totals| totals.counted);
            assert_eq!(shown, expected_counted.map(reais), "{number}");
            let shown = line(statement, |totals| totals.settled);
            assert_eq!(shown, expected_settled.map(reais), "{number}");
        }
    }
    assert_eq!(desk.reserve(book_id).await.saved, reais("1.500,00"));
    let worth = desk.net_worth(book_id).await;
    assert_eq!(
        (worth.investments, worth.total()),
        (reais("1.500,00"), reais("1.500,00"))
    );
}
