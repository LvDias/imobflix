use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::PriceListDetails;
use crate::application::audit::price_list_event;
use crate::application::repositories::traits::PriceListWrite;
use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{Corrections, PriceListContent, PriceListDays, TypedPrice};

pub struct CorrectPriceListRequest {
    /// Of the development and of the price list.
    pub ids: (Uuid, Uuid),
    pub catalog_version: i64,
    pub days: PriceListDays,
    pub prices: Vec<TypedPrice>,
}

pub struct CorrectPriceListResponse {
    pub data: PriceListDetails,
}

pub struct CorrectPriceListUseCase {
    desk: DevelopmentDesk,
}

impl CorrectPriceListUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CorrectPriceListRequest,
    ) -> Result<CorrectPriceListResponse, UseCaseError> {
        actor.require(WRITE)?;

        let content = PriceListContent::new(request.days, request.prices)?;
        let before = self.desk.find_price_list(actor, request.ids).await?;
        // So what is compared here is what the repository finds under the lock.
        if before.catalog_version != request.catalog_version {
            return Err(UseCaseError::Conflict("price list".into()));
        }
        let kept = before
            .prices
            .iter()
            .filter(|listed| !listed.is_floor_plan_removed)
            .map(|listed| (listed.floor_plan_id, listed.price));
        let saved = PriceListContent {
            days: before.price_list.days(),
            prices: kept.collect(),
        };
        let corrections = Corrections::between(&saved, &content);
        if !corrections.is_empty() {
            let mut changes = AuditChanges::new();
            if corrections.days.is_some() {
                changes = changes.changed("days");
            }
            if !corrections.prices.is_empty() {
                changes = changes.changed("prices");
            }
            let write = PriceListWrite {
                workspace_id: actor.workspace_id(),
                development_id: request.ids.0,
                price_list_id: request.ids.1,
                catalog_version: request.catalog_version,
                member_id: self.desk.property_desk.member_id(actor).await?,
                audit: price_list_event(actor, AuditAction::Updated, request.ids, changes)?,
            };
            let repository = &self.desk.price_list_repository;
            repository.correct(write, &content, &corrections).await?;
        }
        let data = self.desk.price_list_details(actor, request.ids).await?;
        Ok(CorrectPriceListResponse { data })
    }
}
