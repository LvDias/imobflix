use std::collections::BTreeMap;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::MonthDesk;
use crate::application::repositories::traits::RentedProperty;
use crate::application::scope::{Access, Scope};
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
        let workspace_id = actor.workspace_id();
        let repository = &self.desk.month_repository;
        let seen = Scope::from(actor).seen(Access::Everything);
        let mut rentals = repository.list_ledgers(seen).await?;
        let is_by_transfer = pick == MonthPick::TransferNotice;
        if is_by_transfer {
            let stored = rentals.iter_mut().flat_map(|one| {
                let rental_id = one.rental.record().id;
                let sheets = one.ledger.stored.iter_mut();
                sheets.map(move |sheet| (rental_id, sheet))
            });
            self.split_receipts(workspace_id, stored.collect()).await?;
        }
        // shortcut: calculates every month of the account; past 500 rentals, leave the settled ones in the database
        let mut picked = Vec::new();
        for one in rentals {
            let rental_id = one.rental.record().id;
            for sheet in one.ledger.sheets(&one.rental, today) {
                if let Some(day) = pick.day_of(&one.rental, &sheet, today) {
                    let is_last = !is_by_transfer && !sheet.is_late(today);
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
        let meta = request.page.meta(picked.len() as u64);
        let months = picked.into_iter().map(|(_, month)| month);
        let mut data: Vec<AccountMonth> = months.skip(offset).take(limit).collect();
        if !is_by_transfer {
            let shown = data.iter_mut().map(|one| (one.rental_id, &mut one.sheet));
            self.split_receipts(workspace_id, shown.collect()).await?;
        }
        Ok(ListAccountMonthsResponse { data, meta, today })
    }

    /// Only the day of a transfer needs each receipt, and they are most of what an account has to read.
    async fn split_receipts(
        &self,
        workspace_id: Uuid,
        sheets: Vec<(Uuid, &mut MonthSheet)>,
    ) -> Result<(), UseCaseError> {
        let mut waiting: BTreeMap<_, _> = sheets
            .into_iter()
            .filter(|(_, sheet)| {
                sheet.transfer_day.is_some() && sheet.account.balance().to_transfer_cents > 0
            })
            .map(|(rental_id, sheet)| {
                (
                    (rental_id, sheet.month),
                    &mut sheet.account.records.receipts,
                )
            })
            .collect();
        if waiting.is_empty() {
            return Ok(());
        }
        let months: Vec<_> = waiting.keys().copied().collect();
        let repository = &self.desk.month_repository;
        let found = repository.list_receipts(workspace_id, &months).await?;
        for receipts in waiting.values_mut() {
            receipts.clear();
        }
        for (rental_id, month, receipt) in found {
            if let Some(receipts) = waiting.get_mut(&(rental_id, month)) {
                receipts.push(receipt);
            }
        }
        Ok(())
    }
}
