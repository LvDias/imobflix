pub mod accept;
pub mod close;
pub mod list;
pub mod open;
#[cfg(test)]
pub mod scene;

use std::collections::HashMap;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::property::{MANAGE, PropertyDesk, READ_DOCUMENTS};
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::{
    ListedSideRequest, NO_LONGER_OPEN, SideRequestRepository,
};
use crate::enterprise::entities::{Property, SideRequest, TeamMember};
use crate::enterprise::value_objects::SideRequestStatus;

/// One with the names, and what who reads it may do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideRequestDetails {
    pub listed: ListedSideRequest,
    pub captor: Option<String>,
    pub requested_by: Option<String>,
    pub answered_by: Option<String>,
    pub can_answer: bool,
    pub can_cancel: bool,
}

#[derive(Clone)]
pub struct SideRequestDesk {
    pub property_desk: PropertyDesk,
    pub side_request_repository: Arc<dyn SideRequestRepository>,
    pub member_directory: Arc<dyn MemberDirectory>,
}

/// Only an agency has sides.
fn member_of(actor: &Actor) -> Result<TeamMember, UseCaseError> {
    let id = actor.agency_member_id().ok_or(UseCaseError::Forbidden)?;
    Ok(TeamMember {
        id,
        is_manager: actor.require(MANAGE).is_ok(),
    })
}

impl SideRequestDesk {
    /// Who captures, and so who may have a property of their own or answer for the agency.
    async fn team(&self, workspace_id: Uuid) -> Result<Vec<TeamMember>, UseCaseError> {
        let managers = self.member_directory.list_with(workspace_id, MANAGE);
        let managers = managers.await?;
        let captors = self
            .member_directory
            .list_with(workspace_id, READ_DOCUMENTS);
        let team = captors.await?.into_iter().map(|id| TeamMember {
            id,
            is_manager: managers.contains(&id),
        });
        Ok(team.collect())
    }

    /// One that is still open, of a property that the actor sees everything of and that is as it was when it was asked.
    async fn find_open(
        &self,
        actor: &Actor,
        (property_id, id): (Uuid, Uuid),
        may: impl Fn(&SideRequest) -> bool,
    ) -> Result<(Property, SideRequest), UseCaseError> {
        let property = self.property_desk.find(actor, property_id).await?.property;
        let workspace_id = actor.workspace_id();
        let found = self
            .side_request_repository
            .find(workspace_id, property_id, id)
            .await?;
        let request = found.ok_or(UseCaseError::NotFound("side_request"))?.request;
        if !may(&request) {
            return Err(UseCaseError::Forbidden);
        }
        let listing = property.record().listing.as_ref();
        if request.status != SideRequestStatus::Open || !request.change.is_of(listing) {
            return Err(UseCaseError::Refused(NO_LONGER_OPEN.into()));
        }
        Ok((property, request))
    }

    async fn details(
        &self,
        actor: &Actor,
        (property_id, id): (Uuid, Uuid),
    ) -> Result<SideRequestDetails, UseCaseError> {
        let workspace_id = actor.workspace_id();
        let found = self
            .side_request_repository
            .find(workspace_id, property_id, id)
            .await?;
        let listed = found.ok_or(UseCaseError::NotFound("side_request"))?;
        let names = self.property_desk.names(workspace_id).await?;
        Ok(named(listed, &names, Some(member_of(actor)?)))
    }
}

fn named(
    listed: ListedSideRequest,
    names: &HashMap<Uuid, String>,
    who: Option<TeamMember>,
) -> SideRequestDetails {
    let (request, change) = (&listed.request, &listed.request.change);
    let who = who.filter(|_| request.status == SideRequestStatus::Open);
    let name = |id: Uuid| names.get(&id).cloned();
    SideRequestDetails {
        captor: name(change.captor_member_id),
        requested_by: name(change.requested_by),
        answered_by: request.answered_by.and_then(name),
        can_answer: who.is_some_and(|who| change.can_answer(who)),
        can_cancel: who.is_some_and(|who| change.can_cancel(who)),
        listed,
    }
}
