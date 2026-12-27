use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::application::attempt::Attempt;
use crate::application::audit::activity_event;
use crate::application::repositories::traits::{ActivityRepository, ProposalAnswer};
use crate::enterprise::entities::{
    Activity, ActivityContent, ActivityData, ActivityTarget, Proposal,
};
use crate::enterprise::value_objects::{ProposalSide, ProposalStatus, RecordKind};

pub struct NewProposal {
    pub made_by: ProposalSide,
    pub valid_until: Option<Date>,
    /// The id and the version of the one that this counter-offer answers.
    pub answers: Option<(Uuid, i64)>,
}

pub struct RegisterActivityRequest {
    pub action_id: Option<Uuid>,
    pub target: ActivityTarget,
    pub kind: RecordKind,
    pub occurred_at: OffsetDateTime,
    pub text: Option<String>,
    pub amount_cents: Option<i64>,
    pub proposal: Option<NewProposal>,
}

pub struct RegisterActivityResponse {
    pub data: Activity,
}

pub struct RegisterActivityUseCase {
    activity_repository: Arc<dyn ActivityRepository>,
}

impl RegisterActivityUseCase {
    pub fn new(activity_repository: Arc<dyn ActivityRepository>) -> Self {
        Self {
            activity_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterActivityRequest,
    ) -> Result<RegisterActivityResponse, UseCaseError> {
        actor.require("customer:write")?;

        // Read before looking for the attempt: one that ends in between is then found below.
        let answers = request
            .proposal
            .as_ref()
            .and_then(|proposal| proposal.answers);
        let answered = match answers {
            Some((id, version)) => {
                let found = self.activity_repository.find_record(actor.into(), id);
                Some((found.await?, version))
            }
            None => None,
        };
        let attempt = request.action_id.map(|id| Attempt::new(actor, id));
        if let Some(attempt) = attempt {
            let first = self
                .activity_repository
                .registered_by(actor.into(), attempt);
            if let Some(data) = first.await? {
                return Ok(RegisterActivityResponse { data });
            }
        }
        let now = clock::now();
        // The form of a proposal shows no date to correct when the clock of the device is fast.
        let occurred_at = match request.proposal {
            Some(_) => request.occurred_at.min(now),
            None => request.occurred_at,
        };
        let data = ActivityData {
            author_id: Some(actor.user_id()),
            occurred_at,
            content: ActivityContent::Record {
                target: request.target,
                kind: request.kind,
                text: request.text,
                amount_cents: request.amount_cents,
                proposal: request.proposal.map(|proposal| Proposal {
                    made_by: proposal.made_by,
                    valid_until: proposal.valid_until,
                    status: ProposalStatus::Open,
                    answers_id: proposal.answers.map(|(id, _)| id),
                }),
            },
        };
        let data = Activity::new(actor.workspace_id(), data, now)?;
        let event = activity_event(actor, AuditAction::Created, None, &data)?;
        if let Some((before, version)) = answered {
            let before = before.filter(|before| is_counter_offer(&data, before));
            let before = before.ok_or_else(|| {
                UseCaseError::validation(
                    "proposal",
                    "A contraproposta responde a uma proposta do outro lado, no mesmo negócio.",
                )
            })?;
            let after = before.answered(version, ProposalStatus::Countered)?;
            let events = [
                event,
                activity_event(actor, AuditAction::Updated, Some(&before), &after)?,
            ];
            let answer = ProposalAnswer {
                before: &before,
                after: &after,
                entry: &data,
            };
            let scope = actor.into();
            let repository = &self.activity_repository;
            if repository.answer(scope, answer, attempt, &events).await? {
                return Ok(RegisterActivityResponse { data });
            }
            let first = match attempt {
                Some(attempt) => repository.registered_by(scope, attempt).await?,
                None => None,
            };
            let data = first.ok_or(UseCaseError::NotFound("activity"))?;
            return Ok(RegisterActivityResponse { data });
        }
        let data = self
            .activity_repository
            .insert(actor.into(), &data, attempt, &event)
            .await?;

        Ok(RegisterActivityResponse { data })
    }
}

fn is_counter_offer(entry: &Activity, before: &Activity) -> bool {
    match (entry.proposal(), before.proposal()) {
        (Some(entry_proposal), Some(answered)) => {
            entry.deal_id() == before.deal_id() && entry_proposal.made_by != answered.made_by
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryActivityRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn the_author_is_the_actor_and_the_text_stays_out_of_the_audit() {
        let activities = Arc::new(InMemoryActivityRepository::default());
        let use_case = RegisterActivityUseCase::new(activities.clone());
        let workspace_id = Uuid::now_v7();
        let deal_id = Uuid::now_v7();
        let request = |text: &str| RegisterActivityRequest {
            action_id: None,
            target: ActivityTarget::Deal(deal_id),
            kind: RecordKind::Note,
            occurred_at: clock::now(),
            text: Some(text.into()),
            amount_cents: None,
            proposal: None,
        };

        let writer = actor(workspace_id, &["customer:write"]);
        let saved = use_case
            .handle(&writer, request("Texto reservado"))
            .await
            .unwrap()
            .data;
        assert_eq!(saved.data().author_id, Some(writer.user_id()));
        assert!(activities.activities() == [saved]);
        let payload = &activities.events()[0].payload;
        assert_eq!(payload["entity"], "activity");
        let changes = &payload["changes"];
        assert_eq!(changes["deal_id"], json!(deal_id));
        assert_eq!(changes["text"], json!({ "changed": true }));
        assert!(changes.get("amount_cents").is_none());
        assert!(!payload.to_string().contains("reservado"));

        let reader = actor(workspace_id, &["customer:read"]);
        let denied = use_case.handle(&reader, request("Oi")).await;
        assert!(matches!(denied, Err(UseCaseError::Forbidden)));
        assert!(use_case.handle(&writer, request(" ")).await.is_err());
        assert_eq!(activities.activities().len(), 1);
    }
}
