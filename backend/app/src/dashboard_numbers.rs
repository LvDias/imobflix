use std::sync::Arc;
use std::time::Duration as Wait;

use async_trait::async_trait;
use auth::{AuthContext, RateLimit, RateLimiter};
use customers::CustomerNumbersUseCase;
use dashboards::{
    Ask, Counted, CreditCard, Grouping, Invoice, InvoiceStatus, Measure, NumberReader, Reading,
    ReadingLimit, ReadingRow, Source,
};
use finance::{
    BookAsk, BookGrouping, BookMeasure, BookNumbers, BookRow, CardUsage, FinanceContext,
    GetBookNumbersRequest, GetBookNumbersUseCase, ListCardUsageRequest, ListCardUsageUseCase,
};
use properties::{
    Category, PropertyMeasure, PropertyNumbersUseCase, RentalMonth, RentalMonthNumbersUseCase,
};
use shared_kernel::{Actor, UseCaseError, clock};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use time::{Date, Duration};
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
    credit_cards: ListCardUsageUseCase,
    customers: CustomerNumbersUseCase,
    properties: PropertyNumbersUseCase,
    rental_months: RentalMonthNumbersUseCase,
    has_properties: bool,
    has_rental_months: bool,
}

impl NumbersOfScreens {
    pub fn new(pool: &PgPool, auth: &AuthContext) -> Self {
        let pool = few_connections(pool);
        let members = AuthFinanceMembers(auth.clone().reading_through(pool.clone()));
        // Without the choice of the chat about personal books: only the web gets here.
        let finance = FinanceContext::new(pool.clone(), Arc::new(members));
        Self {
            customers: customers::customer_numbers(pool.clone()),
            properties: properties::property_numbers(
                pool.clone(),
                auth.agency_properties_enabled(),
            ),
            rental_months: properties::rental_month_numbers(pool),
            finance: finance::book_numbers(&finance),
            credit_cards: finance::card_usage(&finance),
            has_properties: auth.properties_enabled(),
            has_rental_months: auth.rental_months_enabled(),
        }
    }

    async fn of_customers(
        &self,
        actor: &Actor,
        ask: &Ask,
    ) -> Result<Option<Reading>, UseCaseError> {
        use customers::Measure as Asked;
        let period = ask
            .span
            .map(|span| customers::Period::new(span.from, span.to))
            .transpose()?;
        let is_by_month = ask.group_by == Some(Grouping::Month);
        let measure = match (ask.source, period) {
            (Source::OpenDeals, _) => Asked::OpenDealsByStage,
            (Source::ClosedDeals, Some(period)) => Asked::ClosedDealsByMonth(period),
            (Source::LostDeals, Some(period)) if is_by_month => Asked::LostDealsByMonth(period),
            (Source::LostDeals, period) => Asked::LostDealsByReason(period),
            (Source::Customers, Some(period)) if is_by_month => Asked::ContactsByMonth(period),
            (Source::Customers, period) => Asked::ContactsBySource(period),
            _ => return Err(does_not_fit(ask)),
        };
        let mut numbers = self.customers.handle(actor, measure).await?;
        if let Some(stage_id) = ask.stage_id.map(|id| id.to_string()) {
            numbers.groups.retain(|group| group.key == stage_id);
            // Removed, no longer an open one, of another account or invented.
            if numbers.groups.is_empty() {
                return Ok(None);
            }
        }

        let value_of = |measure: &Measure, total: &customers::NumberTotal| match measure {
            // Deals without any value: there is nothing to sum yet, and it is not zero.
            Measure::Value => {
                (total.count == 0 || total.count > total.without_value).then_some(total.value_cents)
            }
            _ => Some(count(total.count)),
        };
        let mut all = customers::NumberTotal::default();
        for group in &numbers.groups {
            all.count += group.total.count;
            all.value_cents += group.total.value_cents;
            all.without_value += group.total.without_value;
        }
        let total = |measure: &Measure| value_of(measure, &all);
        let totals = ask.measures.iter().map(total).collect();
        let is_dated = ask.source == Source::LostDeals && period.is_some();
        let undated = is_dated.then_some(numbers.undated.count);
        let first_month = numbers.first_month.take();
        let rows = ask.group_by.map(|_| {
            let row = |group: customers::NumberGroup| ReadingRow {
                values: ask
                    .measures
                    .iter()
                    .map(|measure| {
                        let has_no_value = is_by_month
                            && group.total.count == 0
                            && !is_in_use(&group.key, first_month.as_deref(), ask.today);
                        value_of(measure, &group.total).filter(|_| !has_no_value)
                    })
                    .collect(),
                name: group
                    .name
                    .or_else(|| Some(customer_word(&group.key).into())),
                key: group.key,
            };
            numbers.groups.into_iter().map(row).collect()
        });
        Ok(Some(Reading {
            totals,
            rows,
            undated,
            ..Reading::default()
        }))
    }

