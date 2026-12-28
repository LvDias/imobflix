use std::sync::Arc;

use serde_json::json;
use shared_kernel::{Actor, Channel, UseCaseError};
use uuid::Uuid;

use super::update::{DealChanges, UpdateDealRequest, UpdateDealUseCase};
use crate::application::ports::fakes::{InMemoryMemberDirectory, InMemoryPropertyDirectory};
use crate::application::ports::{
    ListedPrice, RegisteredDevelopment, RegisteredFloorPlan, RegisteredUnit,
};
use crate::application::repositories::fakes::{InMemoryDealRepository, InMemoryStageRepository};
use crate::enterprise::entities::{Deal, DealData, Property};
use crate::enterprise::value_objects::PropertyUse;
use crate::test_support::{actor, buyer, deal_with, registered_property};

fn floor_plan(name: &str, price: Option<(i64, bool)>) -> RegisteredFloorPlan {
    RegisteredFloorPlan {
        id: Uuid::now_v7(),
        version: 1,
        is_removed: false,
        name: name.into(),
        property_use: Some(PropertyUse::Commercial),
        property_type: "Sala comercial".into(),
        price: price.map(|(price_cents, is_in_force)| ListedPrice {
            price_cents,
            is_in_force,
            ends_on: None,
        }),
    }
}

fn development(name: &str) -> RegisteredDevelopment {
    RegisteredDevelopment {
        id: Uuid::now_v7(),
        version: 1,
        catalog_version: 1,
        is_removed: false,
        name: name.into(),
        developer_name: "Construtora Exemplo".into(),
        property_use: Some(PropertyUse::Residential),
        property_type: "Apartamento".into(),
        floor_plan: None,
    }
}

struct Setup {
    writer: Actor,
    deal: Deal,
    deals: Arc<InMemoryDealRepository>,
    use_case: UpdateDealUseCase,
}

impl Setup {
    fn new(workspace_id: Uuid, directory: InMemoryPropertyDirectory, link: Property) -> Self {
        let deal = deal_with(workspace_id, Uuid::now_v7(), vec![buyer(Uuid::now_v7())]);
        let data = DealData {
            property: link,
            ..deal.data().clone()
        };
        let deal = Deal::new(workspace_id, data).unwrap();
        let deals = Arc::new(InMemoryDealRepository::default().with(deal.clone()));
        Self {
            writer: actor(workspace_id, &["customer:write", "property:read"]),
            use_case: UpdateDealUseCase::new(
                Arc::new(InMemoryStageRepository::default()),
                deals.clone(),
                Arc::new(InMemoryMemberDirectory::default()),
                Arc::new(directory),
            ),
            deal,
            deals,
        }
    }

    async fn update(&self, who: &Actor, changes: DealChanges) -> Result<Deal, UseCaseError> {
        let stored = self.deals.deals()[0].clone();
        let request = UpdateDealRequest {
            id: self.deal.id(),
            version: stored.version(),
            changes,
        };
        Ok(self.use_case.handle(who, request).await?.data)
    }

    async fn refused(&self, who: &Actor, changes: DealChanges) -> (u16, Option<String>) {
        let before = self.deals.deals();
        let error = self.update(who, changes).await.err().unwrap();
        assert!(self.deals.deals() == before);
        (error.status().as_u16(), error.body().error.field)
    }
}

fn link(development_id: Option<Uuid>, floor_plan_id: Option<Uuid>) -> DealChanges {
    DealChanges {
        development_id: Some(development_id),
        floor_plan_id: Some(floor_plan_id),
        ..DealChanges::default()
    }
}

