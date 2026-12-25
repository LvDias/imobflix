use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::PriceListDetails;
use crate::application::audit::price_list_event;
use crate::application::repositories::traits::PriceListWrite;
use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{PriceListContent, PriceListDays, TypedPrice};

pub struct SavePriceListRequest {
    pub development_id: Uuid,
    pub action_id: Uuid,
    pub catalog_version: i64,
    pub days: PriceListDays,
    pub prices: Vec<TypedPrice>,
}

pub struct SavePriceListResponse {
    pub data: PriceListDetails,
}

pub struct SavePriceListUseCase {
    desk: DevelopmentDesk,
}

impl SavePriceListUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SavePriceListRequest,
    ) -> Result<SavePriceListResponse, UseCaseError> {
        actor.require(WRITE)?;

        let content = PriceListContent::new(request.days, request.prices)?.with_a_price()?;
        let development_id = request.development_id;
        self.desk.find(actor, development_id).await?;
        let member_id = self.desk.property_desk.member_id(actor).await?;
        let workspace_id = actor.workspace_id();
        let repository = &self.desk.price_list_repository;
        // Before the version, which the first one already changed.
        let ids = (workspace_id, development_id);
        let repeated = repository.find_action(ids, member_id, request.action_id);
        let id = match repeated.await? {
            Some(id) => id,
            None => {
                let id = Uuid::now_v7();
                let changes = AuditChanges::new();
                let audit =
                    price_list_event(actor, AuditAction::Created, (development_id, id), changes)?;
                let write = PriceListWrite {
                    workspace_id,
                    development_id,
                    price_list_id: id,
                    catalog_version: request.catalog_version,
                    member_id,
                    audit,
                };
                repository.save(write, request.action_id, &content).await?
            }
        };
        let data = self
            .desk
            .price_list_details(actor, (development_id, id))
            .await?;
        Ok(SavePriceListResponse { data })
    }
}
