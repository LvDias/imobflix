use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    MemberProfile, MemberRepository, MembershipRepository,
};
use crate::application::usecases::require_manager;
use crate::enterprise::value_objects::Role;

/// What the person had on the screen when they chose the change.
pub struct ShownMember {
    pub role: String,
    pub finance_granted: bool,
}

pub struct UpdateMemberRequest {
    pub id: Uuid,
    pub role: String,
    pub finance_granted: Option<bool>,
    pub shown: Option<ShownMember>,
}

#[derive(Debug)]
pub struct UpdateMemberResponse {
    pub data: MemberProfile,
}

pub struct UpdateMemberUseCase {
    member_repository: Arc<dyn MemberRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
}

impl UpdateMemberUseCase {
    pub fn new(
        member_repository: Arc<dyn MemberRepository>,
        membership_repository: Arc<dyn MembershipRepository>,
    ) -> Self {
        Self {
            member_repository,
            membership_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateMemberRequest,
    ) -> Result<UpdateMemberResponse, UseCaseError> {
        let manager = require_manager(actor, self.membership_repository.as_ref()).await?;
        let profile = self
            .member_repository
            .find_by_id(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("member"))?;
        let before = &profile.member;
        let role = Role::parse(&request.role)?;
        let after = before.reassigned(&manager.member, role, request.finance_granted);
        // Repeating what is already saved undoes nothing, whatever the screen shows.
        if after.as_ref().is_ok_and(|after| after == before) {
            return Ok(UpdateMemberResponse { data: profile });
        }
        let is_current = request.shown.map(|shown| {
            shown.role == before.role().as_str()
                && shown.finance_granted == before.finance_granted()
        });
        if is_current == Some(false) {
            return Err(changed_meanwhile());
        }
        let after = after?;
        manager.workspace_kind.ensure_accepts_role(role)?;
        if is_current.is_none() {
            return Err(UseCaseError::PageOutdated);
        }

        let mut changes = AuditChanges::new();
        if before.role() != after.role() {
            changes = changes.value("role", vec![before.role().as_str(), after.role().as_str()]);
        }
        if before.finance_granted() != after.finance_granted() {
            changes = changes.value(
                "finance_granted",
                vec![before.finance_granted(), after.finance_granted()],
            );
        }
        let event = AuditEntry::new(actor, AuditAction::Updated, "member", after.id(), changes)
            .into_event(actor.workspace_id())?;
        if !self
            .member_repository
            .update(before, &after, actor, &event)
            .await?
        {
            return Err(changed_meanwhile());
        }

        Ok(UpdateMemberResponse {
            data: MemberProfile {
                member: after,
                ..profile
            },
        })
    }
}

fn changed_meanwhile() -> UseCaseError {
    UseCaseError::Conflict("member changed meanwhile".into())
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::Channel;

    use super::*;
    use crate::application::usecases::invitation::register::RegisterInvitationRequest;
    use crate::test_support::{InvitationFixture, account_store, agency_store};

    /// From a screen that shows a broker without the finance access.
    fn request(id: Uuid, role: &str, finance_granted: Option<bool>) -> UpdateMemberRequest {
        over("broker", false, id, role, finance_granted)
    }

    fn over(
        shown_role: &str,
        shown_grant: bool,
        id: Uuid,
        role: &str,
        finance_granted: Option<bool>,
    ) -> UpdateMemberRequest {
        UpdateMemberRequest {
            id,
            role: role.into(),
            finance_granted,
            shown: Some(ShownMember {
                role: shown_role.into(),
                finance_granted: shown_grant,
            }),
        }
    }

    #[tokio::test]
    async fn the_owner_changes_role_and_grant_with_one_audit_record() {
        let (store, [owner, _, broker, _, _]) = account_store();
        let use_case = UpdateMemberUseCase::new(store.clone(), store.clone());
        let actor = owner.actor(Channel::Web);

        let changed = use_case
            .handle(&actor, request(broker.id(), "admin", Some(true)))
            .await
            .unwrap()
            .data;
        use_case
            .handle(&actor, request(broker.id(), "admin", Some(true)))
            .await
            .unwrap();

        assert_eq!(changed.member.role(), Role::Admin);
        assert!(changed.member.finance_granted());
        let state = store.state();
        assert_eq!(state.events.len(), 1);
        assert_eq!(
            state.events[0].payload["changes"],
            json!({ "role": ["broker", "admin"], "finance_granted": [false, true] })
        );
    }

    #[tokio::test]
    async fn only_a_role_that_cannot_invite_cancels_the_invitations_already_sent() {
        let fixture = InvitationFixture::new();
        let [owner, admin, ..] = &fixture.members;
        let by_owner = fixture.invite("nova@example.com", "broker").await;
        let register = fixture.register();
        let invitation = RegisterInvitationRequest {
            email: "outra@example.com".into(),
            role: Some("admin".into()),
        };
        register
            .handle(&admin.actor(Channel::Web), invitation)
            .await
            .unwrap();
        let use_case = UpdateMemberUseCase::new(fixture.store.clone(), fixture.store.clone());
        let actor = owner.actor(Channel::Web);

        for (shown_grant, role, granted, pending) in
            [(false, "admin", Some(true), 2), (true, "broker", None, 1)]
        {
            let request = over("admin", shown_grant, admin.id(), role, granted);
            use_case.handle(&actor, request).await.unwrap();
            assert_eq!(fixture.store.state().invitations.len(), pending, "{role}");
        }

        let state = fixture.store.state();
        assert_eq!(state.invitations, [by_owner]);
        let cancelled = &state.events.last().unwrap().payload;
        assert_eq!(cancelled["entity"], "invitation");
        assert_eq!(cancelled["action"], "deleted");
        assert_eq!(cancelled["actor_id"], json!(owner.user_id()));
    }

    #[tokio::test]
    async fn a_screen_left_open_undoes_nothing_changed_elsewhere() {
        let (store, [owner, admin, broker, ..]) = account_store();
        let use_case = UpdateMemberUseCase::new(store.clone(), store.clone());
        let id = broker.id();
        let elsewhere = request(id, "assistant", None);
        let of_owner = owner.actor(Channel::Web);
        use_case.handle(&of_owner, elsewhere).await.unwrap();

        for (manager, stale) in [
            (&owner, request(id, "broker", Some(true))),
            (&owner, request(id, "broker", None)),
            (&admin, request(id, "admin", None)),
            (&admin, over("finance", false, id, "finance", None)),
            (&owner, over("assistant", true, id, "admin", None)),
        ] {
            let refused = use_case.handle(&manager.actor(Channel::Web), stale).await;
            assert_eq!(refused.unwrap_err().status().as_u16(), 409);
        }
        let without_shown = UpdateMemberRequest {
            shown: None,
            ..request(id, "broker", None)
        };
        let old_page = use_case.handle(&of_owner, without_shown).await;
        assert_eq!(old_page.unwrap_err().body().error.code, "page_outdated");

        let repeated = use_case.handle(&of_owner, request(id, "assistant", None));
        assert_eq!(repeated.await.unwrap().data.member.role(), Role::Assistant);
        assert_eq!(store.state().events.len(), 1);
    }

    #[tokio::test]
    async fn refusals_change_nothing() {
        let (store, members) = account_store();
        let [owner, admin, broker, finance, assistant] = &members;
        let use_case = UpdateMemberUseCase::new(store.clone(), store.clone());
        for (manager, id, role, granted, status) in [
            (admin, owner.id(), "broker", None, 403),
            (owner, owner.id(), "admin", None, 403),
            (admin, admin.id(), "broker", None, 403),
            (admin, broker.id(), "finance", None, 403),
            (admin, broker.id(), "broker", Some(true), 403),
            (owner, broker.id(), "owner", None, 422),
            (owner, broker.id(), "root", None, 422),
            (owner, assistant.id(), "assistant", Some(true), 422),
            (owner, Uuid::now_v7(), "broker", None, 404),
            (broker, assistant.id(), "broker", None, 403),
            (finance, assistant.id(), "broker", None, 403),
            (assistant, broker.id(), "assistant", None, 403),
        ] {
            let shown = members.iter().find(|member| member.id() == id);
            let shown = shown.map_or("broker", |member| member.role().as_str());
            let request = over(shown, false, id, role, granted);
            let error = use_case
                .handle(&manager.actor(Channel::Web), request)
                .await
                .unwrap_err();
            assert_eq!(error.status().as_u16(), status, "{role} {granted:?}");
        }
        assert!(store.state().events.is_empty());
    }

    #[tokio::test]
    async fn in_an_agency_everybody_is_broker_or_admin() {
        let (store, [owner, _, broker]) = agency_store();
        let use_case = UpdateMemberUseCase::new(store.clone(), store.clone());
        let actor = owner.actor(Channel::Web);

        for role in ["assistant", "finance"] {
            let refused = use_case
                .handle(&actor, request(broker.id(), role, None))
                .await;
            let error = refused.unwrap_err().body().error;
            assert_eq!(error.field.as_deref(), Some("role"));
        }
        assert!(store.state().events.is_empty());
        let admin = use_case
            .handle(&actor, request(broker.id(), "admin", None))
            .await;
        assert_eq!(admin.unwrap().data.member.role(), Role::Admin);
    }
}
