use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, Storage, UseCaseError};
use uuid::Uuid;

use super::change::of_role;
use super::{RentalDesk, property_move};
use crate::application::audit::rental_event;
use crate::application::usecases::document::erase_file;
use crate::application::usecases::property::{MANAGE, require_documents};
use crate::enterprise::value_objects::{RentalRole, Status};

pub struct RemoveRentalRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub version: i64,
}

/// For a rental registered by mistake. Nothing undoes it.
pub struct RemoveRentalUseCase {
    desk: RentalDesk,
    storage: Arc<dyn Storage>,
}

impl RemoveRentalUseCase {
    pub fn new(desk: RentalDesk, storage: Arc<dyn Storage>) -> Self {
        Self { desk, storage }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveRentalRequest,
    ) -> Result<(), UseCaseError> {
        require_documents(actor)?;
        actor.require(MANAGE)?;

        let workspace_id = actor.workspace_id();
        let property_desk = &self.desk.property_desk;
        let property = property_desk.find(actor, request.property_id).await?;
        let property = property.property;
        let rental = self
            .desk
            .rental_repository
            .find(workspace_id, request.property_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("property rental"))?;
        if rental.record().version != request.version {
            return Err(UseCaseError::Conflict("property rental".into()));
        }

        let version = property.record().version;
        let after = match rental.record().ending {
            None => property.with_rental(version, Status::OffMarket)?,
            // Also in a property that lost the data of its owner: a mistake holds nobody for 5 years.
            Some(_) => property.removed(version)?,
        };
        // The audit is all that is left of it.
        let mut changes = AuditChanges::new();
        for role in RentalRole::ALL {
            let ids = of_role(&rental, *role);
            if !ids.is_empty() {
                let ids: Vec<_> = ids.iter().map(Uuid::to_string).collect();
                changes = changes.value(&format!("removed_{}_ids", role.as_str()), ids);
            }
        }
        let audit = rental_event(actor, AuditAction::Deleted, &rental, changes)?;
        let property = property_move(actor, property, after)?;
        let member_id = property_desk.member_id(actor).await?;
        let keys = self
            .desk
            .rental_repository
            .remove(&rental, property, member_id, audit)
            .await?;
        for key in &keys {
            erase_file(self.storage.as_ref(), workspace_id, key).await;
        }
        Ok(())
    }
}
