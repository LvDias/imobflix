use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError, clock};
use uuid::Uuid;

use super::{CUSTOMER_WRITE, UnitDesk, UnitView};
use crate::application::audit::{reservation_event, unit_event};
use crate::application::repositories::traits::UnitChange;
use crate::application::usecases::development::can_manage;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::UnitAction;

pub struct ChangeUnitRequest {
    /// Of the development and of the unit.
    pub ids: (Uuid, Uuid),
    pub version: i64,
    pub action: UnitAction,
    /// Only asked by a reservation in a development whose registration was not typed.
    pub accepts_missing_registration: bool,
}

pub struct ChangeUnitResponse {
    pub data: UnitView,
}

/// Everything that happens to a unit after it was added: one version, and the same locks.
pub struct ChangeUnitUseCase {
    desk: UnitDesk,
}

impl ChangeUnitUseCase {
    pub fn new(desk: UnitDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ChangeUnitRequest,
    ) -> Result<ChangeUnitResponse, UseCaseError> {
        actor.require(WRITE)?;
        let ChangeUnitRequest {
            ids,
            version,
            action,
            accepts_missing_registration,
        } = request;
        let is_of_reservation = matches!(
            action,
            UnitAction::Reserve { .. } | UnitAction::Renew(_) | UnitAction::Release
        );
        if is_of_reservation {
            actor.require(CUSTOMER_WRITE)?;
        }

        let development = self
            .desk
            .development_desk
            .find(actor, ids.0)
            .await?
            .development;
        let member_id = self
            .desk
            .development_desk
            .property_desk
            .member_id(actor)
            .await?;
        let is_managed = matches!(action, UnitAction::Remove | UnitAction::Restore);
        if is_managed && !can_manage(actor, member_id, &development) {
            return Err(UseCaseError::Forbidden);
        }
        let lacks_registration = development.data().registration_number.is_none();
        if matches!(action, UnitAction::Reserve { .. })
            && lacks_registration
            && !accepts_missing_registration
        {
            return Err(UseCaseError::validation(
                "accepts_missing_registration",
                "Confirme que você já conferiu a reserva com a construtora.",
            ));
        }

        let unit = self.desk.find(actor, ids).await?.unit;
        let audit = match &action {
            _ if is_of_reservation => reservation_event(actor, &unit, &action)?,
            UnitAction::Change(data) => {
                let changed = unit.record().data.changed_fields(data);
                let changes = changed
                    .iter()
                    .fold(AuditChanges::new(), |changes, field| changes.changed(field));
                unit_event(actor, AuditAction::Updated, &unit, changes)?
            }
            UnitAction::Remove => {
                unit_event(actor, AuditAction::Deleted, &unit, AuditChanges::new())?
            }
            _ => {
                let changes = AuditChanges::new().changed(action.kind().as_str());
                unit_event(actor, AuditAction::Updated, &unit, changes)?
            }
        };
        let change = UnitChange {
            ids,
            version,
            action,
            actor: actor.clone(),
            member_id,
            at: clock::now(),
            audit,
        };
        self.desk.unit_repository.save(change).await?;
        let data = self.desk.find(actor, ids).await?;
        Ok(ChangeUnitResponse { data })
    }
}
