use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError, clock};
use uuid::Uuid;

use super::{AgencyRule, RuleAnswer, agency_member, ensure_answers, rule_changed};
use crate::application::repositories::traits::{
    AgencyRuleRepository, MembershipRepository, RuleRecording, WorkspaceRepository,
};
use crate::enterprise::entities::{RULE_TEXT_VERSION, RuleAcceptance};
use crate::enterprise::value_objects::Role;

pub struct AcceptAgencyRuleRequest {
    pub answer: RuleAnswer,
}

#[derive(Debug)]
pub struct AcceptAgencyRuleResponse {
    pub data: AgencyRule,
}

pub struct AcceptAgencyRuleUseCase {
    pub rule_repository: Arc<dyn AgencyRuleRepository>,
    pub membership_repository: Arc<dyn MembershipRepository>,
    pub workspace_repository: Arc<dyn WorkspaceRepository>,
}

impl AcceptAgencyRuleUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        request: AcceptAgencyRuleRequest,
    ) -> Result<AcceptAgencyRuleResponse, UseCaseError> {
        actor.require_change()?;
        let member = agency_member(actor, self.membership_repository.as_ref()).await?;
        if member.role() == Role::Owner {
            return Err(UseCaseError::Forbidden);
        }
        let workspace = self
            .workspace_repository
            .find_by_id(member.workspace_id())
            .await?
            .ok_or(UseCaseError::NotFound("workspace"))?;
        let hold_days = ensure_answers(&workspace, Some(&request.answer))?;
        let previous = self
            .rule_repository
            .find_latest(workspace.id(), member.id())
            .await?;
        let repeated = previous.as_ref().is_some_and(|previous| {
            previous.hold_days == hold_days && previous.text_version == RULE_TEXT_VERSION
        });
        if repeated {
            return Ok(response(previous));
        }

        let acceptance = RuleAcceptance {
            id: Uuid::now_v7(),
            workspace_id: workspace.id(),
            member_id: member.id(),
            text_version: RULE_TEXT_VERSION,
            hold_days,
            accepted_at: clock::now(),
        };
        let old = previous.as_ref();
        let event = AuditEntry::new(
            actor,
            AuditAction::Updated,
            "member",
            member.id(),
            AuditChanges::new()
                .value(
                    "hold_days",
                    vec![old.map(|old| old.hold_days.days()), Some(hold_days.days())],
                )
                .value(
                    "rule_text_version",
                    vec![old.map(|old| old.text_version), Some(RULE_TEXT_VERSION)],
                ),
        )
        .into_event(workspace.id())?;
        match self
            .rule_repository
            .record(&acceptance, old.map(|old| old.id), &event)
            .await?
        {
            RuleRecording::Recorded => Ok(response(Some(acceptance))),
            RuleRecording::RuleChanged => Err(rule_changed("hold_days")),
            RuleRecording::AcceptedMeanwhile => {
                Err(UseCaseError::Conflict("rule accepted meanwhile".into()))
            }
        }
    }
}

fn response(latest: Option<RuleAcceptance>) -> AcceptAgencyRuleResponse {
    AcceptAgencyRuleResponse {
        data: AgencyRule {
            hold_days: latest.as_ref().map(|latest| latest.hold_days),
            latest,
        },
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::Channel;

    use super::*;
    use crate::application::repositories::fakes::InMemoryAccountStore;
    use crate::enterprise::entities::Member;
    use crate::enterprise::value_objects::HoldDays;
    use crate::test_support::agency_store;

    async fn accept(
        store: &Arc<InMemoryAccountStore>,
        member: &Member,
        hold_days: i64,
    ) -> Result<AcceptAgencyRuleResponse, UseCaseError> {
        AcceptAgencyRuleUseCase {
            rule_repository: store.clone(),
            membership_repository: store.clone(),
            workspace_repository: store.clone(),
        }
        .handle(
            &member.actor(Channel::Web),
            AcceptAgencyRuleRequest {
                answer: RuleAnswer {
                    accepted: true,
                    text_version: 1,
                    hold_days,
                },
            },
        )
        .await
    }

    #[tokio::test]
    async fn a_member_accepts_the_new_deadline_once_and_the_owner_accepts_nothing() {
        let (store, [owner, admin, broker]) = agency_store();
        assert_eq!(accept(&store, &owner, 90).await.unwrap_err().status(), 403);
        for member in [&admin, &broker] {
            accept(&store, member, 90).await.unwrap();
        }
        let event = store.state().events[0].clone();
        store
            .update_hold_days(
                broker.workspace_id(),
                Some(HoldDays::DEFAULT),
                HoldDays::parse(1).unwrap(),
                &event,
            )
            .await
            .unwrap();

        let stale = accept(&store, &broker, 90).await.unwrap_err();
        assert_eq!(stale.body().error.field.as_deref(), Some("hold_days"));
        for _ in 0..2 {
            let accepted = accept(&store, &broker, 1).await.unwrap().data.latest;
            assert_eq!(accepted.unwrap().hold_days.days(), 1);
        }

        let state = store.state();
        assert_eq!(state.acceptances.len(), 3);
        let audit = &state.events.last().unwrap().payload;
        assert_eq!(audit["entity"], "member");
        assert_eq!(audit["changes"]["hold_days"], serde_json::json!([90, 1]));
    }
}
