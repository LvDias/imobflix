use std::sync::Arc;

use shared_kernel::{Actor, AuditAction, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::assigned_users;
use super::property_link::{
    ONE_LINK, PLAN_WITHOUT_DEVELOPMENT, copy_of, development_to_link, no_link_in_a_rental,
    price_of, property_to_link, require_developments, sees_developments, typed_floor_plan,
    unit_to_link,
};
use crate::application::audit::deal_event;
use crate::application::ports::{MemberDirectory, PropertyDirectory};
use crate::application::repositories::traits::{
    DealEdit, DealRepository, DevelopmentCopied, LinkCopied, PropertyCopied, StageRepository,
};
use crate::enterprise::entities::{Deal, DealData, DealParty, Funnel, Property};
use crate::enterprise::value_objects::{Fee, FunnelKind, PropertyUse};

#[derive(Default)]
pub struct DealChanges {
    pub property_id: Option<Option<Uuid>>,
    pub development_id: Option<Option<Uuid>>,
    pub floor_plan_id: Option<Option<Uuid>>,
    pub unit_id: Option<Option<Uuid>>,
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
    stage_repository: Arc<dyn StageRepository>,
    deal_repository: Arc<dyn DealRepository>,
    members: Arc<dyn MemberDirectory>,
    properties: Arc<dyn PropertyDirectory>,
}

impl UpdateDealUseCase {
    pub fn new(
        stage_repository: Arc<dyn StageRepository>,
        deal_repository: Arc<dyn DealRepository>,
        members: Arc<dyn MemberDirectory>,
        properties: Arc<dyn PropertyDirectory>,
    ) -> Self {
        Self {
            stage_repository,
            deal_repository,
            members,
            properties,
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
        for (field, is_sent) in [
            ("development_id", changes.development_id.is_some()),
            ("floor_plan_id", changes.floor_plan_id.is_some()),
            ("unit_id", changes.unit_id.is_some()),
        ] {
            if is_sent {
                require_developments(self.properties.as_ref(), actor, field)?;
            }
        }
        if changes.unit_id.is_some() && !self.properties.has_units() {
            let message = "Esta unidade não está mais nesta planta.";
            return Err(UseCaseError::validation("unit_id", message));
        }

        let before = self
            .deal_repository
            .find_by_id(actor.into(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("deal"))?;
        if before.version() != request.version {
            return Err(UseCaseError::Conflict("deal".into()));
        }
        let links = [
            changes.property_id,
            changes.development_id,
            changes.floor_plan_id,
            changes.unit_id,
        ];
        if links.iter().any(|sent| matches!(sent, Some(Some(_)))) {
            let workspace_id = actor.workspace_id();
            let stages = self.stage_repository.list(workspace_id).await?;
            let funnel = Funnel::with(workspace_id, Some(before.data().stage_id), stages);
            if funnel.kind() == FunnelKind::Rent {
                return Err(no_link_in_a_rental());
            }
        }
        let receivers = changes.assignee_ids.clone().unwrap_or_default();
        let assignees = match changes.assignee_ids {
            Some(ids) => {
                let members = self.members.list(actor.workspace_id()).await?;
                Some(assigned_users(&members, &ids)?)
            }
            None => None,
        };
        let mut old = before.data().clone();
        let mut linked = None;
        let had = old.property.clone();
        match changes.property_id {
            Some(Some(id)) if had.id != Some(id) => {
                let property = property_to_link(self.properties.as_ref(), actor, id).await?;
                linked = Some(LinkCopied::Property(PropertyCopied::from(&property)));
                // What was copied from a development does not describe the property that takes its place.
                let typed = |text: Option<String>| text.filter(|_| had.development_id.is_none());
                old.property = Property {
                    id: Some(id),
                    title: Some(property.title),
                    development: typed(old.property.development),
                    floor_plan: typed(old.property.floor_plan),
                    property_use: property.property_use,
                    property_type: Some(property.property_type),
                    ..old.property
                };
                old.value_cents = old.value_cents.or(property.sale_price_cents);
            }
            Some(None) => old.property.id = None,
            _ => {}
        }
        let development_id = changes.development_id.unwrap_or(had.development_id);
        let floor_plan_id = match changes.floor_plan_id {
            Some(sent) => sent,
            None => had
                .floor_plan_id
                .filter(|_| development_id == had.development_id),
        };
        if floor_plan_id.is_some() && development_id.is_none() {
            let message = PLAN_WITHOUT_DEVELOPMENT;
            return Err(UseCaseError::validation("floor_plan_id", message));
        }
        if old.property.id.is_some() && development_id.is_some() {
            return Err(match (had.id, sees_developments(self.properties.as_ref(), actor)) {
                (Some(_), _) => UseCaseError::validation("development_id", ONE_LINK),
                (None, true) => UseCaseError::validation("property_id", ONE_LINK),
                (None, false) => UseCaseError::Refused(
                    "Este negócio já está ligado a um cadastro que não aparece agora, e por isso não pode ser ligado a um imóvel."
                        .into(),
                ),
            });
        }
        let is_moved = (development_id, floor_plan_id) != (had.development_id, had.floor_plan_id);
        let unit_id = match changes.unit_id {
            Some(sent) => sent,
            None => had.unit_id.filter(|_| !is_moved),
        };
        if let Some(id) = unit_id.filter(|_| is_moved || unit_id != had.unit_id) {
            let link = [development_id, floor_plan_id];
            let unit = unit_to_link(self.properties.as_ref(), actor, link, id).await?;
            old.value_cents = old.value_cents.or(unit.price_cents);
        }
        match development_id {
            Some(id) if is_moved => {
                let properties = self.properties.as_ref();
                let found = development_to_link(properties, actor, id, floor_plan_id).await?;
                linked = Some(LinkCopied::Development(DevelopmentCopied::from(&found)));
                let typed = typed_floor_plan(properties, actor, &had).await?;
                old.property = copy_of(&found, typed);
                old.value_cents = old.value_cents.or(price_of(&found));
            }
            _ => {
                old.property.development_id = development_id;
                old.property.floor_plan_id = floor_plan_id;
            }
        }
        let after = before.updated(DealData {
            property: Property {
                id: old.property.id,
                development_id: old.property.development_id,
                floor_plan_id: old.property.floor_plan_id,
                unit_id,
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
                DealEdit {
                    receivers: &receivers,
                    before: &before,
                    after: &after,
                    linked,
                    event: &event,
                },
                actor.user_id(),
            )
            .await?;

        Ok(UpdateDealResponse { data: after })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::application::ports::RegisteredProperty;
    use crate::application::ports::fakes::{InMemoryMemberDirectory, InMemoryPropertyDirectory};
    use crate::application::repositories::fakes::{
        InMemoryDealRepository, InMemoryStageRepository,
    };
    use crate::test_support::{actor, buyer, deal_with, member, registered_property};

    #[tokio::test]
    async fn omitted_fields_stay_null_clears_and_free_text_stays_out_of_the_audit() {
        let workspace_id = Uuid::now_v7();
        let deal = deal_with(workspace_id, Uuid::now_v7(), vec![buyer(Uuid::now_v7())]);
        let id = deal.id();
        let ana = member("Ana Inventada", true);
        let deals = Arc::new(InMemoryDealRepository::default().with(deal));
        let use_case = UpdateDealUseCase::new(
            Arc::new(InMemoryStageRepository::default()),
            deals.clone(),
            Arc::new(InMemoryMemberDirectory::default().with(workspace_id, ana.clone())),
            Arc::new(InMemoryPropertyDirectory::default()),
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
            Arc::new(InMemoryStageRepository::default()),
            deals.clone(),
            Arc::new(InMemoryMemberDirectory::default().with(workspace_id, left.clone())),
            Arc::new(InMemoryPropertyDirectory::default()),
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

    #[tokio::test]
    async fn a_link_copies_title_use_and_type_and_the_price_only_into_an_empty_value() {
        let workspace_id = Uuid::now_v7();
        let deal = deal_with(workspace_id, Uuid::now_v7(), vec![buyer(Uuid::now_v7())]);
        let id = deal.id();
        let flat = registered_property();
        let lot = RegisteredProperty {
            title: "Lote, Centro".into(),
            property_use: None,
            property_type: "Lote".into(),
            sale_price_cents: Some(1),
            ..registered_property()
        };
        let deals = Arc::new(InMemoryDealRepository::default().with(deal));
        let use_case = UpdateDealUseCase::new(
            Arc::new(InMemoryStageRepository::default()),
            deals.clone(),
            Arc::new(InMemoryMemberDirectory::default()),
            Arc::new(
                InMemoryPropertyDirectory::default()
                    .with(workspace_id, flat.clone())
                    .with(workspace_id, lot.clone()),
            ),
        );
        let writer = actor(workspace_id, &["customer:write", "property:read"]);
        let update = async |version, changes| {
            let request = UpdateDealRequest {
                id,
                version,
                changes,
            };
            use_case.handle(&writer, request).await.unwrap().data
        };
        let link = |id| DealChanges {
            property_id: Some(id),
            ..DealChanges::default()
        };
        let copy_of = |property: &RegisteredProperty| Property {
            id: Some(property.id),
            title: Some(property.title.clone()),
            property_use: property.property_use,
            property_type: Some(property.property_type.clone()),
            ..Property::default()
        };

        let linked = update(1, link(Some(flat.id))).await;
        assert!(linked.data().property == copy_of(&flat));
        assert_eq!(linked.data().value_cents, Some(35_000_000));
        assert_eq!(linked.data().parties.len(), 1);
        let written = DealChanges {
            property_title: Some(Some("Outro título".into())),
            ..link(Some(flat.id))
        };
        update(2, written).await;
        let again = update(3, link(Some(flat.id))).await;
        assert_eq!(again.version(), 3);
        assert_eq!(again.data().property.title.as_deref(), Some("Outro título"));

        let moved = update(3, link(Some(lot.id))).await;
        assert!(moved.data().property == copy_of(&lot));
        assert_eq!(moved.data().value_cents, Some(35_000_000));
        let alone = update(4, link(None)).await;
        assert!(
            alone.data().property
                == Property {
                    id: None,
                    ..copy_of(&lot)
                }
        );
        let changes = &deals.events()[0].payload["changes"];
        assert_eq!(changes["property_id"], json!(flat.id));
        assert_eq!(changes["property_title"], json!({ "changed": true }));
    }

    #[tokio::test]
    async fn a_property_that_cannot_be_linked_is_422_and_one_nobody_may_see_is_403() {
        let workspace_id = Uuid::now_v7();
        let deal = deal_with(workspace_id, Uuid::now_v7(), vec![buyer(Uuid::now_v7())]);
        let id = deal.id();
        let removed = RegisteredProperty {
            is_removed: true,
            ..registered_property()
        };
        let emptied = RegisteredProperty {
            is_anonymized: true,
            ..registered_property()
        };
        let leaving = RegisteredProperty {
            is_leaving: true,
            ..registered_property()
        };
        let for_rent = RegisteredProperty {
            is_for_sale: false,
            sale_price_cents: None,
            ..registered_property()
        };
        let (mine, foreign) = (registered_property(), registered_property());
        let directory = InMemoryPropertyDirectory::default()
            .with(workspace_id, mine.clone())
            .with(workspace_id, removed.clone())
            .with(workspace_id, emptied.clone())
            .with(workspace_id, leaving.clone())
            .with(workspace_id, for_rent.clone())
            .with(Uuid::now_v7(), foreign.clone());
        let deals = Arc::new(InMemoryDealRepository::default().with(deal));
        let use_case = UpdateDealUseCase::new(
            Arc::new(InMemoryStageRepository::default()),
            deals.clone(),
            Arc::new(InMemoryMemberDirectory::default()),
            Arc::new(directory),
        );
        let writer = actor(workspace_id, &["customer:write", "property:read"]);
        let blind = actor(workspace_id, &["customer:write"]);
        let in_agency = writer.clone().in_agency(Uuid::now_v7());
        let gone = "Este imóvel não está mais cadastrado.";
        let leaves = "Este imóvel vai sair com o corretor e não pode ser ligado a outro negócio.";
        let rent = "Este imóvel é só para locação. Por enquanto, os negócios são só de venda.";
        for (who, property_id, status, message) in [
            (&writer, Uuid::now_v7(), 422, Some(gone)),
            (&writer, foreign.id, 422, Some(gone)),
            (&writer, removed.id, 422, Some(gone)),
            (&writer, emptied.id, 422, Some(gone)),
            (&writer, for_rent.id, 422, Some(rent)),
            (&in_agency, removed.id, 422, Some(gone)),
            (&in_agency, emptied.id, 422, Some(gone)),
            (&in_agency, leaving.id, 422, Some(leaves)),
            (&in_agency, for_rent.id, 422, Some(rent)),
            (&blind, mine.id, 403, None),
        ] {
            let request = UpdateDealRequest {
                id,
                version: 1,
                changes: DealChanges {
                    property_id: Some(Some(property_id)),
                    ..DealChanges::default()
                },
            };
            let error = use_case.handle(who, request).await.err().unwrap();
            assert_eq!(error.status().as_u16(), status);
            let body = error.body().error;
            assert_eq!(body.field.as_deref(), message.map(|_| "property_id"));
            if let Some(message) = message {
                assert_eq!(body.message, message);
            }
        }
        assert!(deals.events().is_empty());
    }

    #[tokio::test]
    async fn a_rental_takes_no_registered_property_and_the_rest_changes() {
        let workspace_id = Uuid::now_v7();
        let stages = Arc::new(InMemoryStageRepository::with_rent());
        let in_rent = stages.list(workspace_id).await.unwrap()[8].id();
        let deal = deal_with(workspace_id, in_rent, vec![buyer(Uuid::now_v7())]);
        let id = deal.id();
        let property = registered_property();
        let deals = Arc::new(InMemoryDealRepository::default().with(deal));
        let use_case = UpdateDealUseCase::new(
            stages,
            deals.clone(),
            Arc::new(InMemoryMemberDirectory::default()),
            Arc::new(InMemoryPropertyDirectory::default().with(workspace_id, property.clone())),
        );
        let writer = actor(workspace_id, &["customer:write", "property:read"]);
        let update = async |changes| {
            let request = UpdateDealRequest {
                id,
                version: 1,
                changes,
            };
            use_case.handle(&writer, request).await
        };
        let linked = DealChanges {
            property_id: Some(Some(property.id)),
            ..DealChanges::default()
        };
        let refused = update(linked).await.err().unwrap();
        assert_eq!(refused.body().error.field.as_deref(), Some("property_id"));
        assert!(deals.events().is_empty());
        let rent = DealChanges {
            property_id: Some(None),
            value_cents: Some(Some(200_000)),
            ..DealChanges::default()
        };
        let saved = update(rent).await.unwrap().data;
        assert_eq!(saved.data().value_cents, Some(200_000));
    }
}
