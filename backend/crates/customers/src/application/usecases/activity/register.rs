use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::attempt::Attempt;
use crate::application::audit::activity_event;
use crate::application::repositories::traits::ActivityRepository;
use crate::enterprise::entities::{Activity, ActivityContent, ActivityData, ActivityTarget};
use crate::enterprise::value_objects::RecordKind;

pub struct RegisterActivityRequest {
    pub action_id: Option<Uuid>,
    pub target: ActivityTarget,
    pub kind: RecordKind,
    pub occurred_at: OffsetDateTime,
    pub text: Option<String>,
    pub amount_cents: Option<i64>,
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

        let attempt = request.action_id.map(|id| Attempt::new(actor, id));
        if let Some(attempt) = attempt {
            let first = self
                .activity_repository
                .registered_by(actor.into(), attempt);
            if let Some(data) = first.await? {
                return Ok(RegisterActivityResponse { data });
            }
        }
        let data = ActivityData {
            author_id: Some(actor.user_id()),
            occurred_at: request.occurred_at,
            content: ActivityContent::Record {
                target: request.target,
                kind: request.kind,
                text: request.text,
                amount_cents: request.amount_cents,
            },
        };
        let data = Activity::new(actor.workspace_id(), data, clock::now())?;
        let event = activity_event(actor, AuditAction::Created, None, &data)?;
        let data = self
            .activity_repository
            .insert(actor.into(), &data, attempt, &event)
            .await?;

        Ok(RegisterActivityResponse { data })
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
