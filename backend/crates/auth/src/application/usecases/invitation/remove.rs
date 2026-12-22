use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::InvitationRepository;
use crate::enterprise::entities::Invitation;

pub struct RemoveInvitationRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct RemoveInvitationResponse {
    pub data: Invitation,
}

pub struct RemoveInvitationUseCase {
    invitation_repository: Arc<dyn InvitationRepository>,
}

impl RemoveInvitationUseCase {
    pub fn new(invitation_repository: Arc<dyn InvitationRepository>) -> Self {
        Self {
            invitation_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveInvitationRequest,
    ) -> Result<RemoveInvitationResponse, UseCaseError> {
        actor.require("member:write")?;
        let invitation = self
            .invitation_repository
            .find_pending(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invitation"))?;

        let event = AuditEntry::new(
            actor,
            AuditAction::Deleted,
            "invitation",
            invitation.id(),
            AuditChanges::new()
                .masked("email", invitation.email().address())
                .value("role", invitation.role().as_str()),
        )
        .into_event(actor.workspace_id())?;
        if !self
            .invitation_repository
            .remove(&invitation, &event)
            .await?
        {
            return Err(UseCaseError::Conflict(
                "invitation changed meanwhile".into(),
            ));
        }

        Ok(RemoveInvitationResponse { data: invitation })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;

    use super::*;
    use crate::test_support::InvitationFixture;

    #[tokio::test]
    async fn managers_cancel_an_invitation_once() {
        let fixture = InvitationFixture::new();
        let id = fixture.invite("nova@example.com", "broker").await.id();
        let use_case = RemoveInvitationUseCase::new(fixture.store.clone());
        for (member, status) in [(2, 403), (3, 403), (4, 403), (1, 200), (1, 404)] {
            let actor = fixture.members[member].actor(Channel::Web);
            let response = use_case
                .handle(&actor, RemoveInvitationRequest { id })
                .await;
            let found = response.map_or_else(|error| error.status().as_u16(), |_| 200);
            assert_eq!(found, status);
        }
        assert!(fixture.store.state().invitations.is_empty());
    }
}
