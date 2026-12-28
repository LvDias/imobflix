use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::deal_event;
use crate::application::repositories::traits::{
    DealOutcome, DealRepository, HoldTakes, StageRepository,
};
use crate::enterprise::entities::{Deal, DealData, DealEnding, Funnel, HistoryChange};
use crate::enterprise::value_objects::text::{self, LONG};
use crate::enterprise::value_objects::{LossReason, StageKind};

pub struct LoseDealRequest {
    pub id: Uuid,
    pub version: i64,
    pub reason: LossReason,
    pub text: Option<String>,
    pub confirmed: HoldTakes,
}

pub struct LoseDealResponse {
    pub data: Deal,
}

pub struct LoseDealUseCase {
    stage_repository: Arc<dyn StageRepository>,
    deal_repository: Arc<dyn DealRepository>,
}

impl LoseDealUseCase {
    pub fn new(
        stage_repository: Arc<dyn StageRepository>,
        deal_repository: Arc<dyn DealRepository>,
    ) -> Self {
        Self {
            stage_repository,
            deal_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: LoseDealRequest,
    ) -> Result<LoseDealResponse, UseCaseError> {
        actor.require("customer:write")?;

        let text = text::paragraph("text", request.text, LONG)?;
        match (request.reason, &text) {
            (LossReason::Other, None) => {
                return Err(UseCaseError::validation("text", "Conte o que aconteceu."));
            }
            (LossReason::Other, Some(_)) | (_, None) => {}
            (_, Some(_)) => {
                return Err(UseCaseError::validation(
                    "text",
                    "Só o motivo Outro tem texto.",
                ));
            }
        }
        let workspace_id = actor.workspace_id();
        let before = self
            .deal_repository
            .find_by_id(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("deal".into()));
        }
        match before.data().ending {
            None => {}
            Some(DealEnding::Closed(_)) => {
                return Err(UseCaseError::Refused(
                    "Reabra o negócio antes de marcar como perdido.".into(),
                ));
            }
            Some(DealEnding::Lost(_)) => {
                return Err(UseCaseError::Refused(
                    "Este negócio já está marcado como perdido.".into(),
                ));
            }
        }

        let stages = self.stage_repository.list(workspace_id).await?;
        let funnel = Funnel::with(workspace_id, Some(before.data().stage_id), stages);
        let lost_stage = funnel
            .stages()
            .iter()
            .find(|stage| stage.kind() == StageKind::Lost)
            .ok_or_else(|| UseCaseError::Internal("no lost stage".into()))?;
        let after = before.updated(DealData {
            stage_id: lost_stage.id(),
            ending: Some(DealEnding::Lost(request.reason)),
            ..before.data().clone()
        })?;
        let events = [deal_event(
            actor,
            AuditAction::Updated,
            Some(&before),
            &after,
        )?];
        let outcome = DealOutcome {
            actor,
            before: &before,
            after: &after,
            change: HistoryChange::DealLost {
                reason: Some(request.reason),
                text,
            },
            checked_contacts: Vec::new(),
            events: &events,
            requests: None,
            confirmed: request.confirmed,
        };
        self.deal_repository
            .conclude(actor.into(), outcome, actor.user_id())
            .await?;

        Ok(LoseDealResponse { data: after })
    }
}
