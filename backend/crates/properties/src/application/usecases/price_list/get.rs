use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::PriceListDetails;
use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::property::READ;

pub struct GetPriceListRequest {
    /// Of the development and of the price list.
    pub ids: (Uuid, Uuid),
}

pub struct GetPriceListResponse {
    pub data: PriceListDetails,
}

pub struct GetPriceListUseCase {
    desk: DevelopmentDesk,
}

impl GetPriceListUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetPriceListRequest,
    ) -> Result<GetPriceListResponse, UseCaseError> {
        actor.require(READ)?;

        let data = self.desk.price_list_details(actor, request.ids).await?;
        Ok(GetPriceListResponse { data })
    }
}
