use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use uuid::Uuid;

use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::property::READ;
use crate::enterprise::entities::{PriceList, PriceListState};

pub struct ListPriceListsRequest {
    pub development_id: Uuid,
    pub page: PageRequest,
}

pub struct ListPriceListsResponse {
    /// With the name of who saved it, when they are still in the account.
    pub data: Vec<(PriceList, PriceListState, Option<String>)>,
    pub meta: PageMeta,
}

pub struct ListPriceListsUseCase {
    desk: DevelopmentDesk,
}

impl ListPriceListsUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPriceListsRequest,
    ) -> Result<ListPriceListsResponse, UseCaseError> {
        actor.require(READ)?;

        self.desk.find(actor, request.development_id).await?;
        let workspace_id = actor.workspace_id();
        let ids = (workspace_id, request.development_id);
        let today = clock::business_date(clock::now());
        let repository = &self.desk.price_list_repository;
        let (lists, total) = repository.list(ids, today, request.page).await?;
        let names = self.desk.property_desk.names(workspace_id).await?;
        let named = |(list, state): (PriceList, PriceListState)| {
            let saved_by = names.get(&list.saved_by_member_id).cloned();
            (list, state, saved_by)
        };
        Ok(ListPriceListsResponse {
            data: lists.into_iter().map(named).collect(),
            meta: request.page.meta(total),
        })
    }
}