#[tokio::test]
async fn a_floor_plan_gives_its_texts_and_only_a_price_in_force_into_an_empty_value() {
    let workspace_id = Uuid::now_v7();
    let (tower, park) = (
        development("Torre Inventada"),
        development("Parque Inventado"),
    );
    let expired = floor_plan("Sala 30 m²", Some((1, false)));
    let current = floor_plan("Sala 40 m²", Some((59_600_000, true)));
    let directory = InMemoryPropertyDirectory::default()
        .with_development(
            workspace_id,
            tower.clone(),
            vec![expired.clone(), current.clone()],
        )
        .with_development(workspace_id, park.clone(), vec![]);
    let typed = Property {
        floor_plan: Some("Digitada".into()),
        ..Property::default()
    };
    let setup = Setup::new(workspace_id, directory, typed);
    let writer = &setup.writer;

    let undecided = setup
        .update(writer, link(Some(tower.id), None))
        .await
        .unwrap();
    let copied = Property {
        development_id: Some(tower.id),
        title: Some("Torre Inventada".into()),
        development: Some("Torre Inventada".into()),
        floor_plan: Some("Digitada".into()),
        property_use: Some(PropertyUse::Residential),
        property_type: Some("Apartamento".into()),
        ..Property::default()
    };
    assert!(undecided.data().property == copied);

    let first = setup.update(writer, link(Some(tower.id), Some(expired.id)));
    assert_eq!(first.await.unwrap().data().value_cents, None);
    let second = DealChanges {
        floor_plan_id: Some(Some(current.id)),
        ..DealChanges::default()
    };
    let chosen = setup.update(writer, second).await.unwrap();
    let of_plan = Property {
        floor_plan_id: Some(current.id),
        title: Some("Torre Inventada, Sala 40 m²".into()),
        floor_plan: Some("Sala 40 m²".into()),
        property_use: Some(PropertyUse::Commercial),
        property_type: Some("Sala comercial".into()),
        ..copied
    };
    assert!(chosen.data().property == of_plan);
    assert_eq!(chosen.data().value_cents, Some(59_600_000));
    let events = setup.deals.events();
    let changes = &events.last().unwrap().payload["changes"];
    assert_eq!(changes["floor_plan_id"], json!(current.id));

    let written = DealChanges {
        property_title: Some(Some("Outro título".into())),
        ..link(Some(tower.id), Some(current.id))
    };
    setup.update(writer, written).await.unwrap();
    let again = setup.update(writer, link(Some(tower.id), Some(current.id)));
    let again = again.await.unwrap();
    assert_eq!(again.data().property.title.as_deref(), Some("Outro título"));

    // The text of the floor plan of the other development goes with it.
    let moved = DealChanges {
        development_id: Some(Some(park.id)),
        ..DealChanges::default()
    };
    let moved = setup.update(writer, moved).await.unwrap();
    let property = &moved.data().property;
    assert_eq!(
        (property.floor_plan_id, &property.floor_plan),
        (None, &None)
    );
    assert_eq!(property.title.as_deref(), Some("Parque Inventado"));
    assert_eq!(moved.data().value_cents, Some(59_600_000));

    let alone = DealChanges {
        development_id: Some(None),
        ..DealChanges::default()
    };
    let alone = setup.update(writer, alone).await.unwrap();
    assert_eq!(alone.data().property.development_id, None);
    assert_eq!(
        alone.data().property.title.as_deref(),
        Some("Parque Inventado")
    );
}

