use serde_json::json;
use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError};
use uuid::Uuid;

use super::{SideRequestDesk, SideRequestDetails, member_of};
use crate::application::audit;
use crate::application::repositories::traits::{NO_LONGER_OPEN, PropertyChange};
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::Property;
use crate::enterprise::value_objects::{HistoryKind, SideRequestStatus};

pub struct AcceptSideRequestRequest {
    pub property_id: Uuid,
    pub id: Uuid,
}

pub struct AcceptSideRequestResponse {
    pub data: SideRequestDetails,
}

pub struct AcceptSideRequestUseCase {
    desk: SideRequestDesk,
}

impl AcceptSideRequestUseCase {
    pub fn new(desk: SideRequestDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AcceptSideRequestRequest,
    ) -> Result<AcceptSideRequestResponse, UseCaseError> {
        actor.require(WRITE)?;
        let who = member_of(actor)?;

        let ids = (request.property_id, request.id);
        let (before, request) = self
            .desk
            .find_open(actor, ids, |request| request.change.can_answer(who))
            .await?;
        // Refusing and cancelling do not ask this: one about another captor would stay open for good.
        if !request.change.is_of(before.record().listing.as_ref()) {
            return Err(UseCaseError::Refused(NO_LONGER_OPEN.into()));
        }
        let after = before.with_side(request.change.to)?;
        let side = |property: &Property| {
            let listing = property.record().listing.as_ref();
            listing.map(|listing| listing.belongs_to.as_str())
        };
        let changes = AuditChanges::new()
            .value("belongs_to", json!([side(&before), side(&after)]))
            .value("side_request", SideRequestStatus::Accepted.as_str());
        let audit = audit::property_event(actor, AuditAction::Updated, &after, changes)?;
        let change = PropertyChange {
            kind: HistoryKind::Updated,
            member_id: who.id,
            before,
            after,
            audit,
        };
        self.desk
            .side_request_repository
            .accept(actor, &request, change)
            .await?;
        let data = self.desk.details(actor, ids).await?;
        Ok(AcceptSideRequestResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Scene, status};
    use super::*;
    use crate::application::repositories::traits::HistoryEvent;
    use crate::enterprise::value_objects::{BelongsTo, Section};

    #[tokio::test]
    async fn only_the_other_side_accepts_and_the_property_changes_side() {
        let scene = Scene::new().await;
        for (from, to) in [
            (BelongsTo::Agency, BelongsTo::Captor),
            (BelongsTo::Captor, BelongsTo::Agency),
        ] {
            for (asks, answers) in [(&scene.bia, &scene.ana), (&scene.ana, &scene.bia)] {
                let property = scene.property(&scene.bia, from).await;
                let opened = scene.open(asks, property, to).await.unwrap();
                let id = opened.listed.request.id;
                assert_eq!(status(scene.accept(asks, property, id).await), 403);
                assert_eq!(status(scene.accept(&scene.caio, property, id).await), 404);
                let other = scene.property(&scene.bia, from).await;
                assert_eq!(status(scene.accept(answers, other, id).await), 404);

                let accepted = scene.accept(answers, property, id).await.unwrap();
                let request = &accepted.listed.request;
                assert_eq!(request.status, SideRequestStatus::Accepted);
                assert_eq!(request.answered_by, answers.agency_member_id());
                assert!(!accepted.can_answer && !accepted.can_cancel);
                let listing = scene.listing(property).await;
                assert_eq!(listing.belongs_to, to);
                assert_eq!(listing.captor_member_id, scene.bia.agency_member_id());
                let history = scene.properties.history(scene.ana.workspace_id(), property);
                let changed = HistoryEvent::Updated(vec![Section::Side]);
                assert_eq!(history[0].event, changed);
                let changes = scene.properties.events().pop().unwrap().payload["changes"].clone();
                assert_eq!(changes["belongs_to"], json!([from.as_str(), to.as_str()]));
                assert_eq!(changes["side_request"], "accepted");

                let again = scene.accept(answers, property, id).await;
                let message = again.unwrap_err().body().error.message;
                assert_eq!(message, "Este pedido não vale mais.");
            }
        }
    }
}
