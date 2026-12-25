use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::MonthDesk;
use crate::application::repositories::traits::RentedProperty;
use crate::application::usecases::property::require_documents;
use crate::enterprise::entities::{MonthPick, MonthSheet, RentalMonth};

#[derive(Debug, Clone, Copy)]
pub enum AccountMonthsFilter {
    /// The current month without one.
    DueIn(Option<RentalMonth>),
    Every(MonthPick),
}

pub struct ListAccountMonthsRequest {
    pub filter: AccountMonthsFilter,
    pub page: PageRequest,
}

pub struct AccountMonth {
    pub property: RentedProperty,
    pub rental_id: Uuid,
    pub sheet: MonthSheet,
}

pub struct ListAccountMonthsResponse {
    pub data: Vec<AccountMonth>,
    pub meta: PageMeta,
    pub today: Date,
}

pub struct ListAccountMonthsUseCase {
    desk: MonthDesk,
}

impl ListAccountMonthsUseCase {
    pub fn new(desk: MonthDesk) -> Self {
        Self { desk }
    }

    /// The late ones first, and then by the day.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListAccountMonthsRequest,
    ) -> Result<ListAccountMonthsResponse, UseCaseError> {
        require_documents(actor)?;

        let today = clock::business_date(clock::now());
        let pick = match request.filter {
            AccountMonthsFilter::DueIn(month) => {
                MonthPick::DueIn(month.unwrap_or(RentalMonth::of(today)))
            }
            AccountMonthsFilter::Every(pick) => pick,
        };
        let rentals = self
            .desk
            .month_repository
            .list_ledgers(actor.workspace_id());
        // shortcut: calculates every month of the account, until the measure of 500 rentals says otherwise
        let mut picked = Vec::new();
        for one in rentals.await? {
            let rental_id = one.rental.record().id;
            for sheet in one.ledger.sheets(&one.rental, today) {
                if let Some(day) = pick.day_of(&one.rental, &sheet, today) {
                    let is_last = pick != MonthPick::TransferNotice && !sheet.is_late(today);
                    let key = (is_last, day, rental_id, sheet.month);
                    let property = one.property.clone();
                    picked.push((
                        key,
                        AccountMonth {
                            property,
                            rental_id,
                            sheet,
                        },
                    ));
                }
            }
        }
        picked.sort_by_key(|(key, _)| *key);
        let [offset, limit] = [request.page.offset(), request.page.limit()]
            .map(|count| usize::try_from(count).unwrap_or(usize::MAX));
        let months = picked.into_iter().map(|(_, month)| month);
        Ok(ListAccountMonthsResponse {
            meta: request.page.meta(months.len() as u64),
            data: months.skip(offset).take(limit).collect(),
            today,
        })
    }
}
