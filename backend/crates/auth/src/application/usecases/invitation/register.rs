use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError, clock};
use uuid::Uuid;

use super::{InvitationToken, send_invitation, workspace_of};
use crate::application::gateways::EmailGateway;
use crate::application::ports::Secrets;
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::{
    InvitationRepository, MemberRepository, MembershipRepository, WorkspaceRepository,
};
use crate::application::usecases::require_manager;
use crate::enterprise::entities::{INVITATION_LIFETIME, Invitation, InvitationData};
use crate::enterprise::value_objects::{Email, RateLimit, Role};

pub struct RegisterInvitationRequest {
    pub email: String,
    pub role: String,
}

#[derive(Debug)]
pub struct RegisterInvitationResponse {
    pub data: Invitation,
}

pub struct RegisterInvitationUseCase {
    pub invitation_repository: Arc<dyn InvitationRepository>,
    pub member_repository: Arc<dyn MemberRepository>,
    pub membership_repository: Arc<dyn MembershipRepository>,
    pub workspace_repository: Arc<dyn WorkspaceRepository>,
    pub email_gateway: Arc<dyn EmailGateway>,
    pub secrets: Arc<dyn Secrets>,
    pub rate_limiter: Arc<RateLimiter>,
    pub emails_per_workspace: RateLimit,
    pub web_url: String,
}

impl RegisterInvitationUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterInvitationRequest,
    ) -> Result<RegisterInvitationResponse, UseCaseError> {
        let manager = require_manager(actor, self.membership_repository.as_ref()).await?;
        let email = Email::parse(&request.email)?;
        let role = Role::parse(&request.role)?;
        manager.member.ensure_can_assign(role)?;
        manager.workspace_kind.ensure_accepts_role(role)?;
        let workspace_id = actor.workspace_id();
        let workspace = workspace_of(self.workspace_repository.as_ref(), workspace_id).await?;
        if self
            .member_repository
            .has_email(workspace_id, &email)
            .await?
        {
            return Err(UseCaseError::validation(
                "email",
                "Esta pessoa já é membro da conta.",
            ));
        }

        let now = clock::now();
        let id = Uuid::now_v7();
        let token = InvitationToken::generate(self.secrets.as_ref(), id)?;
        let invitation = Invitation::restore(
            id,
            InvitationData {
                workspace_id,
                email,
                role,
                token_hash: token.hash(self.secrets.as_ref()),
                invited_by: actor.user_id(),
                created_at: now,
                expires_at: now + INVITATION_LIFETIME,
            },
        );
        let audit = |action| {
            AuditEntry::new(
                actor,
                action,
                "invitation",
                id,
                AuditChanges::new()
                    .masked("email", invitation.email().address())
                    .value("role", role.as_str()),
            )
            .into_event(workspace_id)
        };
        let created = audit(AuditAction::Created)?;
        let deleted = audit(AuditAction::Deleted)?;

        let reservation = self
            .rate_limiter
            .reserve(
                &[(self.emails_per_workspace, &workspace_id.to_string())],
                now,
            )
            .await?;
        if !self
            .invitation_repository
            .insert(&invitation, &created)
            .await?
        {
            self.rate_limiter.release(reservation).await?;
            return Err(UseCaseError::validation(
                "email",
                "Já existe um convite pendente para este e-mail.",
            ));
        }
        let sent = send_invitation(
            self.email_gateway.as_ref(),
            &self.web_url,
            &workspace,
            &invitation,
            &token,
        )
        .await;
        if let Err(error) = sent {
            self.invitation_repository
                .remove(&invitation, &deleted)
                .await?;
            self.rate_limiter.release(reservation).await?;
            return Err(error);
        }

        Ok(RegisterInvitationResponse { data: invitation })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;

    use super::*;
    use crate::test_support::InvitationFixture;

    fn request(email: &str, role: &str) -> RegisterInvitationRequest {
        RegisterInvitationRequest {
            email: email.into(),
            role: role.into(),
        }
    }

    #[tokio::test]
    async fn the_invitation_lasts_seven_days_and_only_the_email_carries_the_token() {
        let fixture = InvitationFixture::new();
        let owner = fixture.members[0].actor(Channel::Web);

        let invitation = fixture
            .register()
            .handle(&owner, request("Nova@example.com", "assistant"))
            .await
            .unwrap()
            .data;

        assert_eq!(
            invitation.expires_at() - invitation.created_at(),
            INVITATION_LIFETIME
        );
        let token = fixture.last_token();
        assert!(token.matches(fixture.secrets.as_ref(), invitation.token_hash()));
        let message = fixture.email_gateway.sent().remove(0);
        assert_eq!(message.to, "Nova@example.com");
        assert!(message.text.contains("Assistente"));
        assert!(
            message
                .text
                .contains("https://imobflix.example/convite#token=")
        );
        let events = format!("{:?}", fixture.store.state().events);
        assert!(!events.contains(token.as_str()) && !events.contains("Nova"));
        assert!(!format!("{invitation:?}").contains(token.as_str()));
    }

    #[tokio::test]
    async fn refusals_send_nothing() {
        let fixture = InvitationFixture::new();
        let register = fixture.register();
        let [owner, admin, broker, finance, assistant] = &fixture.members;
        register
            .handle(
                &owner.actor(Channel::Web),
                request("ana.silva@gmail.com", "broker"),
            )
            .await
            .unwrap();

        for (manager, email, role, status, field) in [
            (owner, "x@example.com", "owner", 422, Some("role")),
            (owner, "x@example.com", "", 422, Some("role")),
            (owner, "x", "broker", 422, Some("email")),
            (owner, "Broker@example.com", "broker", 422, Some("email")),
            (
                admin,
                "anasilva+x@gmail.com",
                "assistant",
                422,
                Some("email"),
            ),
            (admin, "x@example.com", "finance", 403, None),
            (broker, "x@example.com", "assistant", 403, None),
            (finance, "x@example.com", "assistant", 403, None),
            (assistant, "x@example.com", "assistant", 403, None),
        ] {
            let error = register
                .handle(&manager.actor(Channel::Web), request(email, role))
                .await
                .unwrap_err();
            assert_eq!(error.status().as_u16(), status, "{email} {role}");
            assert_eq!(error.body().error.field.as_deref(), field);
        }
        assert_eq!(fixture.email_gateway.sent().len(), 1);
        assert_eq!(fixture.store.state().events.len(), 1);
    }

    #[tokio::test]
    async fn a_refused_send_leaves_no_invitation_and_does_not_count() {
        let fixture = InvitationFixture::new();
        let owner = fixture.members[0].actor(Channel::Web);
        let register = fixture.register();
        fixture.email_gateway.refuse(true);
        for _ in 0..25 {
            let error = register
                .handle(&owner, request("x@example.com", "broker"))
                .await
                .unwrap_err();
            assert_eq!(error.status().as_u16(), 502);
        }
        assert!(fixture.store.state().invitations.is_empty());

        fixture.email_gateway.refuse(false);
        for index in 0..20 {
            register
                .handle(
                    &owner,
                    request(&format!("pessoa{index}@example.com"), "broker"),
                )
                .await
                .unwrap();
        }
        let blocked = register
            .handle(&owner, request("x@example.com", "broker"))
            .await;
        assert!(matches!(
            blocked,
            Err(UseCaseError::DailyLimitReached { .. })
        ));
        assert_eq!(fixture.store.state().invitations.len(), 20);
    }
}
