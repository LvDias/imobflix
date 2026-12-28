#![allow(dead_code, unused_imports)]

mod application;
mod context;
mod enterprise;
mod infra;

pub use application::ports::{
    ChargeMailer, ChargeNoticeEmail, ChargeNoticeLine, DealDirectory, DealName, FinanceMember,
    FinanceMembers, PersonalBooksInChat, RentalFeeDirectory,
};
pub use application::usecases::charge::enter::{EnterChargesRequest, EnterChargesUseCase};
pub use application::usecases::charge::send_notices::{
    SendChargeNoticesRequest, SendChargeNoticesUseCase,
};
pub use application::usecases::invoice::list_cards::{
    CardUsage, ListCardUsageRequest, ListCardUsageUseCase,
};
pub use application::usecases::report::get_numbers::{
    BookAsk, BookGrouping, BookMeasure, BookNumbers, BookRow, GetBookNumbersRequest,
    GetBookNumbersUseCase,
};
pub use context::{FinanceContext, SeenBook};
pub use enterprise::entities::{EarnedFee, InvoiceStatus};
pub use enterprise::value_objects::RentalFeeKind;
pub use infra::events::{DealConsumer, RentalFeeConsumer};
pub use infra::http::{ApiDoc, rental_fees_router, router};
pub use infra::jobs::{
    charge_entering, charge_notices, clean_up, enter_charges, send_charge_notices,
};

pub async fn migrate(pool: &sqlx::PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.create_schema("finance");
    migrator.dangerous_set_table_name("finance._sqlx_migrations");
    migrator.run(pool).await
}

pub fn book_numbers(context: &FinanceContext) -> GetBookNumbersUseCase {
    let reports = infra::database::PostgresReportRepository::new(context.pool.clone());
    GetBookNumbersUseCase::new(
        context.book_access(),
        std::sync::Arc::new(reports),
        context.entry_repository(),
    )
}

/// The one of `GET /finance/books/{book_id}/cards`.
pub fn card_usage(context: &FinanceContext) -> ListCardUsageUseCase {
    ListCardUsageUseCase::new(context.invoice_desk())
}

#[cfg(test)]
mod source_rules;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod year_tests;
