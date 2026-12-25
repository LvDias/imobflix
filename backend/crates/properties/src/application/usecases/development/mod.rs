pub mod changes;
pub mod get;
pub mod list;
pub mod list_developers;
pub mod list_history;
pub mod list_places;
pub mod list_removed;
pub mod register;
pub mod remove;
pub mod rename_developer;
pub mod restore;
pub mod update;

#[cfg(test)]
pub mod scene;

use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, Storage, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use super::property::{MANAGE, PropertyDesk, WRITE};
use crate::application::repositories::traits::{
    DevelopmentRepository, FloorPlanRepository, PriceListRepository, SameName, StoredDevelopment,
};
use crate::enterprise::entities::{Development, PricedPlan};

#[derive(Debug, Clone)]
pub struct DevelopmentDetails {
    pub stored: StoredDevelopment,
    pub today: Date,
    pub can_manage: bool,
    pub shows_private_notes: bool,
    /// Of who is still in the account.
    pub names: HashMap<Uuid, String>,
}

/// Another one of the account has the same name in the same city, and nobody confirmed yet.
#[derive(Debug, Clone)]
pub enum DevelopmentAttempt {
    Saved(Box<DevelopmentDetails>),
    SameName(SameName),
}

#[derive(Clone)]
pub struct DevelopmentDesk {
    pub property_desk: PropertyDesk,
    pub development_repository: Arc<dyn DevelopmentRepository>,
    pub floor_plan_repository: Arc<dyn FloorPlanRepository>,
    pub price_list_repository: Arc<dyn PriceListRepository>,
    pub storage: Arc<dyn Storage>,
}

impl DevelopmentDesk {
    pub async fn find(&self, actor: &Actor, id: Uuid) -> Result<StoredDevelopment, UseCaseError> {
        let today = clock::business_date(clock::now());
        self.development_repository
            .find(actor.workspace_id(), id, today)
            .await?
            .ok_or(UseCaseError::NotFound("development"))
    }

    pub async fn find_floor_plan(
        &self,
        actor: &Actor,
        ids: (Uuid, Uuid),
    ) -> Result<(Development, PricedPlan), UseCaseError> {
        let found = self.find(actor, ids.0).await?;
        let mut plans = found.floor_plans.into_iter();
        let plan = plans.find(|plan| plan.floor_plan.record().id == ids.1);
        let plan = plan.ok_or(UseCaseError::NotFound("floor plan"))?;
        Ok((found.development, plan))
    }

    async fn details(&self, actor: &Actor, id: Uuid) -> Result<DevelopmentDetails, UseCaseError> {
        let stored = self.find(actor, id).await?;
        let member_id = self.property_desk.member_id(actor).await?;
        Ok(DevelopmentDetails {
            today: clock::business_date(clock::now()),
            can_manage: can_manage(actor, member_id, &stored.development),
            shows_private_notes: actor.require(WRITE).is_ok(),
            names: self.property_desk.names(actor.workspace_id()).await?,
            stored,
        })
    }
}

pub fn can_manage(actor: &Actor, member_id: Uuid, development: &Development) -> bool {
    actor.require(WRITE).is_ok()
        && (actor.require(MANAGE).is_ok()
            || development.record().registered_by_member_id == member_id)
}
