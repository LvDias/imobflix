use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::{LabelRepository, LabelUsage};

pub struct ListLabelsRequest;

pub struct ListLabelsResponse {
    pub data: Vec<LabelUsage>,
}

pub struct ListLabelsUseCase {
    label_repository: Arc<dyn LabelRepository>,
}

impl ListLabelsUseCase {
    pub fn new(label_repository: Arc<dyn LabelRepository>) -> Self {
        Self { label_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ListLabelsRequest,
    ) -> Result<ListLabelsResponse, UseCaseError> {
        actor.require("customer:read")?;

        let data = self.label_repository.list(actor.workspace_id()).await?;

        Ok(ListLabelsResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::InMemoryLabelRepository;
    use crate::enterprise::entities::Label;
    use crate::enterprise::value_objects::LabelColor;
    use crate::test_support::actor;

    #[tokio::test]
    async fn only_who_reads_customers_sees_the_labels_of_the_workspace() {
        let workspace_id = Uuid::now_v7();
        let label = |name: &str| {
            Label::new(workspace_id, name.into(), LabelColor::Red)
                .ok()
                .unwrap()
        };
        let repository = InMemoryLabelRepository::default()
            .with(&label("Vip"))
            .with(&label("Lançamento"));
        let use_case = ListLabelsUseCase::new(Arc::new(repository));

        let reader = actor(workspace_id, &["customer:read"]);
        let found = use_case.handle(&reader, ListLabelsRequest).await;
        let names: Vec<String> = found
            .ok()
            .unwrap()
            .data
            .iter()
            .map(|usage| usage.label.name().to_string())
            .collect();
        assert_eq!(names, ["Lançamento", "Vip"]);

        let stranger = actor(Uuid::now_v7(), &["customer:read"]);
        let none = use_case.handle(&stranger, ListLabelsRequest).await;
        assert!(none.ok().unwrap().data.is_empty());
        let finance = actor(workspace_id, &["finance:access"]);
        assert!(matches!(
            use_case.handle(&finance, ListLabelsRequest).await,
            Err(UseCaseError::Forbidden)
        ));
    }
}
