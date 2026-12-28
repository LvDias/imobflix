use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::stage_event;
use crate::application::repositories::traits::StageRepository;
use crate::enterprise::entities::{Funnel, Stage};
use crate::enterprise::value_objects::SimpleStage;

pub struct UpdateStageRequest {
    pub id: Uuid,
    /// None: as it is, also when somebody else has just changed it.
    pub name: Option<String>,
    /// What the captor of a property reads. None: as it is.
    pub simple: Option<SimpleStage>,
}

pub struct UpdateStageResponse {
    pub data: Stage,
}

pub struct UpdateStageUseCase {
    stage_repository: Arc<dyn StageRepository>,
}

impl UpdateStageUseCase {
    pub fn new(stage_repository: Arc<dyn StageRepository>) -> Self {
        Self { stage_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateStageRequest,
    ) -> Result<UpdateStageResponse, UseCaseError> {
        actor.require("workspace:write")?;
        if request.name.is_none() && request.simple.is_none() {
            return Err(UseCaseError::validation("name", "Dê um nome à etapa."));
        }

        let workspace_id = actor.workspace_id();
        let stages = self.stage_repository.list(workspace_id).await?;
        let before = Funnel::with(workspace_id, Some(request.id), stages);
        let mut after = match request.name {
            Some(name) => before.renamed(request.id, name)?,
            None => before.clone(),
        };
        if let Some(simple) = request.simple {
            if actor.agency_member_id().is_none() {
                return Err(UseCaseError::validation(
                    "simple_stage",
                    "Só uma imobiliária tem esta opção.",
                ));
            }
            after = after.shown_as(request.id, simple)?;
        }
        let find = |funnel: &Funnel| {
            funnel
                .find(request.id)
                .cloned()
                .ok_or(UseCaseError::NotFound("stage"))
        };
        let (old, stage) = (find(&before)?, find(&after)?);
        if old != stage {
            let event = stage_event(actor, AuditAction::Updated, Some(&old), &stage)?;
            self.stage_repository
                .save(actor.into(), &before, &after, &[event])
                .await?;
        }

        Ok(UpdateStageResponse { data: stage })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::repositories::fakes::InMemoryStageRepository;
    use crate::test_support::actor;

    #[tokio::test]
    async fn renaming_documentation_keeps_its_kind_and_the_same_name_changes_nothing() {
        let repository = Arc::new(InMemoryStageRepository::default());
        let use_case = UpdateStageUseCase::new(repository.clone());
        let workspace_id = Uuid::now_v7();
        let documentation = repository.list(workspace_id).await.unwrap()[4].clone();
        let request = || UpdateStageRequest {
            id: documentation.id(),
            name: Some("Papelada".into()),
            simple: None,
        };

        let broker = actor(workspace_id, &["customer:read", "customer:write"]);
        let refused = use_case.handle(&broker, request()).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));

        let owner = actor(workspace_id, &["workspace:write"]);
        for _ in 0..2 {
            let stage = use_case.handle(&owner, request()).await.unwrap().data;
            assert_eq!(stage.name(), "Papelada");
            assert_eq!(stage.kind(), documentation.kind());
        }
        let events = repository.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].payload["changes"], json!({ "name": "Papelada" }));

        // An individual account has nobody else who captures, and an agency says it in the audit.
        let chosen = || UpdateStageRequest {
            simple: Some(SimpleStage::Visit),
            ..request()
        };
        let refused = use_case.handle(&owner, chosen()).await;
        assert!(matches!(refused, Err(UseCaseError::Validation { .. })));
        let of_agency = owner.clone().in_agency(Uuid::now_v7());
        let stage = use_case.handle(&of_agency, chosen()).await.unwrap().data;
        assert_eq!(stage.simple(), SimpleStage::Visit);
        let events = repository.events();
        assert_eq!(events.len(), 2);
        assert_eq!(
            events[1].payload["changes"],
            json!({ "simple_stage": "visit" })
        );

        // The name that another person gave meanwhile stays, and there is something to change.
        let only_simple = |simple| UpdateStageRequest {
            name: None,
            simple,
            ..request()
        };
        let proposal = only_simple(Some(SimpleStage::Proposal));
        let stage = use_case.handle(&of_agency, proposal).await.unwrap().data;
        assert_eq!(stage.name(), "Papelada");
        assert_eq!(stage.simple(), SimpleStage::Proposal);
        let nothing = use_case.handle(&of_agency, only_simple(None)).await;
        assert_eq!(nothing.err().unwrap().status(), 422);
        assert_eq!(repository.events().len(), 3);

        let stranger = actor(Uuid::now_v7(), &["workspace:write"]);
        let refused = use_case.handle(&stranger, request()).await;
        assert!(matches!(refused, Err(UseCaseError::NotFound("stage"))));
    }
}
