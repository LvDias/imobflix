use sqlx::PgPool;
use time::macros::date;

use super::year::Year;
use crate::test_support::fictional_year::{TODAY, reais};

async fn entry_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM finance.entries WHERE deleted_at IS NULL")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_loaded_year_matches_every_table_with_all_its_records_together(pool: PgPool) {
    let year = Year::loaded(&pool).await;
    assert_eq!(entry_count(&pool).await, 135);
    year.matches_every_table().await;
}

#[sqlx::test(migrations = false)]
async fn the_year_made_by_the_actions_matches_every_table_and_paying_moves_no_result(pool: PgPool) {
    let year = Year::by_actions(&pool).await;
    assert_eq!(entry_count(&pool).await, 135);
    year.matches_every_table().await;

    let closing_on = date!(2025 - 12 - 25);
    year.desk
        .pay_invoice(year.business, closing_on, TODAY, reais("2.475,00"))
        .await;
    assert_eq!(year.desk.card(year.business).await.used, reais("412,15"));
    assert_eq!(entry_count(&pool).await, 135);
    year.matches_the_months(false).await;
}
