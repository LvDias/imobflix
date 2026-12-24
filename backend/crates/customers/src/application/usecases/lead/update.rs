use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use uuid::Uuid;

use crate::application::audit::lead_event;
use crate::application::repositories::traits::LeadRepository;
use crate::enterprise::entities::{Lead, LeadData, Utm};
use crate::enterprise::value_objects::{LeadIntent, LeadSource};

#[derive(Default)]
pub struct LeadChanges {
    pub intent: Option<LeadIntent>,
    pub source: Option<Option<LeadSource>>,
    pub campaign: Option<Option<String>>,
    pub utm_source: Option<Option<String>>,
    pub utm_medium: Option<Option<String>>,
    pub utm_campaign: Option<Option<String>>,
    pub utm_term: Option<Option<String>>,
    pub utm_content: Option<Option<String>>,
    pub property_of_interest: Option<Option<String>>,
    pub down_payment_cents: Option<Option<i64>>,
    pub desired_installment_cents: Option<Option<i64>>,
    pub message: Option<Option<String>>,
}

pub struct UpdateLeadRequest {
    pub id: Uuid,
    pub version: i64,
    pub changes: LeadChanges,
}

pub struct UpdateLeadResponse {
    pub data: Lead,
}

pub struct UpdateLeadUseCase {
    lead_repository: Arc<dyn LeadRepository>,
}

impl UpdateLeadUseCase {
    pub fn new(lead_repository: Arc<dyn LeadRepository>) -> Self {
        Self { lead_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateLeadRequest,
    ) -> Result<UpdateLeadResponse, UseCaseError> {
        actor.require("customer:write")?;

        let before = self
            .lead_repository
            .find_by_id(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("lead"))?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("lead".into()));
        }
        let changes = request.changes;
        let old = before.data().clone();
        let source = changes.source.unwrap_or(old.source);
        if source != old.source {
            LeadSource::chosen_by_person(source)?;
            if old.source == Some(LeadSource::Site) {
                return Err(UseCaseError::validation(
                    "source",
                    "Quem veio pelo site continua com a origem Site.",
                ));
            }
        }
        let after = before.updated(LeadData {
            intent: changes.intent.unwrap_or(old.intent),
            source,
            campaign: changes.campaign.unwrap_or(old.campaign),
            utm: Utm {
                source: changes.utm_source.unwrap_or(old.utm.source),
                medium: changes.utm_medium.unwrap_or(old.utm.medium),
                campaign: changes.utm_campaign.unwrap_or(old.utm.campaign),
                term: changes.utm_term.unwrap_or(old.utm.term),
                content: changes.utm_content.unwrap_or(old.utm.content),
            },
            property_of_interest: changes
                .property_of_interest
                .unwrap_or(old.property_of_interest),
            down_payment_cents: changes.down_payment_cents.unwrap_or(old.down_payment_cents),
            desired_installment_cents: changes
                .desired_installment_cents
                .unwrap_or(old.desired_installment_cents),
            message: changes.message.unwrap_or(old.message),
            ..old
        })?;
        if after.data() == before.data() {
            return Ok(UpdateLeadResponse { data: before });
        }
        let event = lead_event(actor, AuditAction::Updated, Some(&before), &after)?;
        self.lead_repository
            .update(actor.into(), &before, &after, &event)
            .await?;

        Ok(UpdateLeadResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::clock;

    use super::*;
    use crate::application::repositories::fakes::InMemoryLeadRepository;
    use crate::test_support::actor;

    fn lead(source: Option<LeadSource>) -> Lead {
        let data = LeadData {
            contact_id: Uuid::now_v7(),
            deal_id: Uuid::now_v7(),
            intent: LeadIntent::Buy,
            source,
            campaign: None,
            utm: Utm::default(),
            property_of_interest: None,
            down_payment_cents: Some(100),
            desired_installment_cents: None,
            message: Some("Mensagem reservada".into()),
            received_at: clock::now(),
            external_reference: None,
        };
        Lead::new(Uuid::now_v7(), data).unwrap()
    }

    #[tokio::test]
    async fn a_partial_update_keeps_the_rest_and_its_audit_has_no_typed_text() {
        let lead = lead(None);
        let repository = Arc::new(InMemoryLeadRepository::default().with(lead.clone()));
        let use_case = UpdateLeadUseCase::new(repository.clone());
        let request = |version| UpdateLeadRequest {
            id: lead.id(),
            version,
            changes: LeadChanges {
                source: Some(Some(LeadSource::Ad)),
                campaign: Some(Some("Campanha reservada".into())),
                down_payment_cents: Some(None),
                ..LeadChanges::default()
            },
        };

        let writer = actor(lead.workspace_id(), &["customer:write"]);
        let updated = use_case.handle(&writer, request(1)).await.unwrap().data;
        assert_eq!(updated.version(), 2);
        assert_eq!(updated.data().down_payment_cents, None);
        assert_eq!(updated.data().message, lead.data().message);
        assert_eq!(
            repository.events()[0].payload["changes"],
            json!({
                "source": "ad",
                "campaign": { "changed": true },
                "down_payment_cents": { "changed": true },
            })
        );

        let stale = use_case.handle(&writer, request(1)).await;
        assert!(matches!(stale, Err(UseCaseError::Conflict(_))));
        use_case.handle(&writer, request(2)).await.unwrap();
        assert_eq!(repository.events().len(), 1);
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        let refused = use_case.handle(&stranger, request(2)).await;
        assert!(matches!(refused, Err(UseCaseError::NotFound("lead"))));
        let reader = actor(lead.workspace_id(), &["customer:read"]);
        let refused = use_case.handle(&reader, request(2)).await;
        assert!(matches!(refused, Err(UseCaseError::Forbidden)));
    }

    #[tokio::test]
    async fn the_source_site_neither_enters_nor_leaves_by_hand() {
        for (old, new, accepted) in [
            (None, Some(LeadSource::Site), false),
            (Some(LeadSource::Site), Some(LeadSource::Ad), false),
            (Some(LeadSource::Site), None, false),
            (Some(LeadSource::Site), Some(LeadSource::Site), true),
        ] {
            let lead = lead(old);
            let repository = InMemoryLeadRepository::default().with(lead.clone());
            let use_case = UpdateLeadUseCase::new(Arc::new(repository));
            let request = UpdateLeadRequest {
                id: lead.id(),
                version: 1,
                changes: LeadChanges {
                    source: Some(new),
                    intent: Some(LeadIntent::Sell),
                    ..LeadChanges::default()
                },
            };
            let writer = actor(lead.workspace_id(), &["customer:write"]);
            match use_case.handle(&writer, request).await {
                Ok(response) => {
                    assert!(accepted);
                    assert_eq!(response.data.data().source, old);
                }
                Err(error) => {
                    assert!(!accepted);
                    assert_eq!(error.body().error.field.as_deref(), Some("source"));
                }
            }
        }
    }
}
