use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use time::{Date, Duration};

use crate::application::repositories::traits::PriceListNotice;
use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::property::READ;

const NOTICE: Duration = Duration::days(5);

pub struct ListPriceListNoticesRequest {
    pub page: PageRequest,
}

pub struct ListPriceListNoticesResponse {
    pub data: Vec<PriceListNotice>,
    pub today: Date,
    pub meta: PageMeta,
}

pub struct ListPriceListNoticesUseCase {
    desk: DevelopmentDesk,
}

impl ListPriceListNoticesUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListPriceListNoticesRequest,
    ) -> Result<ListPriceListNoticesResponse, UseCaseError> {
        actor.require(READ)?;

        let today = clock::business_date(clock::now());
        let (notices, total) = self
            .desk
            .price_list_repository
            .list_notices(actor.workspace_id(), today, today + NOTICE, request.page)
            .await?;
        Ok(ListPriceListNoticesResponse {
            data: notices,
            today,
            meta: request.page.meta(total),
        })
    }
}
