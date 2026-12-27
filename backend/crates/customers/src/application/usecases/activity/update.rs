use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{author_member_id, refuse_answered, require_change};
use crate::application::audit::activity_event;
use crate::application::repositories::traits::ActivityRepository;
use crate::enterprise::entities::{Activity, ActivityContent, ActivityData};
use crate::enterprise::value_objects::RecordKind;

pub struct UpdateActivityRequest {
    pub id: Uuid,
    pub version: i64,
    pub kind: RecordKind,
    pub occurred_at: OffsetDateTime,
    pub text: Option<String>,
    pub amount_cents: Option<i64>,
    /// Without it, a proposal with a state keeps its deadline.
    pub valid_until: Option<Option<Date>>,
}

pub struct UpdateActivityResponse {
    pub data: Activity,
}

pub struct UpdateActivityUseCase {
    activity_repository: Arc<dyn ActivityRepository>,
}

impl UpdateActivityUseCase {
    pub fn new(activity_repository: Arc<dyn ActivityRepository>) -> Self {
        Self {
            activity_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateActivityRequest,
    ) -> Result<UpdateActivityResponse, UseCaseError> {
        actor.require("customer:write")?;

        let before = self
            .activity_repository
            .find_record(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("activity"))?;
        require_change(actor, &before)?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("activity".into()));
        }
        let ActivityContent::Record {
            target,
            mut proposal,
            ..
        } = before.data().content.clone()
        else {
            return Err(UseCaseError::NotFound("activity"));
        };
        refuse_answered(&before)?;
        match (&mut proposal, request.valid_until) {
            (Some(_), _) if request.kind != RecordKind::Proposal => {
                return Err(UseCaseError::Refused(
                    "O tipo desta proposta não muda. Remova a proposta e registre de novo.".into(),
                ));
            }
            (Some(proposal), Some(valid_until)) => proposal.valid_until = valid_until,
            (None, Some(_)) => {
                return Err(UseCaseError::validation(
                    "proposal",
                    "Este registro não tem prazo.",
                ));
            }
            (_, None) => {}
        }
        let data = ActivityData {
            author_id: before.data().author_id,
            occurred_at: request.occurred_at,
            content: ActivityContent::Record {
                target,
                kind: request.kind,
                text: request.text,
                amount_cents: request.amount_cents,
                proposal,
            },
        };
        let after = before.updated(data, clock::now())?;
        if after.data() == before.data() {
            return Ok(UpdateActivityResponse { data: before });
        }
        let event = activity_event(actor, AuditAction::Updated, Some(&before), &after)?;
        self.activity_repository
            .update(
                actor.into(),
                author_member_id(actor, &before),
                &before,
                &after,
                &event,
            )
            .await?;

        Ok(UpdateActivityResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryActivityRepository;
    use crate::application::repositories::traits::TimelineItem;
    use crate::application::usecases::activity::tests::call;
    use crate::test_support::actor;

    #[tokio::test]
    async fn only_the_author_or_a_manager_changes_a_record_and_the_author_stays() {
        let workspace_id = Uuid::now_v7();
        let author = actor(workspace_id, &["customer:write"]);
        let saved = call(workspace_id, author.user_id());
        let activities = Arc::new(InMemoryActivityRepository::default().with(TimelineItem {
            activity: saved.clone(),
            contact_name: None,
            property_title: None,
        }));
        let use_case = UpdateActivityUseCase::new(activities.clone());
        let update = async |actor: &Actor, version: i64, text: &str| {
            let request = UpdateActivityRequest {
                id: saved.id(),
                version,
                kind: RecordKind::Call,
                occurred_at: saved.data().occurred_at,
                text: Some(text.into()),
                amount_cents: None,
                valid_until: None,
            };
            let result = use_case.handle(actor, request).await;
            result.map_err(|error| error.status().as_u16())
        };

        let colleague = actor(workspace_id, &["customer:write"]);
        let former_author = Actor::new(
            author.user_id(),
            workspace_id,
            vec!["customer:read".into()],
            author.channel(),
        );
        let stranger = actor(Uuid::now_v7(), &["customer:write", "customer:manage"]);
        for (who, status) in [(&colleague, 403), (&former_author, 403), (&stranger, 404)] {
            assert_eq!(update(who, 1, "Outro").await.err(), Some(status));
        }
        assert!(activities.activities() == [saved.clone()]);

        assert!(update(&author, 1, "Texto reservado").await.unwrap().data == saved);
        assert!(activities.events().is_empty());
        update(&author, 1, "Novo").await.unwrap();
        assert_eq!(update(&author, 1, "Texto reservado").await.err(), Some(409));
        let manager = actor(workspace_id, &["customer:write", "customer:manage"]);
        let changed = update(&manager, 2, "Mais novo").await.unwrap().data;
        assert_eq!(changed.data().author_id, Some(author.user_id()));
        assert_eq!(activities.events().len(), 2);
        assert_eq!(
            activities.events()[1].payload["changes"],
            json!({ "text": { "changed": true } })
        );
    }
}
