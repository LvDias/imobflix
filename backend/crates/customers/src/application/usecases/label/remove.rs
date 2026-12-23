use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::label_event;
use crate::application::repositories::traits::LabelRepository;
use crate::application::scope::READ_ALL_PERMISSION;
use crate::enterprise::entities::Label;

pub struct RemoveLabelRequest {
    pub id: Uuid,
}

pub struct RemoveLabelResponse {
    pub data: Label,
}

pub struct RemoveLabelUseCase {
    label_repository: Arc<dyn LabelRepository>,
}

impl RemoveLabelUseCase {
    pub fn new(label_repository: Arc<dyn LabelRepository>) -> Self {
        Self { label_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveLabelRequest,
    ) -> Result<RemoveLabelResponse, UseCaseError> {
        actor.require("customer:write")?;
        actor.require(READ_ALL_PERMISSION)?;

        let label = self
            .label_repository
            .find(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("label"))?;
        let audit = label_event(actor, AuditAction::Deleted, Some(&label), &label)?;
        self.label_repository
            .remove(actor.workspace_id(), label.id(), audit)
            .await?;

        Ok(RemoveLabelResponse { data: label })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::InMemoryLabelRepository;
    use crate::enterprise::value_objects::LabelColor;
    use crate::test_support::actor;

    #[tokio::test]
    async fn a_label_leaves_once_and_only_by_who_writes_in_the_workspace() {
        let workspace_id = Uuid::now_v7();
        let label = Label::new(workspace_id, "Vip".into(), LabelColor::Red)
            .ok()
            .unwrap();
        let repository = Arc::new(InMemoryLabelRepository::default().with(&label));
        let use_case = RemoveLabelUseCase::new(repository.clone());
        let remove = async |who: &Actor| {
            use_case
                .handle(who, RemoveLabelRequest { id: label.id() })
                .await
                .map(|_| ())
                .map_err(|error| error.status().as_u16())
        };

        let reader = actor(workspace_id, &["customer:read"]);
        assert_eq!(remove(&reader).await, Err(403));
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        assert_eq!(remove(&stranger).await, Err(404));
        let writer = actor(workspace_id, &["customer:write"]);
        assert_eq!(remove(&writer).await, Ok(()));
        assert_eq!(remove(&writer).await, Err(404));
        let audits = repository.audits();
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].payload["action"], "deleted");
    }
}
