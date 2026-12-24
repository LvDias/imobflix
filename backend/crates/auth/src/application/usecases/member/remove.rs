use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    MemberProfile, MemberRepository, MembershipRepository,
};
use crate::application::usecases::require_manager;
use crate::enterprise::value_objects::WorkspaceKind;

pub struct RemoveMemberRequest {
    pub id: Uuid,
}

#[derive(Debug)]
pub struct RemoveMemberResponse {
    pub data: MemberProfile,
}

pub struct RemoveMemberUseCase {
    member_repository: Arc<dyn MemberRepository>,
    membership_repository: Arc<dyn MembershipRepository>,
}

impl RemoveMemberUseCase {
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
        request: RemoveMemberRequest,
    ) -> Result<RemoveMemberResponse, UseCaseError> {
        let manager = require_manager(actor, self.membership_repository.as_ref()).await?;
        let profile = self
            .member_repository
            .find_by_id(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("member"))?;
        let member = &profile.member;
        member.ensure_managed_by(&manager.member)?;
        if manager.workspace_kind == WorkspaceKind::Agency {
            return Err(UseCaseError::Refused(
                "Ainda não é possível remover pessoas de uma imobiliária.".into(),
            ));
        }

        let event = AuditEntry::new(
            actor,
            AuditAction::Deleted,
            "member",
            member.id(),
            AuditChanges::new().value("role", member.role().as_str()),
        )
        .into_event(actor.workspace_id())?;
        if !self.member_repository.remove(member, actor, &event).await? {
            return Err(UseCaseError::Conflict("member changed meanwhile".into()));
        }

        Ok(RemoveMemberResponse { data: profile })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;

    use super::*;
    use crate::test_support::{account_store, agency_store};

    #[tokio::test]
    async fn managers_remove_others_but_never_the_owner_or_themselves() {
        let (store, [owner, admin, broker, finance, assistant]) = account_store();
        let use_case = RemoveMemberUseCase::new(store.clone(), store.clone());
        for (manager, id, status) in [
            (&admin, owner.id(), 403),
            (&owner, owner.id(), 403),
            (&admin, admin.id(), 403),
            (&broker, assistant.id(), 403),
            (&finance, assistant.id(), 403),
            (&assistant, broker.id(), 403),
            (&owner, Uuid::now_v7(), 404),
        ] {
            let error = use_case
                .handle(&manager.actor(Channel::Web), RemoveMemberRequest { id })
                .await
                .unwrap_err();
            assert_eq!(error.status().as_u16(), status);
        }
        assert!(store.state().events.is_empty());

        for (manager, id) in [(&admin, finance.id()), (&owner, admin.id())] {
            use_case
                .handle(&manager.actor(Channel::Web), RemoveMemberRequest { id })
                .await
                .unwrap();
        }
        let state = store.state();
        assert_eq!(state.members.len(), 3);
        assert_eq!(state.events[0].payload["action"], "deleted");
        assert_eq!(state.events[0].payload["changes"]["role"], "finance");
    }

    #[tokio::test]
    async fn nobody_is_removed_from_an_agency_before_the_departure_exists() {
        let (store, [owner, admin, broker]) = agency_store();
        let use_case = RemoveMemberUseCase::new(store.clone(), store.clone());

        for (manager, id) in [(&owner, broker.id()), (&admin, broker.id())] {
            let refused = use_case
                .handle(&manager.actor(Channel::Web), RemoveMemberRequest { id })
                .await;
            assert!(matches!(refused, Err(UseCaseError::Refused(_))));
        }
        assert_eq!(store.state().members.len(), 3);
        assert!(store.state().events.is_empty());
    }
}
