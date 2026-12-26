use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use uuid::Uuid;

use super::{
    InvitationToken, ensure_invites_to_own_account, record, send_invitation, workspace_of,
};
use crate::application::gateways::EmailGateway;
use crate::application::ports::Secrets;
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::traits::{
    InvitationRepository, MemberRepository, MembershipRepository, WorkspaceRepository,
};
use crate::application::usecases::require_manager;
use crate::enterprise::entities::{INVITATION_LIFETIME, Invitation, InvitationData};
use crate::enterprise::value_objects::{Email, RateLimit, Role, WorkspaceKind};

pub struct RegisterInvitationRequest {
    pub email: String,
    /// None invites the person to create an account of their own.
    pub role: Option<String>,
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
    pub emails_per_user: RateLimit,
    pub web_url: String,
    pub support_email: Option<Email>,
    pub only_own_account_inviters: Option<Vec<Uuid>>,
}

impl RegisterInvitationUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterInvitationRequest,
    ) -> Result<RegisterInvitationResponse, UseCaseError> {
        let manager = require_manager(actor, self.membership_repository.as_ref()).await?;
        let email = Email::parse(&request.email)?;
        let role = request.role.as_deref().map(Role::parse).transpose()?;
        match role {
            Some(role) => {
                manager.member.ensure_can_assign(role)?;
                manager.workspace_kind.ensure_accepts_role(role)?;
            }
            None if manager.workspace_kind == WorkspaceKind::Agency => {
                return Err(UseCaseError::validation(
                    "kind",
                    "Só uma conta individual convida alguém para criar a própria conta.",
                ));
            }
            None => ensure_invites_to_own_account(
                self.only_own_account_inviters.as_deref(),
                actor.workspace_id(),
            )?,
        }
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
        let created = record(actor, AuditAction::Created, &invitation)?;
        let deleted = record(actor, AuditAction::Deleted, &invitation)?;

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
            self.support_email.as_ref(),
            &workspace,
            &invitation,
            &token,
        )
        .await;
        if let Err(error) = sent {
            self.invitation_repository
                .remove(&invitation, actor.user_id(), &deleted)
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
    use crate::application::usecases::invitation::resend::ResendInvitationRequest;
    use crate::test_support::InvitationFixture;

    fn request(email: &str, role: &str) -> RegisterInvitationRequest {
        RegisterInvitationRequest {
            email: email.into(),
            role: Some(role.into()),
        }
    }

    #[tokio::test]
    async fn a_person_sends_forty_invitations_a_day_across_all_accounts() {
        let fixture = InvitationFixture::new();
        let owner = fixture.members[0].actor(Channel::Web);
        let [second, third] = ["11222333000181", "11444777000161"].map(|document| {
            fixture
                .add_workspace_of(owner.user_id(), document)
                .actor(Channel::Web)
        });
        let send = async |actor: &Actor, number: usize| {
            let request = request(&format!("pessoa{number}@example.com"), "broker");
            fixture.register().handle(actor, request).await
        };
        let of_third = send(&third, 0).await.unwrap().data;
        for number in 1..=20 {
            send(&owner, number).await.unwrap();
        }
        for number in 1..=19 {
            send(&second, number).await.unwrap();
        }

        let refused = send(&third, 1).await.unwrap_err();
        let request = ResendInvitationRequest { id: of_third.id() };
        let not_resent = fixture.resend().handle(&third, request).await.unwrap_err();

        for error in [refused, not_resent] {
            assert!(matches!(error, UseCaseError::DailyLimitReached { .. }));
        }
        assert_eq!(fixture.email_gateway.sent().len(), 40);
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
    async fn an_invitation_to_create_an_account_names_neither_a_role_nor_the_account() {
        let fixture = InvitationFixture::new();
        let request = |email: &str| RegisterInvitationRequest {
            email: email.into(),
            role: None,
        };
        let [owner, admin, broker, finance, assistant] = &fixture.members;
        for (manager, email) in [(owner, "nova@example.com"), (admin, "outra@example.com")] {
            let actor = manager.actor(Channel::Web);
            let sent = fixture.register().handle(&actor, request(email)).await;
            let invitation = sent.unwrap().data;
            assert_eq!(invitation.role(), None);
            let resend = ResendInvitationRequest {
                id: invitation.id(),
            };
            fixture.resend().handle(&actor, resend).await.unwrap();
        }

        let sent = fixture.email_gateway.sent();
        assert!(sent.iter().all(|one| !one.takes_replies));
        assert_eq!(sent.len(), 4);
        for message in sent {
            assert!(message.text.contains("/convite#token="));
            assert!(message.text.contains("não diz quem convidou"));
            assert!(message.text.contains("use o mais recente"));
            assert!(
                message
                    .text
                    .ends_with("\n\nDúvidas? Escreva para suporte@example.com.\n")
            );
            for hidden in ["Conta Inventada", "papel", "Corretor"] {
                assert!(!message.text.contains(hidden), "{hidden}");
            }
        }
        let audit = fixture.store.state().events[0].payload.to_string();
        assert!(audit.contains("own_account") && !audit.contains("role"));

        let agency = fixture.add_workspace_of(owner.user_id(), "11222333000181");
        for (member, status, field) in [
            (&agency, 422, Some("kind")),
            (broker, 403, None),
            (finance, 403, None),
            (assistant, 403, None),
        ] {
            let actor = member.actor(Channel::Web);
            let refused = fixture
                .register()
                .handle(&actor, request("x@example.com"))
                .await;
            let error = refused.unwrap_err();
            assert_eq!(error.status().as_u16(), status);
            assert_eq!(error.body().error.field.as_deref(), field);
        }
        assert_eq!(fixture.email_gateway.sent().len(), 4);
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
