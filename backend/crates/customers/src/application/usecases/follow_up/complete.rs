use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError, clock};
use uuid::Uuid;

use super::FollowUpView;
use crate::application::audit::{activity_event, follow_up_event};
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::FollowUpRepository;
use crate::enterprise::entities::{Activity, ActivityContent, ActivityData, ActivityTarget};
use crate::enterprise::value_objects::RecordKind;

pub struct FollowUpResult {
    pub kind: RecordKind,
    pub text: Option<String>,
}

pub struct CompleteFollowUpRequest {
    pub id: Uuid,
    pub result: Option<FollowUpResult>,
}

pub struct CompleteFollowUpResponse {
    pub data: FollowUpView,
}

pub struct CompleteFollowUpUseCase {
    follow_up_repository: Arc<dyn FollowUpRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl CompleteFollowUpUseCase {
    pub fn new(
        follow_up_repository: Arc<dyn FollowUpRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            follow_up_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CompleteFollowUpRequest,
    ) -> Result<CompleteFollowUpResponse, UseCaseError> {
        actor.require("customer:write")?;

        let mut record = self
            .follow_up_repository
            .find(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("follow_up"))?;
        let now = clock::now();
        let before = &record.follow_up;
        let after = before.completed(now)?;
        let mut events = vec![follow_up_event(
            actor,
            AuditAction::Updated,
            Some(before),
            &after,
        )?];
        let result = request
            .result
            .map(|result| {
                let data = ActivityData {
                    author_id: Some(actor.user_id()),
                    occurred_at: now,
                    content: ActivityContent::Record {
                        target: before.data().deal_id.map_or(
                            ActivityTarget::Contact(before.data().contact_id),
                            ActivityTarget::Deal,
                        ),
                        kind: result.kind,
                        text: result.text,
                        amount_cents: None,
                    },
                };
                Activity::new(actor.workspace_id(), data, now)
            })
            .transpose()?;
        if let Some(result) = &result {
            events.push(activity_event(actor, AuditAction::Created, None, result)?);
        }
        let members = self.members.list(actor.workspace_id()).await?;
        self.follow_up_repository
            .complete(actor.into(), &after, result.as_ref(), &events)
            .await?;
        record.follow_up = after;

        Ok(CompleteFollowUpResponse {
            data: FollowUpView::new(actor, record, &members),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryFollowUpRepository;
    use crate::application::usecases::follow_up::tests::{follow_up, person};
    use crate::enterprise::entities::{FollowUp, FollowUpData};
    use crate::test_support::actor;

    #[tokio::test]
    async fn the_result_becomes_an_activity_of_the_deal_or_else_of_the_contact() {
        let workspace_id = Uuid::now_v7();
        let ana = person("Ana Inventada", true);
        let [quiet, of_contact] = [(); 2].map(|()| follow_up(workspace_id, &ana));
        let deal_id = Uuid::now_v7();
        let data = FollowUpData {
            deal_id: Some(deal_id),
            ..quiet.data().clone()
        };
        let of_deal = FollowUp::new(workspace_id, data).unwrap();
        let follow_ups = Arc::new(
            InMemoryFollowUpRepository::default()
                .with(quiet.clone())
                .with(of_contact.clone())
                .with(of_deal.clone()),
        );
        let use_case = CompleteFollowUpUseCase::new(
            follow_ups.clone(),
            Arc::new(InMemoryMemberDirectory::default().with(workspace_id, ana)),
        );
        let complete = async |actor: &Actor, id, kind: Option<RecordKind>, text: &str| {
            let result = kind.map(|kind| FollowUpResult {
                kind,
                text: Some(text.into()),
            });
            let result = use_case
                .handle(actor, CompleteFollowUpRequest { id, result })
                .await;
            result.map_or_else(|error| error.status().as_u16(), |_| 200)
        };

        let writer = actor(workspace_id, &["customer:write"]);
        let reader = actor(workspace_id, &["customer:read"]);
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        let note = Some(RecordKind::Note);
        assert_eq!(complete(&reader, quiet.id(), None, "").await, 403);
        assert_eq!(complete(&stranger, quiet.id(), None, "").await, 404);
        assert_eq!(complete(&writer, quiet.id(), note, " ").await, 422);
        assert!(follow_ups.events().is_empty());

        assert_eq!(complete(&writer, quiet.id(), None, "").await, 200);
        assert_eq!(complete(&writer, quiet.id(), None, "").await, 409);
        assert!(follow_ups.results().is_empty());
        assert_eq!(complete(&writer, of_contact.id(), note, "Ok").await, 200);
        let call = Some(RecordKind::Call);
        assert_eq!(complete(&writer, of_deal.id(), call, "Atendeu").await, 200);
        let targets: Vec<ActivityTarget> = follow_ups
            .results()
            .iter()
            .map(|activity| {
                assert_eq!(activity.data().author_id, Some(writer.user_id()));
                match activity.data().content {
                    ActivityContent::Record { target, .. } => target,
                    ActivityContent::History { .. } => panic!("not a record"),
                }
            })
            .collect();
        let contact_id = of_contact.data().contact_id;
        assert_eq!(
            targets,
            [
                ActivityTarget::Contact(contact_id),
                ActivityTarget::Deal(deal_id)
            ]
        );
        assert_eq!(follow_ups.events().len(), 5);
        let changes = &follow_ups.events()[0].payload["changes"];
        assert_eq!(*changes, serde_json::json!({ "completed": true }));
    }
}
