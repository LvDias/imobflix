use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::{FollowUpFields, FollowUpView, require_property, scope_of_assignee};
use crate::application::attempt::Attempt;
use crate::application::audit::follow_up_event;
use crate::application::ports::{MemberDirectory, PropertyDirectory};
use crate::application::repositories::traits::FollowUpRepository;
use crate::enterprise::entities::FollowUp;

pub struct RegisterFollowUpRequest {
    pub action_id: Option<Uuid>,
    pub fields: FollowUpFields,
}

pub struct RegisterFollowUpResponse {
    pub data: FollowUpView,
}

pub struct RegisterFollowUpUseCase {
    follow_up_repository: Arc<dyn FollowUpRepository>,
    members: Arc<dyn MemberDirectory>,
    properties: Arc<dyn PropertyDirectory>,
}

impl RegisterFollowUpUseCase {
    pub fn new(
        follow_up_repository: Arc<dyn FollowUpRepository>,
        members: Arc<dyn MemberDirectory>,
        properties: Arc<dyn PropertyDirectory>,
    ) -> Self {
        Self {
            follow_up_repository,
            members,
            properties,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterFollowUpRequest,
    ) -> Result<RegisterFollowUpResponse, UseCaseError> {
        actor.require("customer:write")?;

        let members = self.members.list(actor.workspace_id()).await?;
        let attempt = request.action_id.map(|id| Attempt::new(actor, id));
        if let Some(attempt) = attempt {
            let first = self
                .follow_up_repository
                .registered_by(actor.into(), attempt);
            if let Some(record) = first.await? {
                return Ok(RegisterFollowUpResponse {
                    data: FollowUpView::new(actor, record, &members),
                });
            }
        }
        let data = request.fields.into_data(&members, None)?;
        let follow_up = FollowUp::new(actor.workspace_id(), data)?;
        require_property(&*self.properties, actor, follow_up.data().property_id()).await?;
        let event = follow_up_event(actor, AuditAction::Created, None, &follow_up)?;
        let assignee = scope_of_assignee(actor, &members, follow_up.data());
        let record = self
            .follow_up_repository
            .insert(actor.into(), assignee, &follow_up, attempt, &event)
            .await?;

        Ok(RegisterFollowUpResponse {
            data: FollowUpView::new(actor, record, &members),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::ports::fakes::{InMemoryMemberDirectory, InMemoryPropertyDirectory};
    use crate::application::repositories::fakes::InMemoryFollowUpRepository;
    use crate::application::usecases::follow_up::tests::{fields, person};
    use crate::test_support::actor;

    #[tokio::test]
    async fn the_person_in_charge_is_a_current_member_or_nothing_is_saved() {
        let workspace_id = Uuid::now_v7();
        let [ana, left, elsewhere] = [
            person("Ana Inventada", true),
            person("Bia Inventada", false),
            person("Caio Inventado", true),
        ];
        let follow_ups = Arc::new(InMemoryFollowUpRepository::default());
        let members = InMemoryMemberDirectory::default()
            .with(workspace_id, ana.clone())
            .with(workspace_id, left.clone())
            .with(Uuid::now_v7(), elsewhere.clone());
        let use_case = RegisterFollowUpUseCase::new(
            follow_ups.clone(),
            Arc::new(members),
            Arc::new(InMemoryPropertyDirectory::default()),
        );
        let register = async |actor: &Actor, assignee_id| {
            let fields = fields(assignee_id);
            let request = RegisterFollowUpRequest {
                action_id: None,
                fields,
            };
            use_case.handle(actor, request).await
        };

        let writer = actor(workspace_id, &["customer:write"]);
        for id in [left.id, elsewhere.id, ana.user_id, Uuid::now_v7()] {
            let error = register(&writer, id).await.err().unwrap();
            assert_eq!(error.status().as_u16(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some("assignee_id"));
        }
        let reader = actor(workspace_id, &["customer:read"]);
        let denied = register(&reader, ana.id).await;
        assert!(matches!(denied, Err(UseCaseError::Forbidden)));
        assert!(follow_ups.follow_ups().is_empty() && follow_ups.events().is_empty());

        let saved = register(&writer, ana.id).await.unwrap().data;
        assert_eq!(saved.record.follow_up.data().assignee_id, Some(ana.user_id));
        assert_eq!(saved.assignee, Some(ana));
        let payload = follow_ups.events()[0].payload.to_string();
        assert!(payload.contains("follow_up") && !payload.contains("reservado"));
    }
}
