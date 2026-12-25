use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{SideRequestDesk, SideRequestDetails, member_of};
use crate::application::audit;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::SideRequest;
use crate::enterprise::value_objects::SideRequestStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    /// By who could accept it.
    Refuse,
    /// By who asked.
    Cancel,
}

pub struct CloseSideRequestRequest {
    pub property_id: Uuid,
    pub id: Uuid,
    pub closing: Closing,
}

pub struct CloseSideRequestResponse {
    pub data: SideRequestDetails,
}

pub struct CloseSideRequestUseCase {
    desk: SideRequestDesk,
}

impl CloseSideRequestUseCase {
    pub fn new(desk: SideRequestDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CloseSideRequestRequest,
    ) -> Result<CloseSideRequestResponse, UseCaseError> {
        actor.require(WRITE)?;
        let who = member_of(actor)?;

        let (ids, closing) = ((request.property_id, request.id), request.closing);
        let may = |request: &SideRequest| match closing {
            Closing::Refuse => request.change.can_answer(who),
            Closing::Cancel => request.change.can_cancel(who),
        };
        let (property, request) = self.desk.find_open(actor, ids, may).await?;
        let status = match closing {
            Closing::Refuse => SideRequestStatus::Refused,
            Closing::Cancel => SideRequestStatus::Cancelled,
        };
        let changes = AuditChanges::new().value("side_request", status.as_str());
        let audit = audit::property_event(actor, AuditAction::Updated, &property, changes)?;
        self.desk
            .side_request_repository
            .close(actor, property.record(), &request, status, audit)
            .await?;
        let data = self.desk.details(actor, ids).await?;
        Ok(CloseSideRequestResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;
    use crate::enterprise::value_objects::BelongsTo;

    #[tokio::test]
    async fn who_answers_refuses_and_who_asked_cancels() {
        let scene = Scene::new().await;
        let (ana, bia) = (&scene.ana, &scene.bia);
        for (closing, closes, other, expected) in [
            (Closing::Refuse, ana, bia, SideRequestStatus::Refused),
            (Closing::Cancel, bia, ana, SideRequestStatus::Cancelled),
        ] {
            let property = scene.property(bia, BelongsTo::Agency).await;
            let opened = scene.open(bia, property, BelongsTo::Captor).await.unwrap();
            let id = opened.listed.request.id;
            assert_eq!(status(scene.close(other, property, id, closing).await), 403);
            let caio = scene.close(&scene.caio, property, id, closing).await;
            assert_eq!(status(caio), 404);
            let closed = scene.close(closes, property, id, closing).await.unwrap();
            assert_eq!(closed.listed.request.status, expected);
            let listing = scene.listing(property).await;
            assert_eq!(listing.belongs_to, BelongsTo::Agency);
            let changes = scene.properties.events().pop().unwrap().payload["changes"].clone();
            assert_eq!(changes["side_request"], expected.as_str());
            assert_eq!(status(scene.accept(ana, property, id).await), 409);
        }
    }
}