    async fn of_properties(&self, actor: &Actor, ask: &Ask) -> Result<Reading, UseCaseError> {
        let measure = match ask.group_by {
            Some(Grouping::Status) => PropertyMeasure::ByStatus,
            Some(Grouping::PropertyCategory) => PropertyMeasure::ByCategory,
            // Without a group, the available and the reserved ones, as the list opens.
            _ => PropertyMeasure::ByPurpose,
        };
        let numbers = self.properties.handle(actor, measure).await?;
        let total = numbers
            .groups
            .iter()
            .map(|(_, total)| count(*total))
            .sum::<i64>();
        let row = |(key, total): (&'static str, u64)| ReadingRow {
            key: key.into(),
            name: Some(property_word(key).into()),
            values: vec![Some(count(total))],
        };
        Ok(Reading {
            totals: vec![Some(total)],
            rows: ask
                .group_by
                .map(|_| numbers.groups.into_iter().map(row).collect()),
            counted: Some(match numbers.counted {
                properties::Counted::Account => Counted::Account,
                properties::Counted::Agency => Counted::Agency,
                properties::Counted::Captured => Counted::Captured,
            }),
            ..Reading::default()
        })
    }

    async fn of_rentals(&self, actor: &Actor, ask: &Ask) -> Result<Reading, UseCaseError> {
        let due_month = match ask.span {
            None => None,
            Some(span) => {
                let month = format!("{:04}-{:02}", span.from.year(), u8::from(span.from.month()));
                Some(RentalMonth::parse(&month).ok_or_else(|| does_not_fit(ask))?)
            }
        };
        let sums = self.rental_months.handle(actor, due_month).await?.sums;
        let total = |measure: &Measure| match measure {
            Measure::ToReceive => Ok(Some(sums.to_receive_cents)),
            Measure::Late => Ok(Some(sums.late_cents)),
            Measure::ToTransfer => Ok(sums.to_transfer_cents),
            Measure::Fee => Ok(sums.fee_to_receive_cents),
            _ => Err(does_not_fit(ask)),
        };
        Ok(Reading {
            totals: ask.measures.iter().map(total).collect::<Result<_, _>>()?,
            ..Reading::default()
        })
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
            Source::CreditCard => {
                let request = ListCardUsageRequest {
                    book_id: first.book_id.ok_or(UseCaseError::NotFound("book"))?,
                    today: first.today,
                };
                let cards = self.credit_cards.handle(actor, request).await?.data;
                let read = asks.iter().map(|ask| {
                    let mut cards = cards.iter();
                    let usage = cards.find(|usage| Some(usage.card.id()) == ask.card_id);
                    usage.map(|usage| of_credit_card(ask, usage)).transpose()
                });
                read.collect()
            }
            // As its screens: a part that is off does not exist.
            Source::Properties if !self.has_properties => Err(UseCaseError::NotFound("route")),
            Source::RentalMonth if !self.has_rental_months => Err(UseCaseError::NotFound("route")),
            Source::OpenDeals | Source::ClosedDeals | Source::LostDeals | Source::Customers => {
                let mut read = Vec::new();
                for ask in asks {
                    read.push(self.of_customers(actor, ask).await?);
                }
                Ok(read)
            }
            Source::Properties => {
                let mut read = Vec::new();
                for ask in asks {
                    read.push(Some(self.of_properties(actor, ask).await?));
                }
                Ok(read)
            }
            Source::RentalMonth => {
                let mut read = Vec::new();
                for ask in asks {
                    read.push(Some(self.of_rentals(actor, ask).await?));
                }
                Ok(read)
            }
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
        today: ask.today,
    })
}

