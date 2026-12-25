use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError, clock};
use uuid::Uuid;

use super::{SideRequestDesk, SideRequestDetails, member_of};
use crate::application::audit;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{SideChange, SideRequest};
use crate::enterprise::value_objects::{BelongsTo, SideRequestStatus};

pub struct OpenSideRequestRequest {
    pub property_id: Uuid,
    pub belongs_to: BelongsTo,
}

pub struct OpenSideRequestResponse {
    pub data: SideRequestDetails,
}

pub struct OpenSideRequestUseCase {
    desk: SideRequestDesk,
}

impl OpenSideRequestUseCase {
    pub fn new(desk: SideRequestDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: OpenSideRequestRequest,
    ) -> Result<OpenSideRequestResponse, UseCaseError> {
        actor.require(WRITE)?;
        let who = member_of(actor)?;

        let (desk, property_id) = (&self.desk.property_desk, request.property_id);
        let property = desk.find(actor, property_id).await?.property;
        let listing = property.record().listing.as_ref();
        let listing = listing.ok_or(UseCaseError::NotFound("property"))?;
        let team = self.desk.team(actor.workspace_id()).await?;
        let change = SideChange::ask(who, listing, request.belongs_to, &team)?;
        // One without the data of its owner takes no change.
        property.with_side(change.to)?;

        let request = SideRequest {
            id: Uuid::now_v7(),
            property_id,
            change,
            status: SideRequestStatus::Open,
            created_at: clock::now(),
            answered_at: None,
            answered_by: None,
        };
        let changes = AuditChanges::new().value("side_request", SideRequestStatus::Open.as_str());
        let audit = audit::property_event(actor, AuditAction::Updated, &property, changes)?;
        self.desk
            .side_request_repository
            .open(actor, property.record(), &request, audit)
            .await?;
        let data = self.desk.details(actor, (property_id, request.id)).await?;
        Ok(OpenSideRequestResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;

    #[tokio::test]
    async fn the_captor_and_who_manages_ask_and_the_audit_names_nobody() {
        let scene = Scene::new().await;
        for who in [&scene.bia, &scene.ana] {
            let property = scene.property(&scene.bia, BelongsTo::Captor).await;
            let opened = scene.open(who, property, BelongsTo::Agency).await.unwrap();
            assert_eq!(opened.listed.request.status, SideRequestStatus::Open);
            assert_eq!(opened.captor.as_deref(), Some("Bia"));
            assert_eq!((opened.can_answer, opened.can_cancel), (false, true));
            let event = scene.properties.events().pop().unwrap();
            assert_eq!(event.payload["entity"], "property");
            assert_eq!(event.payload["changes"]["side_request"], "open");
        }
    }

    #[tokio::test]
    async fn who_does_not_see_the_whole_property_is_told_that_it_does_not_exist() {
        let scene = Scene::new().await;
        let property = scene.property(&scene.bia, BelongsTo::Agency).await;
        for (who, expected) in [
            (&scene.caio, 404),
            (&scene.assistant, 404),
            (&scene.elsewhere, 404),
            (&scene.finance, 403),
            (&scene.individual, 403),
        ] {
            let asked = scene.open(who, property, BelongsTo::Captor).await;
            assert_eq!(status(asked), expected);
        }
        let same = scene.open(&scene.bia, property, BelongsTo::Agency).await;
        assert_eq!(status(same), 409);
        let of_ana = scene.property(&scene.ana, BelongsTo::Agency).await;
        let alone = scene.open(&scene.ana, of_ana, BelongsTo::Captor).await;
        let message = alone.unwrap_err().body().error.message;
        assert_eq!(message, "Precisa de outro administrador para responder.");
    }
}
