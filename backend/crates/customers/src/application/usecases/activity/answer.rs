use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use uuid::Uuid;

use crate::application::attempt::Attempt;
use crate::application::audit::activity_event;
use crate::application::repositories::traits::{ActivityRepository, ProposalAnswer};
use crate::enterprise::entities::{Activity, ActivityContent, ActivityData, HistoryChange};
use crate::enterprise::value_objects::ProposalStatus;

pub struct AnswerProposalRequest {
    pub id: Uuid,
    pub version: i64,
    pub action_id: Uuid,
    /// `Open` undoes the answer it has.
    pub status: ProposalStatus,
}

pub struct AnswerProposalResponse {
    pub data: Activity,
}

pub struct AnswerProposalUseCase {
    activity_repository: Arc<dyn ActivityRepository>,
}

impl AnswerProposalUseCase {
    pub fn new(activity_repository: Arc<dyn ActivityRepository>) -> Self {
        Self {
            activity_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AnswerProposalRequest,
    ) -> Result<AnswerProposalResponse, UseCaseError> {
        actor.require("customer:write")?;

        // Read before looking for the attempt: one that ends in between is then found below.
        let before = self.find(actor, request.id).await?;
        let scope = actor.into();
        let attempt = Attempt::new(actor, request.action_id);
        if self
            .activity_repository
            .has_answered(scope, attempt, request.id)
            .await?
        {
            let data = self.find(actor, request.id).await?;
            return Ok(AnswerProposalResponse { data });
        }
        let after = before.answered(request.version, request.status)?;
        let ActivityContent::Record { amount_cents, .. } = before.data().content else {
            return Err(UseCaseError::NotFound("activity"));
        };
        let now = clock::now();
        let entry = ActivityData {
            author_id: Some(actor.user_id()),
            occurred_at: now,
            content: ActivityContent::History {
                deal_id: before.deal_id(),
                change: HistoryChange::ProposalAnswered {
                    proposal_id: Some(request.id),
                    status: Some(request.status),
                    amount_cents,
                },
            },
        };
        let entry = Activity::new(actor.workspace_id(), entry, now)?;
        let event = activity_event(actor, AuditAction::Updated, Some(&before), &after)?;
        let answer = ProposalAnswer {
            before: &before,
            after: &after,
            entry: &entry,
        };
        let is_saved = self
            .activity_repository
            .answer(scope, answer, Some(attempt), &[event])
            .await?;
        if is_saved {
            return Ok(AnswerProposalResponse { data: after });
        }
        if !self
            .activity_repository
            .has_answered(scope, attempt, request.id)
            .await?
        {
            return Err(UseCaseError::NotFound("activity"));
        }
        let data = self.find(actor, request.id).await?;
        Ok(AnswerProposalResponse { data })
    }

    async fn find(&self, actor: &Actor, id: Uuid) -> Result<Activity, UseCaseError> {
        self.activity_repository
            .find_record(actor.into(), id)
            .await?
            .filter(|activity| activity.proposal().is_some())
            .ok_or(UseCaseError::NotFound("activity"))
    }
}
