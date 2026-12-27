pub mod add;
pub mod change;
pub mod get;
pub mod list;
pub mod list_history;
pub mod list_notices;

use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, clock};
use time::OffsetDateTime;
use uuid::Uuid;

use super::development::DevelopmentDesk;
use crate::application::repositories::traits::UnitRepository;
use crate::enterprise::entities::Unit;

/// A reservation is of a deal, so it also asks for who may change the deal.
const CUSTOMER_WRITE: &str = "customer:write";

#[derive(Debug, Clone)]
pub struct UnitView {
    pub unit: Unit,
    /// Read once, so the situation is of the same instant everywhere.
    pub now: OffsetDateTime,
}

#[derive(Clone)]
pub struct UnitDesk {
    pub development_desk: DevelopmentDesk,
    pub unit_repository: Arc<dyn UnitRepository>,
}

impl UnitDesk {
    async fn find(&self, actor: &Actor, ids: (Uuid, Uuid)) -> Result<UnitView, UseCaseError> {
        let unit = self.unit_repository.find(actor, ids).await?;
        Ok(UnitView {
            unit: unit.ok_or(UseCaseError::NotFound("unit"))?,
            now: clock::now(),
        })
    }
}
