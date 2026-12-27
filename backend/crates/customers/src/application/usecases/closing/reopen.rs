use std::sync::Arc;

use serde_json::json;
use shared_kernel::outbox::DEAL_REOPENED;
use shared_kernel::{Actor, AuditAction, OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::audit::{deal_event, erasure_request_event};
use crate::application::ports::AccountPeople;
use crate::application::repositories::traits::{
    DealOutcome, DealRepository, HoldTakes, RequestsToErase, StageRepository,
};
use crate::enterprise::entities::{Deal, DealData, Funnel, HistoryChange};
use crate::enterprise::value_objects::FunnelKind;
use crate::enterprise::value_objects::text::{self, LONG};

pub struct ReopenDealRequest {
    pub id: Uuid,
    pub version: i64,
    pub stage_id: Uuid,
    pub reason: String,
}

pub struct ReopenDealResponse {
    pub data: Deal,
}

pub struct ReopenDealUseCase {
    stage_repository: Arc<dyn StageRepository>,
    deal_repository: Arc<dyn DealRepository>,
}

impl ReopenDealUseCase {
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
        request: ReopenDealRequest,
    ) -> Result<ReopenDealResponse, UseCaseError> {
        actor.require("customer:write")?;
        actor.require("deal:close")?;

        let reason = text::paragraph("reason", Some(request.reason), LONG)?
            .ok_or_else(|| UseCaseError::validation("reason", "Conte por que está reabrindo."))?;
        let workspace_id = actor.workspace_id();
        let before = self
            .deal_repository
            .find_by_id(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("deal".into()));
        }
        let closing = before
            .closing()
            .ok_or_else(|| UseCaseError::Refused("Este negócio não está fechado.".into()))?;
        let stages = self.stage_repository.list(workspace_id).await?;
        let funnel = Funnel::with(workspace_id, Some(before.data().stage_id), stages);
        if !funnel
            .stages()
            .iter()
            .any(|stage| stage.id() == request.stage_id && stage.kind().is_open())
        {
            return Err(UseCaseError::validation(
                "stage_id",
                "Escolha uma etapa aberta.",
            ));
        }

        let after = before.updated(DealData {
            stage_id: request.stage_id,
            ending: None,
            ..before.data().clone()
        })?;
        let payload = json!({ "deal_id": after.id(), "closing_id": closing.id });
        let mut events = Vec::new();
        // Finance never knew of a rental: there is no commission to take back.
        if funnel.kind() == FunnelKind::Sale {
            events.push(OutboxEvent::new(workspace_id, DEAL_REOPENED, payload));
        }
        events.push(deal_event(
            actor,
            AuditAction::Updated,
            Some(&before),
            &after,
        )?);
        let audit = |change| erasure_request_event(actor, "deal_reopened", change);
        let outcome = DealOutcome {
            actor,
            before: &before,
            after: &after,
            change: HistoryChange::DealReopened {
                reason: Some(reason),
            },
            checked_contacts: Vec::new(),
            events: &events,
            requests: Some(RequestsToErase {
                people: AccountPeople::default(),
                shown: Vec::new(),
                audit: &audit,
            }),
            confirmed: HoldTakes::default(),
        };
        self.deal_repository
            .conclude(actor.into(), outcome, actor.user_id())
            .await?;

        Ok(ReopenDealResponse { data: after })
    }
}
