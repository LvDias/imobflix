use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};

use crate::application::audit::label_event;
use crate::application::repositories::traits::LabelRepository;
use crate::enterprise::entities::Label;
use crate::enterprise::value_objects::LabelColor;

pub struct RegisterLabelRequest {
    pub name: String,
    pub color: LabelColor,
}

pub struct RegisterLabelResponse {
    pub data: Label,
}

pub struct RegisterLabelUseCase {
    label_repository: Arc<dyn LabelRepository>,
}

impl RegisterLabelUseCase {
    pub fn new(label_repository: Arc<dyn LabelRepository>) -> Self {
        Self { label_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterLabelRequest,
    ) -> Result<RegisterLabelResponse, UseCaseError> {
        actor.require("customer:write")?;

        let label = Label::new(actor.workspace_id(), request.name, request.color)?;
        let audit = label_event(actor, AuditAction::Created, None, &label)?;
        self.label_repository
            .register(actor.into(), &label, audit)
            .await?;

        Ok(RegisterLabelResponse { data: label })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryLabelRepository;
    use crate::enterprise::entities::MAX_LABELS;
    use crate::test_support::actor;

    #[tokio::test]
    async fn names_are_unique_and_a_workspace_has_at_most_50() {
        let repository = Arc::new(InMemoryLabelRepository::default());
        let use_case = RegisterLabelUseCase::new(repository.clone());
        let writer = actor(Uuid::now_v7(), &["customer:write"]);
        let register = async |who: &Actor, name: String| {
            let color = LabelColor::Green;
            use_case
                .handle(who, RegisterLabelRequest { name, color })
                .await
                .map(|response| response.data)
                .map_err(|error| (error.status().as_u16(), error.body().error.field))
        };
        let on_name = Some((422, Some("name".to_string())));

        let vip = register(&writer, "Vip".into()).await.ok().unwrap();
        let audit = &repository.audits()[0].payload;
        assert_eq!(audit["entity"], "label");
        assert_eq!(audit["entity_id"], json!(vip.id()));
        assert_eq!(
            audit["changes"],
            json!({ "name": { "changed": true }, "color": "green" })
        );
        assert_eq!(register(&writer, "VIP".into()).await.err(), on_name);
        assert_eq!(register(&writer, " ".into()).await.err(), on_name);
        for number in 1..MAX_LABELS {
            assert!(
                register(&writer, format!("Etiqueta {number}"))
                    .await
                    .is_ok()
            );
        }
        assert_eq!(register(&writer, "Mais uma".into()).await.err(), on_name);
        assert_eq!(repository.audits().len(), MAX_LABELS);

        let elsewhere = actor(Uuid::now_v7(), &["customer:write"]);
        assert!(register(&elsewhere, "Vip".into()).await.is_ok());
        let reader = actor(writer.workspace_id(), &["customer:read"]);
        let refused = register(&reader, "Outra".into()).await.err();
        assert_eq!(refused, Some((403, None)));
    }
}
