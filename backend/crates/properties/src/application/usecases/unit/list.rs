use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError, clock};
use uuid::Uuid;

use super::{UnitDesk, UnitView};
use crate::application::repositories::traits::UnitFilter;
use crate::application::usecases::property::READ;

pub struct ListUnitsRequest {
    pub development_id: Uuid,
    pub filter: UnitFilter,
    pub page: PageRequest,
}

pub struct ListUnitsResponse {
    pub data: Vec<UnitView>,
    pub meta: PageMeta,
}

pub struct ListUnitsUseCase {
    desk: UnitDesk,
}

impl ListUnitsUseCase {
    pub fn new(desk: UnitDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListUnitsRequest,
    ) -> Result<ListUnitsResponse, UseCaseError> {
        actor.require(READ)?;

        let id = request.development_id;
        self.desk.development_desk.find(actor, id).await?;
        let units = self
            .desk
            .unit_repository
            .list(actor, id, request.filter, request.page);
        let (units, total) = units.await?;
        let now = clock::now();
        Ok(ListUnitsResponse {
            data: units
                .into_iter()
                .map(|unit| UnitView { unit, now })
                .collect(),
            meta: request.page.meta(total),
        })
    }
}
