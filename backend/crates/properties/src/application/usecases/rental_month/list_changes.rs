use std::collections::HashMap;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::MonthDesk;
use crate::application::repositories::traits::{MonthHistoryContent, MonthHistoryLine};
use crate::enterprise::entities::RentalMonth;

pub struct ListMonthChangesRequest {
    pub property_id: Uuid,
    pub rental_id: Uuid,
    pub month: RentalMonth,
    pub page: PageRequest,
}

pub struct ListMonthChangesResponse {
    pub data: Vec<MonthHistoryLine>,
    pub meta: PageMeta,
    /// Without who left the account.
    pub authors: HashMap<Uuid, String>,
    /// Of the transfers, without who was anonymized.
    pub landlords: HashMap<Uuid, String>,
}

pub struct ListMonthChangesUseCase {
    desk: MonthDesk,
}

impl ListMonthChangesUseCase {
    pub fn new(desk: MonthDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListMonthChangesRequest,
    ) -> Result<ListMonthChangesResponse, UseCaseError> {
        let desk = &self.desk;
        let found = desk
            .found(actor, request.property_id, request.rental_id)
            .await?;
        found.sheet(request.month)?;

        let workspace_id = actor.workspace_id();
        let (data, total) = desk
            .month_repository
            .list_changes(workspace_id, request.rental_id, request.month, request.page)
            .await?;
        let mut ids: Vec<_> = data.iter().filter_map(MonthHistoryLine::landlord).collect();
        ids.sort_unstable();
        ids.dedup();
        let landlords = desk.rental_desk.owner_directory.list(actor, &ids).await?;
        let landlords = landlords.into_iter().map(|one| (one.id, one.name));
        Ok(ListMonthChangesResponse {
            data,
            meta: request.page.meta(total),
            authors: desk.rental_desk.property_desk.names(workspace_id).await?,
            landlords: landlords.collect(),
        })
    }
}

impl MonthHistoryLine {
    fn landlord(&self) -> Option<Uuid> {
        match self.content {
            MonthHistoryContent::Record { contact_id, .. } => contact_id,
            _ => None,
        }
    }
}