#[tokio::test]
async fn a_unit_goes_with_its_floor_plan_and_its_own_price_comes_first() {
    let workspace_id = Uuid::now_v7();
    let tower = development("Torre Inventada");
    let small = floor_plan("Sala 30 m²", Some((40_000_000, true)));
    let large = floor_plan("Sala 40 m²", Some((59_600_000, true)));
    let [cheap, of_plan] = [Uuid::now_v7(), Uuid::now_v7()];
    let of_small = |price_cents| RegisteredUnit {
        floor_plan_id: small.id,
        price_cents,
    };
    let plans = vec![small.clone(), large.clone()];
    let directory = || {
        InMemoryPropertyDirectory::default().with_development(
            workspace_id,
            tower.clone(),
            plans.clone(),
        )
    };
    let with_units = directory()
        .with_unit(cheap, of_small(Some(39_000_000)))
        .with_unit(of_plan, of_small(None));
    let setup = Setup::new(workspace_id, with_units, Property::default());
    let writer = &setup.writer;
    let only = |unit_id| DealChanges {
        unit_id: Some(unit_id),
        ..DealChanges::default()
    };
    let with = |plan: &RegisteredFloorPlan, unit_id| DealChanges {
        unit_id: Some(Some(unit_id)),
        ..link(Some(tower.id), Some(plan.id))
    };
    for changes in [
        only(Some(cheap)),
        with(&large, cheap),
        with(&small, Uuid::now_v7()),
    ] {
        let refused = setup.refused(writer, changes).await;
        assert_eq!(refused, (422, Some("unit_id".into())));
    }

    let first = setup.update(writer, with(&small, cheap)).await.unwrap();
    assert_eq!(first.data().property.unit_id, Some(cheap));
    assert_eq!(first.data().value_cents, Some(39_000_000));
    // The number leads to the buyer, and the title outlives the customer.
    let title = first.data().property.title.as_deref();
    assert_eq!(title, Some("Torre Inventada, Sala 30 m²"));
    let changed = setup.update(writer, only(Some(of_plan))).await.unwrap();
    assert_eq!(changed.data().property.unit_id, Some(of_plan));
    assert_eq!(changed.data().value_cents, Some(39_000_000));

    for event in setup.deals.events() {
        let text = event.payload.to_string();
        assert!(text.contains(r#""unit""#), "{text}");
        assert!(!text.contains(&cheap.to_string()) && !text.contains(&of_plan.to_string()));
    }
    let moved = setup.update(writer, link(Some(tower.id), Some(large.id)));
    assert_eq!(moved.await.unwrap().data().property.unit_id, None);

    // Turned off, the one that the deal has stays, and none is chosen.
    let kept = Property {
        unit_id: Some(cheap),
        ..first.data().property.clone()
    };
    let off = Setup::new(workspace_id, directory(), kept);
    let refused = off.refused(&off.writer, only(None)).await;
    assert_eq!(refused, (422, Some("unit_id".into())));
    let named = DealChanges {
        property_title: Some(Some("Outro título".into())),
        ..DealChanges::default()
    };
    let named = off.update(&off.writer, named).await.unwrap();
    assert_eq!(named.data().property.unit_id, Some(cheap));
}

#[tokio::test]
async fn without_a_floor_plan_what_was_copied_from_it_goes_and_what_was_typed_stays() {
    let workspace_id = Uuid::now_v7();
    let tower = development("Torre Inventada");
    let plan = floor_plan("3 quartos", None);
    let gone_plan = RegisteredFloorPlan {
        is_removed: true,
        ..floor_plan("4 quartos", None)
    };
    let undecided = || DealChanges {
        floor_plan_id: Some(None),
        ..DealChanges::default()
    };
    let linked = |plan: &RegisteredFloorPlan, text: &str| Property {
        development_id: Some(tower.id),
        floor_plan_id: Some(plan.id),
        title: Some(format!("Torre Inventada, {}", plan.name)),
        development: Some("Torre Inventada".into()),
        floor_plan: Some(text.into()),
        property_use: Some(PropertyUse::Commercial),
        property_type: Some("Sala comercial".into()),
        ..Property::default()
    };
    let directory = |is_removed| {
        let tower = RegisteredDevelopment {
            is_removed,
            ..tower.clone()
        };
        let plans = vec![plan.clone(), gone_plan.clone()];
        InMemoryPropertyDirectory::default().with_development(workspace_id, tower, plans)
    };
    for (plan, text, expected) in [
        (&plan, "3 quartos", None),
        (&gone_plan, "4 quartos", None),
        (
            &plan,
            "3 quartos, com lavabo",
            Some("3 quartos, com lavabo"),
        ),
    ] {
        let setup = Setup::new(workspace_id, directory(false), linked(plan, text));
        let left = setup.update(&setup.writer, undecided()).await.unwrap();
        let copied = Property {
            development_id: Some(tower.id),
            title: Some("Torre Inventada".into()),
            development: Some("Torre Inventada".into()),
            floor_plan: expected.map(String::from),
            property_use: Some(PropertyUse::Residential),
            property_type: Some("Apartamento".into()),
            ..Property::default()
        };
        assert!(left.data().property == copied, "{text}");
    }
    // Nothing is copied from a removed development: the deal is only unlinked from it.
    let setup = Setup::new(workspace_id, directory(true), linked(&plan, "3 quartos"));
    let refused = setup.refused(&setup.writer, undecided()).await;
    assert_eq!(refused, (422, Some("development_id".into())));
    let unlinked = setup.update(&setup.writer, link(None, None)).await.unwrap();
    let property = &unlinked.data().property;
    assert_eq!(property.floor_plan.as_deref(), Some("3 quartos"));
}

#[tokio::test]
async fn names_longer_than_the_deal_keeps_are_cut() {
    let workspace_id = Uuid::now_v7();
    let tower = development(&"á".repeat(200));
    let directory =
        InMemoryPropertyDirectory::default().with_development(workspace_id, tower.clone(), vec![]);
    let setup = Setup::new(workspace_id, directory, Property::default());
    let linked = setup.update(&setup.writer, link(Some(tower.id), None));
    let linked = linked.await.unwrap().data().property.clone();
    assert_eq!(linked.title.unwrap().chars().count(), 200);
    assert_eq!(linked.development.unwrap().chars().count(), 120);
}

#[tokio::test]
async fn what_cannot_be_linked_is_refused_and_changes_nothing() {
    let workspace_id = Uuid::now_v7();
    let plan = floor_plan("2 quartos", None);
    let gone_plan = RegisteredFloorPlan {
        is_removed: true,
        ..floor_plan("3 quartos", None)
    };
    let mine = development("Torre Inventada");
    let other = development("Parque Inventado");
    let removed = RegisteredDevelopment {
        is_removed: true,
        ..development("Antigo")
    };
    let foreign = development("De outra conta");
    let flat = registered_property();
    let directory = InMemoryPropertyDirectory::default()
        .with(workspace_id, flat.clone())
        .with_development(
            workspace_id,
            mine.clone(),
            vec![plan.clone(), gone_plan.clone()],
        )
        .with_development(workspace_id, other.clone(), vec![])
        .with_development(workspace_id, removed.clone(), vec![])
        .with_development(Uuid::now_v7(), foreign.clone(), vec![]);
    let setup = Setup::new(workspace_id, directory, Property::default());
    let both = DealChanges {
        property_id: Some(Some(flat.id)),
        ..link(Some(mine.id), None)
    };
    for (changes, field) in [
        (link(Some(Uuid::now_v7()), None), "development_id"),
        (link(Some(foreign.id), None), "development_id"),
        (link(Some(removed.id), None), "development_id"),
        (link(Some(mine.id), Some(gone_plan.id)), "floor_plan_id"),
        (link(Some(other.id), Some(plan.id)), "floor_plan_id"),
        (link(None, Some(plan.id)), "floor_plan_id"),
        (both, "property_id"),
    ] {
        let answer = setup.refused(&setup.writer, changes).await;
        assert_eq!(answer, (422, Some(field.into())));
    }

    let blind = actor(workspace_id, &["customer:write"]);
    let permissions = ["customer:write", "customer:read_all", "property:read"];
    let outside = Actor::new(
        Uuid::now_v7(),
        workspace_id,
        permissions.map(String::from).to_vec(),
        Channel::Mcp,
    );
    let in_agency = setup.writer.clone().in_agency(Uuid::now_v7());
    let unknown = Some("development_id".to_string());
    for (who, expected) in [
        (&blind, (403, None)),
        (&outside, (403, None)),
        (&in_agency, (422, unknown)),
    ] {
        for changes in [link(Some(mine.id), None), link(None, None)] {
            assert_eq!(setup.refused(who, changes).await, expected);
        }
    }
    assert!(setup.deals.events().is_empty());
}

#[tokio::test]
async fn a_link_that_the_reader_does_not_see_stays_and_is_never_named() {
    let workspace_id = Uuid::now_v7();
    let flat = registered_property();
    let hidden = Property {
        development_id: Some(Uuid::now_v7()),
        floor_plan_id: Some(Uuid::now_v7()),
        title: Some("Torre Inventada".into()),
        ..Property::default()
    };
    // Without any development, they are turned off.
    let directory = InMemoryPropertyDirectory::default().with(workspace_id, flat.clone());
    let setup = Setup::new(workspace_id, directory, hidden.clone());
    for changes in [link(None, None), link(hidden.development_id, None)] {
        let answer = setup.refused(&setup.writer, changes).await;
        assert_eq!(answer, (422, Some("development_id".into())));
    }
    let to_flat = DealChanges {
        property_id: Some(Some(flat.id)),
        ..DealChanges::default()
    };
    let error = setup.update(&setup.writer, to_flat).await.err().unwrap();
    assert_eq!(error.status().as_u16(), 409);
    let message = error.body().error.message;
    assert!(!message.contains("empreendimento"), "{message}");

    let described = DealChanges {
        description: Some(Some("Texto".into())),
        ..DealChanges::default()
    };
    let saved = setup.update(&setup.writer, described).await.unwrap();
    assert!(saved.data().property == hidden);
}
