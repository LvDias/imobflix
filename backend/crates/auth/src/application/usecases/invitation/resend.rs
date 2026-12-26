use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError, clock};
use uuid::Uuid;

use super::{InvitationToken, ensure_invites_to_own_account, send_invitation, workspace_of};
use crate::application::gateways::EmailGateway;
use crate::application::ports::Secrets;
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::{
    InvitationRepository, MembershipRepository, WorkspaceRepository,
};
use crate::application::usecases::require_manager;
use crate::enterprise::entities::Invitation;
use crate::enterprise::value_objects::{Email, RateLimit};

pub struct ResendInvitationRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct ResendInvitationResponse {
    pub data: Invitation,
}

pub struct ResendInvitationUseCase {
    pub invitation_repository: Arc<dyn InvitationRepository>,
    pub membership_repository: Arc<dyn MembershipRepository>,
    pub workspace_repository: Arc<dyn WorkspaceRepository>,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub secrets: Arc<dyn Secrets>,
    pub rate_limiter: Arc<RateLimiter>,
    pub emails_per_workspace: RateLimit,
    pub emails_per_user: RateLimit,
    pub web_url: String,
    pub support_email: Option<Email>,
    pub only_own_account_inviters: Option<Vec<Uuid>>,
}

impl ResendInvitationUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        request: ResendInvitationRequest,
    ) -> Result<ResendInvitationResponse, UseCaseError> {
        let manager = require_manager(actor, self.membership_repository.as_ref()).await?;
        let workspace_id = actor.workspace_id();
        let before = self
            .invitation_repository
            .find_pending(workspace_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("invitation"))?;
        match before.role() {
            Some(role) => manager.member.ensure_can_assign(role)?,
            None => ensure_invites_to_own_account(
                self.only_own_account_inviters.as_deref(),
                workspace_id,
            )?,
        }
        let workspace = workspace_of(self.workspace_repository.as_ref(), workspace_id).await?;

        let now = clock::now();
        let token = InvitationToken::generate(self.secrets.as_ref(), before.id())?;
        let after = before.renewed(token.hash(self.secrets.as_ref()), now);
        let event = AuditEntry::new(
            actor,
            AuditAction::Updated,
            "invitation",
            after.id(),
            AuditChanges::new().changed("link"),
        )
        .into_event(workspace_id)?;

        let reservation = self
            .rate_limiter
            .reserve(
                &[
                    (self.emails_per_workspace, &workspace_id.to_string()),
                    (self.emails_per_user, &actor.user_id().to_string()),
                ],
                now,
            )
            .await?;
        if !self
            .invitation_repository
            .renew(&before, &after, actor.user_id(), &event)
            .await?
        {
            self.rate_limiter.release(reservation).await?;
            return Err(UseCaseError::Conflict(
                "invitation changed meanwhile".into(),
            ));
        }
        let sent = send_invitation(
            self.email_gateway.as_ref(),
            &self.web_url,
            self.support_email.as_ref(),
            &workspace,
            &after,
            &token,
        )
        .await;
        if let Err(error) = sent {
            self.rate_limiter.release(reservation).await?;
            return Err(error);
        }

        Ok(ResendInvitationResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;

    use super::*;
    use crate::test_support::InvitationFixture;

    #[tokio::test]
    async fn resending_replaces_the_link_and_counts_in_the_daily_limit() {
        let fixture = InvitationFixture::new();
        let owner = fixture.members[0].actor(Channel::Web);
        let first = fixture.invite("nova@example.com", "broker").await;
        let old_token = fixture.last_token();
        let resend = fixture.resend();
        let request = || ResendInvitationRequest { id: first.id() };

        let renewed = resend.handle(&owner, request()).await.unwrap().data;

        assert_eq!(renewed.id(), first.id());
        assert!(renewed.expires_at() >= first.expires_at());
        assert!(!old_token.matches(fixture.secrets.as_ref(), renewed.token_hash()));
        assert!(
            fixture
                .last_token()
                .matches(fixture.secrets.as_ref(), renewed.token_hash())
        );
        for _ in 0..18 {
            resend.handle(&owner, request()).await.unwrap();
        }
        let before = fixture.store.state().invitations.clone();
        assert!(matches!(
            resend.handle(&owner, request()).await,
            Err(UseCaseError::DailyLimitReached { .. })
        ));
        assert_eq!(fixture.store.state().invitations, before);
        assert_eq!(fixture.email_gateway.sent().len(), 20);
    }

    #[tokio::test]
    async fn an_admin_does_not_resend_a_finance_invitation_and_a_missing_one_is_404() {
        let fixture = InvitationFixture::new();
        let invitation = fixture.invite("nova@example.com", "finance").await;
        let resend = fixture.resend();
        for (member, id, status) in [
            (1, invitation.id(), 403),
            (2, invitation.id(), 403),
            (0, Uuid::now_v7(), 404),
        ] {
            let actor = fixture.members[member].actor(Channel::Web);
            let error = resend
                .handle(&actor, ResendInvitationRequest { id })
                .await
                .unwrap_err();
            assert_eq!(error.status().as_u16(), status);
        }
    }
}
