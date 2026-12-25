use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::PriceListChange;
use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::property::READ;

pub struct ListPriceListChangesRequest {
    /// Of the development and of the price list.
    pub ids: (Uuid, Uuid),
    pub page: PageRequest,
}

pub struct ListPriceListChangesResponse {
    /// With the name of who changed it, when they are still in the account.
    pub data: Vec<(PriceListChange, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListPriceListChangesUseCase {
    desk: DevelopmentDesk,
}

impl ListPriceListChangesUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPriceListChangesRequest,
    ) -> Result<ListPriceListChangesResponse, UseCaseError> {
        actor.require(READ)?;

        self.desk.find_price_list(actor, request.ids).await?;
        let workspace_id = actor.workspace_id();
        let (development_id, id) = request.ids;
        let (changes, total) = self
            .desk
            .price_list_repository
            .list_changes((workspace_id, development_id), id, request.page)
            .await?;
        let names = self.desk.property_desk.names(workspace_id).await?;
        let named = |change: PriceListChange| {
            let changed_by = names.get(&change.changed_by_member_id).cloned();
            (change, changed_by)
        };
        Ok(ListPriceListChangesResponse {
            data: changes.into_iter().map(named).collect(),
            meta: request.page.meta(total),
        })
    }
}
