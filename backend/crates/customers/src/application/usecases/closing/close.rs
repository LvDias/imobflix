use std::sync::Arc;

use serde_json::{Value, json};
use shared_kernel::outbox::DEAL_CLOSED;
use shared_kernel::{Actor, AuditAction, OutboxEvent, UseCaseError, clock};
use time::Date;
use uuid::Uuid;

use crate::application::audit::{deal_event, erasure_request_event};
use crate::application::ports::MemberDirectory;
use crate::application::queries::{DealQuery, MissingToClose};
use crate::application::repositories::traits::{
    DealOutcome, DealRepository, HoldTakes, RequestsToErase, StageRepository,
};
use crate::enterprise::entities::{Closing, Deal, DealData, DealEnding, HistoryChange, Property};
use crate::enterprise::value_objects::{Fee, FunnelKind, MissingDealField, StageKind};

const FIRST_YEAR: i32 = 1900;

pub struct CloseDealRequest {
    pub id: Uuid,
    pub version: i64,
    pub property_title: Option<String>,
    pub sale_value_cents: Option<i64>,
    pub fee: Option<Fee>,
    pub closed_on: Option<Date>,
    pub erasure_request_ids: Vec<Uuid>,
    pub confirmed: HoldTakes,
}

pub enum ClosingAttempt {
    Closed(Box<Deal>),
    Incomplete(MissingToClose),
}

pub struct CloseDealResponse {
    pub data: ClosingAttempt,
}

pub struct CloseDealUseCase {
    stage_repository: Arc<dyn StageRepository>,
    deal_repository: Arc<dyn DealRepository>,
    deal_query: Arc<dyn DealQuery>,
    members: Arc<dyn MemberDirectory>,
}

impl CloseDealUseCase {
    pub fn new(
        stage_repository: Arc<dyn StageRepository>,
        deal_repository: Arc<dyn DealRepository>,
        deal_query: Arc<dyn DealQuery>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            stage_repository,
            deal_repository,
            deal_query,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CloseDealRequest,
    ) -> Result<CloseDealResponse, UseCaseError> {
        actor.require("customer:write")?;
        actor.require("deal:close")?;

        let workspace_id = actor.workspace_id();
        let detail = self
            .deal_query
            .detail(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;
        let before = &detail.deal;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("deal".into()));
        }
        match before.data().ending {
            None => {}
            Some(DealEnding::Closed(_)) => {
                return Err(UseCaseError::Refused(
                    "Este negócio já está fechado.".into(),
                ));
            }
            Some(DealEnding::Lost(_)) => {
                return Err(UseCaseError::Refused(
                    "Volte o negócio para uma etapa aberta antes de fechar.".into(),
                ));
            }
        }

        let funnel = detail.card.funnel;
        let is_rental = funnel == FunnelKind::Rent;
        let draft = if is_rental {
            let sent_a_sale = request.property_title.is_some()
                || request.sale_value_cents.is_some()
                || request.fee.is_some();
            if sent_a_sale {
                return Err(UseCaseError::validation(
                    "sale_value_cents",
                    "Num negócio de aluguel, só a data é registrada aqui.",
                ));
            }
            before.clone()
        } else {
            before.updated(DealData {
                property: Property {
                    title: request.property_title,
                    ..before.data().property.clone()
                },
                value_cents: request.sale_value_cents,
                fee: request.fee,
                ..before.data().clone()
            })?
        };
        let data = draft.data();
        let mut missing = detail.missing_to_close(data);
        if request.closed_on.is_none() {
            missing.deal.push(MissingDealField::ClosedOn);
        }
        let agreed = data.value_cents.zip(data.fee).filter(|_| !is_rental);
        let sale = agreed.and_then(|(value, fee)| {
            let fee_cents = fee.cents(Some(value))?;
            Some((value, fee_cents, fee.percentage(Some(value))?))
        });
        let (true, Some(closed_on), true) = (
            missing.is_empty(),
            request.closed_on,
            is_rental || sale.is_some(),
        ) else {
            return Ok(CloseDealResponse {
                data: ClosingAttempt::Incomplete(missing),
            });
        };
        if let Some((value, fee)) = agreed {
            fee.within(Some(value))?;
        }
        check_date(closed_on)?;

        let stages = self.stage_repository.list(workspace_id).await?;
        let closed_stage = stages
            .iter()
            .find(|stage| stage.funnel() == funnel && stage.kind() == StageKind::Closed)
            .ok_or_else(|| UseCaseError::Internal("no closed stage".into()))?;
        let closing = Closing {
            id: Uuid::now_v7(),
            closed_on,
        };
        let after = before.updated(DealData {
            stage_id: closed_stage.id(),
            ending: Some(DealEnding::Closed(closing)),
            ..data.clone()
        })?;
        let parties: Value = data
            .parties
            .iter()
            .map(|party| json!({ "contact_id": party.contact_id, "role": party.role.as_str() }))
            .collect();
        let mut events = Vec::new();
        // The commission of finance is born from this. A rental has none of its own yet.
        if let Some((sale_value_cents, fee_cents, fee_percentage)) = &sale {
            let payload = json!({
                "deal_id": after.id(),
                "closing_id": closing.id,
                "closed_on": closed_on.to_string(),
                "sale_value_cents": sale_value_cents,
                "fee_cents": fee_cents,
                "fee_percentage": fee_percentage.to_string(),
                "parties": parties,
            });
            events.push(OutboxEvent::new(workspace_id, DEAL_CLOSED, payload));
        }
        events.push(deal_event(
            actor,
            AuditAction::Updated,
            Some(before),
            &after,
        )?);
        let people = self.members.list(workspace_id).await?.into();
        let audit = |change| erasure_request_event(actor, "deal_closed", change);
        let outcome = DealOutcome {
            actor,
            before,
            after: &after,
            change: HistoryChange::DealClosed {
                sale_value_cents: sale.map(|(value, _, _)| value),
            },
            checked_contacts: detail
                .buying()
                .filter(|_| !is_rental)
                .map(|detail| (detail.party.contact_id, detail.version))
                .collect(),
            events: &events,
            requests: Some(RequestsToErase {
                people,
                shown: request.erasure_request_ids,
                audit: &audit,
            }),
            confirmed: request.confirmed,
        };
        self.deal_repository
            .conclude(actor.into(), outcome, actor.user_id())
            .await?;

        Ok(CloseDealResponse {
            data: ClosingAttempt::Closed(Box::new(after)),
        })
    }
}

fn check_date(closed_on: Date) -> Result<(), UseCaseError> {
    let refuse = |message| Err(UseCaseError::validation("closed_on", message));
    if closed_on > clock::business_date(clock::now()) {
        return refuse("A data não pode ser futura.");
    }
    if closed_on.year() < FIRST_YEAR {
        return refuse("Confira o ano da data.");
    }
    Ok(())
}
