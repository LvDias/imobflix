use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::MonthDesk;
use crate::enterprise::entities::MonthSheet;

pub struct ListMonthsRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub page: PageRequest,
}

pub struct ListMonthsResponse {
    pub data: Vec<MonthSheet>,
    pub meta: PageMeta,
    pub today: Date,
}

pub struct ListMonthsUseCase {
    desk: MonthDesk,
}

impl ListMonthsUseCase {
    pub fn new(desk: MonthDesk) -> Self {
        Self { desk }
    }

    /// The newest first.
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMonthsRequest,
    ) -> Result<ListMonthsResponse, UseCaseError> {
        let found = self
            .desk
            .found(actor, request.property_id, request.rental_id)
            .await?;
        let ledger = found.ledger.as_ref();
        let sheets = ledger.map_or(vec![], |ledger| ledger.sheets(&found.rental, found.today));
        let [offset, limit] = [request.page.offset(), request.page.limit()]
            .map(|count| usize::try_from(count).unwrap_or(usize::MAX));
        Ok(ListMonthsResponse {
            meta: request.page.meta(sheets.len() as u64),
            data: sheets.into_iter().rev().skip(offset).take(limit).collect(),
            today: found.today,
        })
    }
}
