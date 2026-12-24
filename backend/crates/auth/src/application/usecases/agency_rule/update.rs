use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError};

use super::{AgencyRule, agency_member};
use crate::application::repositories::traits::{
    AgencyRuleRepository, MembershipRepository, WorkspaceRepository,
};
use crate::enterprise::value_objects::{HoldDays, Role};

pub struct UpdateAgencyRuleRequest {
    pub hold_days: i64,
}

#[derive(Debug)]
pub struct UpdateAgencyRuleResponse {
    pub data: AgencyRule,
}

pub struct UpdateAgencyRuleUseCase {
    pub rule_repository: Arc<dyn AgencyRuleRepository>,
    pub membership_repository: Arc<dyn MembershipRepository>,
    pub workspace_repository: Arc<dyn WorkspaceRepository>,
}

impl UpdateAgencyRuleUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateAgencyRuleRequest,
    ) -> Result<UpdateAgencyRuleResponse, UseCaseError> {
        actor.require_change()?;
        let member = agency_member(actor, self.membership_repository.as_ref()).await?;
        if member.role() != Role::Owner {
            return Err(UseCaseError::Forbidden);
        }
        let after = HoldDays::parse(request.hold_days)?;
        let workspace = self
            .workspace_repository
            .find_by_id(member.workspace_id())
            .await?
            .ok_or(UseCaseError::NotFound("workspace"))?;
        let before = workspace.hold_days();
        if before != Some(after) {
            let event = AuditEntry::new(
                actor,
                AuditAction::Updated,
                "workspace",
                workspace.id(),
                AuditChanges::new().value(
                    "hold_days",
                    vec![before.map(HoldDays::days), Some(after.days())],
                ),
            )
            .into_event(workspace.id())?;
            if !self
                .rule_repository
                .update_hold_days(workspace.id(), before, after, &event)
                .await?
            {
                return Err(UseCaseError::Conflict("rule changed meanwhile".into()));
            }
        }
        Ok(UpdateAgencyRuleResponse {
            data: AgencyRule {
                hold_days: Some(after),
                latest: None,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;

    use super::*;
    use crate::test_support::{account_store, agency_store};

    #[tokio::test]
    async fn only_the_owner_of_an_agency_changes_the_deadline_and_the_audit_keeps_both() {
        let (store, [owner, admin, broker]) = agency_store();
        let (individual, [holder, ..]) = account_store();
        let use_case = |store: &Arc<_>| UpdateAgencyRuleUseCase {
            rule_repository: Arc::clone(store) as _,
            membership_repository: Arc::clone(store) as _,
            workspace_repository: Arc::clone(store) as _,
        };
        let request = || UpdateAgencyRuleRequest { hold_days: 30 };
        for (store, member) in [(&store, admin), (&store, broker), (&individual, holder)] {
            let refused = use_case(store)
                .handle(&member.actor(Channel::Web), request())
                .await;
            assert_eq!(refused.unwrap_err().status().as_u16(), 403);
        }

        for _ in 0..2 {
            let updated = use_case(&store)
                .handle(&owner.actor(Channel::Web), request())
                .await;
            assert_eq!(updated.unwrap().data.hold_days.unwrap().days(), 30);
        }

        let events = &store.state().events;
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].payload["changes"]["hold_days"],
            serde_json::json!([90, 30])
        );
    }
}
