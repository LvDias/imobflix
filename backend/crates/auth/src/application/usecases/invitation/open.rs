use std::sync::Arc;

use shared_kernel::{UseCaseError, clock};
use uuid::Uuid;

use super::{InvitationToken, workspace_of};
use crate::application::ports::Secrets;
use crate::application::repositories::traits::{
    InvitationRepository, UserRepository, WorkspaceRepository,
};
use crate::enterprise::entities::{Invitation, User, Workspace};

pub struct OpenInvitationRequest {
    pub token: InvitationToken,
    pub user_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvitationViewer {
    SignedOut,
    Recipient,
    OtherEmail,
}

#[derive(Debug)]
pub struct OpenedInvitation {
    pub invitation: Invitation,
    pub workspace: Workspace,
    pub viewer: InvitationViewer,
}

#[derive(Debug)]
pub struct OpenInvitationResponse {
    pub data: OpenedInvitation,
}

pub struct OpenInvitationUseCase {
    pub invitation_repository: Arc<dyn InvitationRepository>,
    pub workspace_repository: Arc<dyn WorkspaceRepository>,
    pub user_repository: Arc<dyn UserRepository>,
    pub secrets: Arc<dyn Secrets>,
}

impl OpenInvitationUseCase {
    pub async fn handle(
        &self,
        request: OpenInvitationRequest,
    ) -> Result<OpenInvitationResponse, UseCaseError> {
        let invalid = || UseCaseError::NotFound("invitation");
        let id = request.token.invitation_id().ok_or_else(invalid)?;
        let invitation = self
            .invitation_repository
            .find_pending_in_any_workspace(id)
            .await?
            .filter(|invitation| {
                request
                    .token
                    .matches(self.secrets.as_ref(), invitation.token_hash())
                    && !invitation.is_expired(clock::now())
            })
            .ok_or_else(invalid)?;
        let workspace = workspace_of(
            self.workspace_repository.as_ref(),
            invitation.workspace_id(),
        )
        .await?;
        let viewer = match request.user_id {
            None => InvitationViewer::SignedOut,
            Some(user_id) => self
                .user_repository
                .find_by_id(user_id)
                .await?
                .filter(|user| is_recipient(user, &invitation))
                .map_or(InvitationViewer::OtherEmail, |_| {
                    InvitationViewer::Recipient
                }),
        };

        Ok(OpenInvitationResponse {
            data: OpenedInvitation {
                invitation,
                workspace,
                viewer,
            },
        })
    }
}

fn is_recipient(user: &User, invitation: &Invitation) -> bool {
    user.is_email_verified()
        && user.is_phone_verified()
        && user.email().normalized() == invitation.email().normalized()
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;

    use super::*;
    use crate::application::usecases::invitation::resend::ResendInvitationRequest;
    use crate::test_support::InvitationFixture;

    #[tokio::test]
    async fn opening_shows_the_invitation_to_whoever_has_the_link_and_uses_nothing_up() {
        let fixture = InvitationFixture::new();
        fixture.invite("Nova@Example.com", "broker").await;
        let recipient = fixture.add_user("nova@example.com", true);
        let unverified = fixture.add_user("nova@example.com", false);
        let other = fixture.add_user("outra@example.com", true);

        for (user_id, viewer) in [
            (None, InvitationViewer::SignedOut),
            (Some(recipient), InvitationViewer::Recipient),
            (Some(unverified), InvitationViewer::OtherEmail),
            (Some(other), InvitationViewer::OtherEmail),
            (Some(Uuid::now_v7()), InvitationViewer::OtherEmail),
        ] {
            let opened = fixture
                .open(fixture.last_token(), user_id)
                .await
                .unwrap()
                .data;
            assert_eq!(opened.viewer, viewer);
            assert_eq!(opened.workspace.name(), "Conta Inventada");
        }
    }

    #[tokio::test]
    async fn every_unusable_link_gets_the_same_404() {
        let fixture = InvitationFixture::new();
        let invitation = fixture.invite("nova@example.com", "broker").await;
        let replaced = fixture.last_token();
        fixture
            .resend()
            .handle(
                &fixture.members[0].actor(Channel::Web),
                ResendInvitationRequest {
                    id: invitation.id(),
                },
            )
            .await
            .unwrap();
        let unknown = InvitationToken::generate(fixture.secrets.as_ref(), Uuid::now_v7()).unwrap();
        for token in [replaced, unknown, InvitationToken::received("x".into())] {
            let error = fixture.open(token, None).await.unwrap_err();
            assert!(matches!(error, UseCaseError::NotFound("invitation")));
        }

        assert!(fixture.open(fixture.last_token(), None).await.is_ok());
        fixture.expire_invitations();
        assert!(fixture.open(fixture.last_token(), None).await.is_err());
    }
}
