use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::label_event;
use crate::application::repositories::traits::LabelRepository;
use crate::application::scope::READ_ALL_PERMISSION;
use crate::enterprise::entities::Label;
use crate::enterprise::value_objects::LabelColor;

pub struct UpdateLabelRequest {
    pub id: Uuid,
    pub name: Option<String>,
    pub color: Option<LabelColor>,
}

pub struct UpdateLabelResponse {
    pub data: Label,
}

pub struct UpdateLabelUseCase {
    label_repository: Arc<dyn LabelRepository>,
}

impl UpdateLabelUseCase {
    pub fn new(label_repository: Arc<dyn LabelRepository>) -> Self {
        Self { label_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateLabelRequest,
    ) -> Result<UpdateLabelResponse, UseCaseError> {
        actor.require("customer:write")?;
        actor.require(READ_ALL_PERMISSION)?;

        let before = self
            .label_repository
            .find(actor.workspace_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("label"))?;
        let after = before.updated(request.name, request.color)?;
        if after != before {
            let audit = label_event(actor, AuditAction::Updated, Some(&before), &after)?;
            self.label_repository
                .update(actor.into(), &before, &after, audit)
                .await?;
        }

        Ok(UpdateLabelResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryLabelRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn an_update_is_partial_audited_and_only_in_the_workspace() {
        let workspace_id = Uuid::now_v7();
        let label = |name: &str| {
            Label::new(workspace_id, name.into(), LabelColor::Red)
                .ok()
                .unwrap()
        };
        let (vip, other) = (label("Vip"), label("Revenda"));
        let repository = Arc::new(InMemoryLabelRepository::default().with(&vip).with(&other));
        let use_case = UpdateLabelUseCase::new(repository.clone());
        let update = async |who: &Actor, name: Option<&str>, color| {
            let request = UpdateLabelRequest {
                id: vip.id(),
                name: name.map(Into::into),
                color,
            };
            use_case
                .handle(who, request)
                .await
                .map(|response| (response.data.name().to_string(), response.data.color()))
                .map_err(|error| error.status().as_u16())
        };
        let writer = actor(workspace_id, &["customer:write"]);

        let same = update(&writer, Some(" Vip "), Some(LabelColor::Red)).await;
        assert_eq!(same, Ok(("Vip".into(), LabelColor::Red)));
        assert!(repository.audits().is_empty());
        let painted = update(&writer, None, Some(LabelColor::Blue)).await;
        assert_eq!(painted, Ok(("Vip".into(), LabelColor::Blue)));
        let renamed = update(&writer, Some("VIP"), None).await;
        assert_eq!(renamed, Ok(("VIP".into(), LabelColor::Blue)));
        let changes: Vec<_> = repository
            .audits()
            .iter()
            .map(|audit| audit.payload["changes"].clone())
            .collect();
        assert_eq!(
            changes,
            [
                json!({ "color": "blue" }),
                json!({ "name": { "changed": true } })
            ]
        );

        assert_eq!(update(&writer, Some("revenda"), None).await, Err(422));
        assert_eq!(update(&writer, Some(""), None).await, Err(422));
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        assert_eq!(update(&stranger, Some("Minha"), None).await, Err(404));
        let reader = actor(workspace_id, &["customer:read"]);
        assert_eq!(update(&reader, Some("Minha"), None).await, Err(403));
        assert_eq!(repository.audits().len(), 2);
    }
}
