use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use super::{author_member_id, refuse_answered, require_change};
use crate::application::audit::activity_event;
use crate::application::repositories::traits::ActivityRepository;
use crate::enterprise::entities::Activity;

pub struct RemoveActivityRequest {
    pub id: Uuid,
}

pub struct RemoveActivityResponse {
    pub data: Activity,
}

pub struct RemoveActivityUseCase {
    activity_repository: Arc<dyn ActivityRepository>,
}

impl RemoveActivityUseCase {
    pub fn new(activity_repository: Arc<dyn ActivityRepository>) -> Self {
        Self {
            activity_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveActivityRequest,
    ) -> Result<RemoveActivityResponse, UseCaseError> {
        actor.require("customer:write")?;

        let data = self
            .activity_repository
            .find_record(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("activity"))?;
        require_change(actor, &data)?;
        refuse_answered(&data)?;
        let event = activity_event(actor, AuditAction::Deleted, Some(&data), &data)?;
        self.activity_repository
            .remove(actor.into(), author_member_id(actor, &data), &data, &event)
            .await?;

        Ok(RemoveActivityResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryActivityRepository;
    use crate::application::repositories::traits::TimelineItem;
    use crate::application::usecases::activity::tests::call;
    use crate::test_support::actor;

    #[tokio::test]
    async fn a_record_leaves_once_by_the_hand_of_its_author_or_a_manager() {
        let workspace_id = Uuid::now_v7();
        let author = actor(workspace_id, &["customer:write"]);
        let saved = call(workspace_id, author.user_id());
        let id = saved.id();
        let activities = Arc::new(InMemoryActivityRepository::default().with(TimelineItem {
            activity: saved,
            contact_name: None,
            property_title: None,
        }));
        let use_case = RemoveActivityUseCase::new(activities.clone());
        let remove = async |actor: &Actor| {
            let result = use_case.handle(actor, RemoveActivityRequest { id }).await;
            result.map_or_else(|error| error.status().as_u16(), |_| 200)
        };

        let colleague = actor(workspace_id, &["customer:write"]);
        let stranger = actor(Uuid::now_v7(), &["customer:write", "customer:manage"]);
        assert_eq!(remove(&colleague).await, 403);
        assert_eq!(remove(&stranger).await, 404);
        assert_eq!(remove(&author).await, 200);
        assert_eq!(remove(&author).await, 404);
        assert_eq!(activities.events().len(), 1);
        assert_eq!(activities.events()[0].payload["action"], "deleted");
    }
}
