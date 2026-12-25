use std::sync::Arc;

use shared_kernel::{
    AuditAction, AuditChanges, AuditEntry, Channel, SignedInUser, UseCaseError, clock,
};
use uuid::Uuid;

use super::InvitationToken;
use super::open::{InvitationViewer, OpenInvitationRequest, OpenInvitationUseCase, already_member};
use crate::application::repositories::traits::{
    Acceptance, InvitationRepository, MembershipRepository,
};
use crate::application::usecases::agency_rule::{RuleAnswer, ensure_answers, rule_changed};
use crate::enterprise::entities::{
    Member, MemberData, RULE_TEXT_VERSION, RuleAcceptance, Workspace,
};
use crate::enterprise::value_objects::{Role, WorkspaceKind};

pub struct AcceptInvitationRequest {
    pub token: InvitationToken,
    pub shown_invitation_id: Option<Uuid>,
    pub rule: Option<RuleAnswer>,
    pub channel: Channel,
}

#[derive(Debug)]
pub struct JoinedWorkspace {
    pub workspace: Workspace,
    pub role: Role,
}

#[derive(Debug)]
pub struct AcceptInvitationResponse {
    pub data: JoinedWorkspace,
}

pub struct AcceptInvitationUseCase {
    pub open: Arc<OpenInvitationUseCase>,
    pub invitation_repository: Arc<dyn InvitationRepository>,
    pub membership_repository: Arc<dyn MembershipRepository>,
}

impl AcceptInvitationUseCase {
    pub async fn handle(
        &self,
        user: SignedInUser,
        request: AcceptInvitationRequest,
    ) -> Result<AcceptInvitationResponse, UseCaseError> {
        let shown = request.shown_invitation_id;
        if shown.is_some() && shown != request.token.invitation_id() {
            return Err(UseCaseError::InvitationChanged);
        }
        let opened = self
            .open
            .handle(OpenInvitationRequest {
                token: request.token.clone(),
                user_id: Some(user.user_id),
            })
            .await?
            .data;
        // One that only opens the sign-up answers as a link that never existed, whoever asks.
        let Some(role) = opened.invitation.role() else {
            return Err(UseCaseError::NotFound("invitation"));
        };
        if opened.viewer != InvitationViewer::Recipient {
            return Err(UseCaseError::Forbidden);
        }
        if self
            .membership_repository
            .find(opened.invitation.workspace_id(), user.user_id)
            .await?
            .is_some()
        {
            return Err(already_member());
        }

        let hold_days = match opened.workspace.kind() {
            WorkspaceKind::Agency if shown.is_none() => return Err(UseCaseError::PageOutdated),
            WorkspaceKind::Agency => {
                Some(ensure_answers(&opened.workspace, request.rule.as_ref())?)
            }
            WorkspaceKind::Individual => None,
        };

        let invitation = &opened.invitation;
        let member = Member::new(MemberData {
            workspace_id: invitation.workspace_id(),
            workspace_kind: opened.workspace.kind(),
            user_id: user.user_id,
            role,
            finance_granted: false,
        })?;
        let now = clock::now();
        let rule = hold_days.map(|hold_days| RuleAcceptance {
            id: Uuid::now_v7(),
            workspace_id: member.workspace_id(),
            member_id: member.id(),
            text_version: RULE_TEXT_VERSION,
            hold_days,
            accepted_at: now,
        });
        let mut changes = AuditChanges::new()
            .value("role", member.role().as_str())
            .value("invitation_id", invitation.id().to_string());
        if let Some(rule) = &rule {
            changes = changes
                .value("hold_days", rule.hold_days.days())
                .value("rule_text_version", rule.text_version);
        }
        let event = AuditEntry::new(
            &member.actor(request.channel),
            AuditAction::Created,
            "member",
            member.id(),
            changes,
        )
        .into_event(member.workspace_id())?;
        match self
            .invitation_repository
            .accept(
                invitation,
                &member,
                rule.as_ref(),
                user.session_id,
                now,
                &event,
            )
            .await?
        {
            Acceptance::Accepted => Ok(AcceptInvitationResponse {
                data: JoinedWorkspace {
                    workspace: opened.workspace,
                    role: member.role(),
                },
            }),
            Acceptance::NoLongerValid => Err(self
                .open
                .why_unusable(&request.token, Some(user.user_id))
                .await?),
            Acceptance::AlreadyMember => Err(already_member()),
            Acceptance::RuleChanged => Err(rule_changed("hold_days")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::InvitationFixture;

    async fn accept(
        fixture: &InvitationFixture,
        user_id: Uuid,
    ) -> Result<AcceptInvitationResponse, UseCaseError> {
        AcceptInvitationUseCase {
            open: Arc::new(fixture.open_use_case()),
            invitation_repository: fixture.store.clone(),
            membership_repository: fixture.store.clone(),
        }
        .handle(
            SignedInUser {
                user_id,
                session_id: Uuid::now_v7(),
            },
            AcceptInvitationRequest {
                token: fixture.last_token(),
                shown_invitation_id: None,
                rule: None,
                channel: Channel::Web,
            },
        )
        .await
    }

    #[tokio::test]
    async fn the_recipient_joins_once_with_the_invited_role() {
        let fixture = InvitationFixture::new();
        fixture.invite("nova@example.com", "finance").await;
        let recipient = fixture.add_user("nova@example.com", true);

        let joined = accept(&fixture, recipient).await.unwrap().data;

        assert_eq!(joined.role, Role::Finance);
        assert_eq!(joined.workspace.id(), fixture.members[0].workspace_id());
        let again = accept(&fixture, recipient).await.unwrap_err();
        assert_eq!(again.status().as_u16(), 409);
        let state = fixture.store.state();
        let member = state.members.last().unwrap();
        assert_eq!(member.user_id(), recipient);
        assert!(!member.finance_granted());
        let audit = &state.events.last().unwrap().payload;
        assert_eq!(audit["actor_id"], recipient.to_string());
        assert_eq!(audit["entity"], "member");
    }

    #[tokio::test]
    async fn an_invitation_to_create_an_account_is_accepted_by_nobody() {
        let fixture = InvitationFixture::new();
        fixture.invite_to_create("nova@example.com").await;
        let recipient = fixture.add_user("nova@example.com", true);
        let other = fixture.add_user("outra@example.com", true);
        let members = fixture.store.state().members.len();

        for user_id in [recipient, other] {
            let error = accept(&fixture, user_id).await.unwrap_err();
            assert!(matches!(error, UseCaseError::NotFound("invitation")));
        }
        let state = fixture.store.state();
        assert_eq!(state.members.len(), members);
        assert_eq!(state.invitations.len(), 1);
    }

    #[tokio::test]
    async fn another_email_an_unverified_one_and_a_member_of_this_account_are_refused() {
        let fixture = InvitationFixture::new();
        fixture.invite("nova@example.com", "broker").await;
        let other = fixture.add_user("outra@example.com", true);
        let unverified = fixture.add_user("nova@example.com", false);
        let recipient = fixture.add_user("nova@example.com", true);
        let workspace_id = fixture.members[0].workspace_id();
        fixture.store.state().members.push(
            Member::new(MemberData {
                workspace_id,
                workspace_kind: WorkspaceKind::Individual,
                user_id: recipient,
                role: Role::Admin,
                finance_granted: false,
            })
            .unwrap(),
        );

        for (user_id, status) in [(other, 403), (unverified, 403), (recipient, 409)] {
            let error = accept(&fixture, user_id).await.unwrap_err();
            assert_eq!(error.status().as_u16(), status);
        }
        assert_eq!(fixture.store.state().invitations.len(), 1);
    }
}
