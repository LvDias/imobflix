use std::sync::Arc;
use std::time::Duration as Wait;

use async_trait::async_trait;
use auth::{AuthContext, RateLimit, RateLimiter};
use dashboards::{Ask, Grouping, Measure, NumberReader, Reading, ReadingLimit, ReadingRow, Source};
use finance::{
    BookAsk, BookGrouping, BookMeasure, BookNumbers, BookRow, FinanceContext,
    GetBookNumbersRequest, GetBookNumbersUseCase,
};
use shared_kernel::{Actor, UseCaseError, clock};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use time::Duration;
use uuid::Uuid;

use crate::finance_members::AuthFinanceMembers;

const READINGS: RateLimit =
    RateLimit::rolling("dashboards.readings_per_user", 60, Duration::minutes(1));
/// In milliseconds, of each query. The other screens keep theirs.
const QUERY_TIME: &str = "3000";

/// Its own few connections, so that dashboards never take the ones of the other screens. None opens before it is used.
fn few_connections(pool: &PgPool) -> PgPool {
    let options = (*pool.connect_options())
        .clone()
        .options([("statement_timeout", QUERY_TIME)]);
    PgPoolOptions::new()
        .max_connections(3)
        .acquire_timeout(Wait::from_secs(2))
        .connect_lazy_with(options)
}

pub struct NumbersOfScreens {
    finance: GetBookNumbersUseCase,
    has_properties: bool,
    has_rental_months: bool,
}

impl NumbersOfScreens {
    pub fn new(pool: &PgPool, auth: &AuthContext) -> Self {
        let pool = few_connections(pool);
        let members = AuthFinanceMembers(auth.clone().reading_through(pool.clone()));
        Self {
            // Without the choice of the chat about personal books: only the web gets here.
            finance: finance::book_numbers(&FinanceContext::new(pool, Arc::new(members))),
            has_properties: auth.properties_enabled(),
            has_rental_months: auth.rental_months_enabled(),
        }
    }
}

#[async_trait]
impl NumberReader for NumbersOfScreens {
    async fn read(
        &self,
        actor: &Actor,
        asks: &[Ask],
    ) -> Result<Vec<Option<Reading>>, UseCaseError> {
        let Some(first) = asks.first() else {
            return Ok(Vec::new());
        };
        match first.source {
            Source::FinanceResults => {
                let book_id = first.book_id.ok_or(UseCaseError::NotFound("book"))?;
                let asks = asks.iter().map(of_book).collect::<Result<_, _>>()?;
                let request = GetBookNumbersRequest { book_id, asks };
                let numbers = self.finance.handle(actor, request).await?;
                Ok(numbers
                    .into_iter()
                    .map(|numbers| numbers.map(from_book))
                    .collect())
            }
            // As its screens: a part that is off does not exist.
            Source::Properties if !self.has_properties => Err(UseCaseError::NotFound("route")),
            Source::RentalMonth if !self.has_rental_months => Err(UseCaseError::NotFound("route")),
            Source::OpenDeals
            | Source::ClosedDeals
            | Source::LostDeals
            | Source::Customers
            | Source::Properties
            | Source::RentalMonth => Err(does_not_fit(first)),
        }
    }
}

fn of_book(ask: &Ask) -> Result<BookAsk, UseCaseError> {
    let span = ask.span.ok_or_else(|| does_not_fit(ask))?;
    let measure = |measure: &Measure| match measure {
        Measure::Income => Ok(BookMeasure::Income),
        Measure::Expense => Ok(BookMeasure::Expense),
        Measure::Result => Ok(BookMeasure::Result),
        Measure::Balance => Ok(BookMeasure::Balance),
        _ => Err(does_not_fit(ask)),
    };
    Ok(BookAsk {
        measures: ask.measures.iter().map(measure).collect::<Result<_, _>>()?,
        group_by: match ask.group_by {
            None => None,
            Some(Grouping::Month) => Some(BookGrouping::Month),
            Some(Grouping::Category) => Some(BookGrouping::Category),
            Some(_) => return Err(does_not_fit(ask)),
        },
        from: span.from,
        to: span.to,
        category_id: ask.category_id,
        with_pending: ask.with_pending,
    })
}

fn from_book(numbers: BookNumbers) -> Reading {
    let row = |row: BookRow| ReadingRow {
        key: row.key,
        name: row.name,
        values: row.values,
    };
    Reading {
        totals: numbers.totals.into_iter().map(Some).collect(),
        rows: numbers.rows.map(|rows| rows.into_iter().map(row).collect()),
        undated: None,
    }
}

/// The card is checked before it gets here, so this is a mistake of ours.
fn does_not_fit(ask: &Ask) -> UseCaseError {
    UseCaseError::Internal(format!("no reading of {:?} for this card", ask.source))
}

pub struct ReadingsPerPerson(pub Arc<RateLimiter>);

#[async_trait]
impl ReadingLimit for ReadingsPerPerson {
    async fn admit(&self, user_id: Uuid) -> Result<(), UseCaseError> {
        let subject = user_id.to_string();
        let _ = self
            .0
            .reserve(&[(READINGS, subject.as_str())], clock::now())
            .await?;
        Ok(())
    }
}
