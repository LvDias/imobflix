use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError, clock};
use uuid::Uuid;

use super::{UnitDesk, UnitView};
use crate::application::audit::unit_event;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{Unit, UnitData};

pub struct AddUnitRequest {
    pub development_id: Uuid,
    pub action_id: Uuid,
    pub data: UnitData,
}

pub struct AddUnitResponse {
    pub data: UnitView,
}

pub struct AddUnitUseCase {
    desk: UnitDesk,
}

impl AddUnitUseCase {
    pub fn new(desk: UnitDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AddUnitRequest,
    ) -> Result<AddUnitResponse, UseCaseError> {
        actor.require(WRITE)?;

        let member_id = self
            .desk
            .development_desk
            .property_desk
            .member_id(actor)
            .await?;
        let today = clock::business_date(clock::now());
        let (workspace_id, development_id) = (actor.workspace_id(), request.development_id);
        let unit = Unit::new(workspace_id, development_id, request.data, today)?;
        let audit = unit_event(actor, AuditAction::Created, &unit, AuditChanges::new())?;
        let repository = &self.desk.unit_repository;
        let id = repository.add(&unit, member_id, request.action_id, audit);
        let id = id.await?;
        let data = self.desk.find(actor, (development_id, id)).await?;
        Ok(AddUnitResponse { data })
    }
}
