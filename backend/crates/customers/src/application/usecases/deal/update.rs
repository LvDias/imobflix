use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::assigned_users;
use crate::application::audit::deal_event;
use crate::application::ports::MemberDirectory;
use crate::application::repositories::traits::DealRepository;
use crate::enterprise::entities::{Deal, DealData, DealParty, Property};
use crate::enterprise::value_objects::{Fee, PropertyUse};

#[derive(Default)]
pub struct DealChanges {
    pub property_title: Option<Option<String>>,
    pub development: Option<Option<String>>,
    pub floor_plan: Option<Option<String>>,
    pub property_use: Option<Option<PropertyUse>>,
    pub property_type: Option<Option<String>>,
    pub value_cents: Option<Option<i64>>,
    pub fee: Option<Option<Fee>>,
    pub contract_url: Option<Option<String>>,
    pub description: Option<Option<String>>,
    pub due_on: Option<Option<Date>>,
    pub assignee_ids: Option<Vec<Uuid>>,
    pub parties: Option<Vec<DealParty>>,
}

pub struct UpdateDealRequest {
    pub id: Uuid,
    pub version: i64,
    pub changes: DealChanges,
}

pub struct UpdateDealResponse {
    pub data: Deal,
}

pub struct UpdateDealUseCase {
    deal_repository: Arc<dyn DealRepository>,
    members: Arc<dyn MemberDirectory>,
}

