use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::FollowUpView;
use crate::application::audit::follow_up_event;
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::FollowUpRepository;

pub struct RemoveFollowUpRequest {
    pub id: Uuid,
}

pub struct RemoveFollowUpResponse {
    pub data: FollowUpView,
}

pub struct RemoveFollowUpUseCase {
    follow_up_repository: Arc<dyn FollowUpRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl RemoveFollowUpUseCase {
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
        request: RemoveFollowUpRequest,
    ) -> Result<RemoveFollowUpResponse, UseCaseError> {
        actor.require("customer:write")?;

        let record = self
            .follow_up_repository
            .find(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("follow_up"))?;
        let follow_up = &record.follow_up;
        follow_up.require_open()?;
        let members = self.members.list(actor.workspace_id()).await?;
        let event = follow_up_event(actor, AuditAction::Deleted, Some(follow_up), follow_up)?;
        self.follow_up_repository
            .remove(actor.into(), follow_up, &event)
            .await?;

        Ok(RemoveFollowUpResponse {
            data: FollowUpView::new(actor, record, &members),
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;

    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryFollowUpRepository;
    use crate::application::usecases::follow_up::tests::{follow_up, person};
    use crate::enterprise::entities::FollowUp;
    use crate::test_support::actor;

    #[tokio::test]
    async fn an_open_one_leaves_once_and_a_completed_one_stays() {
        let workspace_id = Uuid::now_v7();
        let ana = person("Ana Inventada", true);
        let open = follow_up(workspace_id, &ana);
        let done = open.completed(clock::now()).unwrap();
        let done = FollowUp::restore(
            Uuid::now_v7(),
            workspace_id,
            done.completed_at(),
            done.data().clone(),
        );
        let follow_ups = Arc::new(
            InMemoryFollowUpRepository::default()
                .with(open.clone())
                .with(done.clone()),
        );
        let use_case = RemoveFollowUpUseCase::new(
            follow_ups.clone(),
            Arc::new(InMemoryMemberDirectory::default().with(workspace_id, ana)),
        );
        let remove = async |actor: &Actor, id| {
            let result = use_case.handle(actor, RemoveFollowUpRequest { id }).await;
            result.map_or_else(|error| error.status().as_u16(), |_| 200)
        };

        let writer = actor(workspace_id, &["customer:write"]);
        let reader = actor(workspace_id, &["customer:read"]);
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        assert_eq!(remove(&reader, open.id()).await, 403);
        assert_eq!(remove(&stranger, open.id()).await, 404);
        assert_eq!(remove(&writer, done.id()).await, 409);
        assert_eq!(remove(&writer, open.id()).await, 200);
        assert_eq!(remove(&writer, open.id()).await, 404);
        assert!(follow_ups.follow_ups() == [done]);
        assert_eq!(follow_ups.events().len(), 1);
    }
}