fn of_credit_card(ask: &Ask, usage: &CardUsage) -> Result<Reading, UseCaseError> {
    let (period, totals) = (usage.invoice.period, usage.invoice.totals);
    let total = |measure: &Measure| match measure {
        Measure::ToPay => Ok(Some(totals.pending)),
        Measure::Available => Ok(Some(usage.available)),
        _ => Err(does_not_fit(ask)),
    };
    let card = usage.card.data();
    Ok(Reading {
        totals: ask.measures.iter().map(total).collect::<Result<_, _>>()?,
        credit_card: Some(CreditCard {
            name: card.name.clone(),
            limit: card.limit.cents(),
            available: usage.available,
            invoice: Invoice {
                closing_on: period.closing_on,
                due_on: period.due_on,
                status: usage.invoice.status.map(|status| match status {
                    finance::InvoiceStatus::Open => InvoiceStatus::Open,
                    finance::InvoiceStatus::Closed => InvoiceStatus::Closed,
                    finance::InvoiceStatus::Late => InvoiceStatus::Late,
                    finance::InvoiceStatus::Paid => InvoiceStatus::Paid,
                }),
                pending: totals.pending,
                pending_count: totals.pending_count,
                settled: totals.settled,
            },
        }),
        ..Reading::default()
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
        ..Reading::default()
    }
}

/// Months as 2026-12: from the first one with anything until the one of today, which always counts.
fn is_in_use(month: &str, first: Option<&str>, today: Date) -> bool {
    let current = format!("{:04}-{:02}", today.year(), u8::from(today.month()));
    let current = current.as_str();
    month <= current && first.is_none_or(|first| month >= first.min(current))
}

fn count(total: u64) -> i64 {
    i64::try_from(total).unwrap_or(i64::MAX)
}

/// The words of the screens of customers. "Outro" is of a reason and of a source.
fn customer_word(key: &str) -> &str {
    match key {
        "price" => "Preço",
        "credit_denied" => "Crédito não aprovado",
        "bought_elsewhere" => "Comprou com outra pessoa",
        "gave_up" => "Desistiu",
        "no_answer" => "Sem resposta",
        "organic" => "Orgânico",
        "ad" => "Anúncio",
        "repurchase" => "Recompra",
        "action" => "Ação",
        "agency_list" => "Lista da imobiliária",
        "capture" => "Captação",
        "site" => "Site",
        "other" => "Outro",
        "none" => "Não informada",
        _ => key,
    }
}

/// The words of the screens of properties.
fn property_word(key: &'static str) -> &'static str {
    match key {
        "available" => "Disponível",
        "reserved" => "Reservado",
        "sold" => "Vendido",
        "rented" => "Alugado",
        "off_market" => "Fora do mercado",
        "sale" => "Venda",
        "rent" => "Locação",
        "sale_and_rent" => "Venda e locação",
        _ => Category::parse(key).map_or(key, Category::label),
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

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::is_in_use;

    #[test]
    fn a_month_counts_from_the_first_record_until_the_one_of_today() {
        let last_day = date!(2026 - 12 - 31);
        assert!(is_in_use("2026-11", None, last_day));
        assert!(is_in_use("2026-12", None, last_day));
        assert!(!is_in_use("2027-01", None, last_day));
        assert!(is_in_use("2027-01", None, date!(2027 - 01 - 01)));

        assert!(!is_in_use("2026-06", Some("2026-07"), last_day));
        assert!(is_in_use("2026-07", Some("2026-07"), last_day));
        assert!(is_in_use("2026-09", Some("2026-07"), last_day));
        assert!(is_in_use("2026-01", Some("2025-11"), last_day));
        // Only what is to come: it starts today.
        assert!(!is_in_use("2026-11", Some("2027-03"), last_day));
        assert!(is_in_use("2026-12", Some("2027-03"), last_day));
    }
}