impl UpdateDealUseCase {
    pub fn new(
        deal_repository: Arc<dyn DealRepository>,
        members: Arc<dyn MemberDirectory>,
    ) -> Self {
        Self {
            deal_repository,
            members,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateDealRequest,
    ) -> Result<UpdateDealResponse, UseCaseError> {
        actor.require("customer:write")?;
        let changes = request.changes;
        let sees_fee = actor.require("deal:close").is_ok();
        if changes.fee.is_some() && !sees_fee {
            return Err(UseCaseError::Forbidden);
        }
        if changes.contract_url.is_some() {
            actor.require("customer:document")?;
        }

        let before = self
            .deal_repository
            .find_by_id(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("deal".into()));
        }
        let receivers = changes.assignee_ids.clone().unwrap_or_default();
        let assignees = match changes.assignee_ids {
            Some(ids) => {
                let members = self.members.list(actor.workspace_id()).await?;
                Some(assigned_users(&members, &ids)?)
            }
            None => None,
        };
        let old = before.data().clone();
        let after = before.updated(DealData {
            property: Property {
                title: changes.property_title.unwrap_or(old.property.title),
                development: changes.development.unwrap_or(old.property.development),
                floor_plan: changes.floor_plan.unwrap_or(old.property.floor_plan),
                property_use: changes.property_use.unwrap_or(old.property.property_use),
                property_type: changes.property_type.unwrap_or(old.property.property_type),
            },
            value_cents: changes.value_cents.unwrap_or(old.value_cents),
            fee: changes.fee.unwrap_or(old.fee),
            contract_url: changes.contract_url.unwrap_or(old.contract_url),
            description: changes.description.unwrap_or(old.description),
            due_on: changes.due_on.unwrap_or(old.due_on),
            assignees: assignees.unwrap_or(old.assignees),
            parties: changes.parties.unwrap_or(old.parties),
            ..old
        })?;
        if after.data() == before.data() {
            return Ok(UpdateDealResponse { data: before });
        }
        if before.has_locked_changes(after.data()) {
            return Err(UseCaseError::Refused(
                "Este negócio está fechado. Reabra para mudar imóvel, valor ou participantes."
                    .into(),
            ));
        }
        let (old, new) = (before.data(), after.data());
        let repriced = old.value_cents != new.value_cents || old.fee != new.fee;
        if let Some(fee) = new.fee.filter(|_| sees_fee && repriced) {
            fee.within(new.value_cents)?;
        }
        let event = deal_event(actor, AuditAction::Updated, Some(&before), &after)?;
        self.deal_repository
            .update(
                actor.into(),
                &receivers,
                &before,
                &after,
                actor.user_id(),
                &event,
            )
            .await?;

        Ok(UpdateDealResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::ports::fakes::InMemoryMemberDirectory;
    use crate::application::repositories::fakes::InMemoryDealRepository;
    use crate::test_support::{actor, buyer, deal_with, member};

    #[tokio::test]
    async fn omitted_fields_stay_null_clears_and_free_text_stays_out_of_the_audit() {
        let workspace_id = Uuid::now_v7();
        let deal = deal_with(workspace_id, Uuid::now_v7(), vec![buyer(Uuid::now_v7())]);
        let id = deal.id();
        let ana = member("Ana Inventada", true);
        let deals = Arc::new(InMemoryDealRepository::default().with(deal));
        let use_case = UpdateDealUseCase::new(
            deals.clone(),
            Arc::new(InMemoryMemberDirectory::default().with(workspace_id, ana.clone())),
        );
        let writer = actor(workspace_id, &["customer:write"]);
        let update = async |version, changes| {
            let request = UpdateDealRequest {
                id,
                version,
                changes,
            };
            use_case.handle(&writer, request).await
        };

        let filled = DealChanges {
            property_title: Some(Some("Casa Inventada".into())),
            description: Some(Some("Texto reservado".into())),
            value_cents: Some(Some(100)),
            assignee_ids: Some(vec![ana.id]),
            ..DealChanges::default()
        };
        let first = update(1, filled).await.unwrap().data;
        assert_eq!(first.version(), 2);
        assert_eq!(first.data().assignees, [ana.user_id]);
        let changes = &deals.events()[0].payload["changes"];
        assert_eq!(
            *changes,
            json!({
                "property_title": { "changed": true },
                "description": { "changed": true },
                "value_cents": 100,
                "assignees": [ana.user_id],
            })
        );

        let cleared = DealChanges {
            value_cents: Some(None),
            assignee_ids: Some(vec![]),
            ..DealChanges::default()
        };
        let second = update(2, cleared).await.unwrap().data;
        assert_eq!(second.data().value_cents, None);
        assert!(second.data().assignees.is_empty());
        assert_eq!(
            second.data().property.title.as_deref(),
            Some("Casa Inventada")
        );

        let same = update(3, DealChanges::default()).await.unwrap().data;
        assert_eq!(same.version(), 3);
        assert_eq!(deals.events().len(), 2);
    }

    #[tokio::test]
    async fn a_stale_version_is_409_and_refused_people_change_nothing() {
        let workspace_id = Uuid::now_v7();
        let deal = deal_with(workspace_id, Uuid::now_v7(), vec![buyer(Uuid::now_v7())]);
        let left = member("Bia Inventada", false);
        let deals = Arc::new(InMemoryDealRepository::default().with(deal.clone()));
        let use_case = UpdateDealUseCase::new(
            deals.clone(),
            Arc::new(InMemoryMemberDirectory::default().with(workspace_id, left.clone())),
        );
        let update = async |actor: &Actor, version, changes| {
            let request = UpdateDealRequest {
                id: deal.id(),
                version,
                changes,
            };
            let error = use_case.handle(actor, request).await.err().unwrap();
            (error.status().as_u16(), error.body().error.field)
        };
        let assign = |id| DealChanges {
            assignee_ids: Some(vec![id]),
            ..DealChanges::default()
        };
        let nobody = DealChanges {
            parties: Some(vec![]),
            ..DealChanges::default()
        };

        let writer = actor(workspace_id, &["customer:write"]);
        let assignees = Some("assignee_ids".to_string());
        assert_eq!(
            update(&writer, 1, assign(left.id)).await,
            (422, assignees.clone())
        );
        assert_eq!(
            update(&writer, 1, assign(Uuid::now_v7())).await,
            (422, assignees)
        );
        assert_eq!(
            update(&writer, 1, nobody).await,
            (422, Some("parties".into()))
        );
        assert_eq!(
            update(&writer, 2, DealChanges::default()).await,
            (409, None)
        );
        let stranger = actor(Uuid::now_v7(), &["customer:write"]);
        assert_eq!(
            update(&stranger, 1, DealChanges::default()).await,
            (404, None)
        );
        let reader = actor(workspace_id, &["customer:read"]);
        assert_eq!(
            update(&reader, 1, DealChanges::default()).await,
            (403, None)
        );
        assert!(deals.deals() == [deal.clone()]);
        assert!(deals.events().is_empty());
    }
}
