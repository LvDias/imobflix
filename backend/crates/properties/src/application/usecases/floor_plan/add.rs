use shared_kernel::{Actor, AuditAction, AuditChanges, UseCaseError, clock};
use uuid::Uuid;

use crate::application::audit::floor_plan_event;
use crate::application::usecases::development::DevelopmentDesk;
use crate::application::usecases::property::WRITE;
use crate::enterprise::entities::{FloorPlan, FloorPlanData, PricedPlan};

pub struct AddFloorPlanRequest {
    pub development_id: Uuid,
    pub action_id: Uuid,
    pub data: FloorPlanData,
}

pub struct AddFloorPlanResponse {
    pub data: PricedPlan,
}

pub struct AddFloorPlanUseCase {
    desk: DevelopmentDesk,
}

impl AddFloorPlanUseCase {
    pub fn new(desk: DevelopmentDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: AddFloorPlanRequest,
    ) -> Result<AddFloorPlanResponse, UseCaseError> {
        actor.require(WRITE)?;

        let development_id = request.development_id;
        let development = self.desk.find(actor, development_id).await?.development;
        let member_id = self.desk.property_desk.member_id(actor).await?;
        let today = clock::business_date(clock::now());
        let floor_plan = FloorPlan::new(actor.workspace_id(), development_id, request.data, today)?;
        let repository = &self.desk.floor_plan_repository;
        // Before the name and the limit, which the first one would refuse for itself.
        let repeated = repository.find_action(&development, member_id, request.action_id);
        let id = match repeated.await? {
            Some(id) => id,
            None => {
                let changes = AuditChanges::new();
                let audit = floor_plan_event(actor, AuditAction::Created, &floor_plan, changes)?;
                repository
                    .add(&floor_plan, member_id, request.action_id, audit)
                    .await?
            }
        };
        let (_, data) = self
            .desk
            .find_floor_plan(actor, (development_id, id))
            .await?;
        Ok(AddFloorPlanResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::super::remove::{RemoveFloorPlanRequest, RemoveFloorPlanUseCase};
    use super::super::set_availability::{
        SetFloorPlanAvailabilityRequest, SetFloorPlanAvailabilityUseCase,
    };
    use super::super::update::{UpdateFloorPlanRequest, UpdateFloorPlanUseCase};
    use super::*;
    use crate::application::usecases::development::scene::{Scene, status};
    use crate::enterprise::value_objects::{Availability, DevelopmentEventKind};
    use crate::test_support::two_bedrooms;

    async fn add(
        scene: &Scene,
        actor: &Actor,
        ids: (Uuid, Uuid),
        data: FloorPlanData,
    ) -> Result<PricedPlan, UseCaseError> {
        let request = AddFloorPlanRequest {
            development_id: ids.0,
            action_id: ids.1,
            data,
        };
        let use_case = AddFloorPlanUseCase::new(scene.desk());
        let response = use_case.handle(actor, request);
        Ok(response.await?.data)
    }

    #[tokio::test]
    async fn a_repetition_answers_the_first_one_and_a_name_is_of_one_floor_plan() {
        let scene = Scene::new();
        let id = scene.registered(&scene.owner).await;
        let ids = (id, Uuid::now_v7());
        let first = add(&scene, &scene.broker, ids, two_bedrooms()).await;
        let first = first.unwrap();
        let again = add(&scene, &scene.broker, ids, two_bedrooms()).await;
        assert_eq!(again.unwrap(), first);
        for (actor, action_id, expected) in [
            (&scene.owner, ids.1, 404),
            (&scene.owner, Uuid::now_v7(), 422),
            (&scene.stranger, Uuid::now_v7(), 404),
            (&scene.finance, Uuid::now_v7(), 403),
        ] {
            let refused = add(&scene, actor, (id, action_id), two_bedrooms()).await;
            assert_eq!(status(refused), expected);
        }
        let of_development = scene.get(&scene.owner, id).await.unwrap().stored;
        assert_eq!(of_development.floor_plans, [first]);
        assert_eq!(of_development.development.record().catalog_version, 2);
        assert_eq!(of_development.development.record().version, 1);
    }

    #[tokio::test]
    async fn only_an_edition_changes_the_catalog_and_only_who_manages_removes() {
        let scene = Scene::new();
        let id = scene.registered(&scene.owner).await;
        let added = add(&scene, &scene.owner, (id, Uuid::now_v7()), two_bedrooms()).await;
        let plan_id = added.unwrap().floor_plan.record().id;
        let ids = (id, plan_id);
        let update = UpdateFloorPlanUseCase::new(scene.desk());
        let save = |actor, version, data| {
            let request = UpdateFloorPlanRequest { ids, version, data };
            update.handle(actor, request)
        };
        let same = save(&scene.broker, 1, two_bedrooms()).await.unwrap().data;
        assert_eq!(same.floor_plan.record().version, 1);

        let availability = SetFloorPlanAvailabilityUseCase::new(scene.desk());
        let check = |version, availability_| {
            let request = SetFloorPlanAvailabilityRequest {
                ids,
                version,
                availability: availability_,
            };
            availability.handle(&scene.broker, request)
        };
        check(1, Availability::Available).await.unwrap();
        check(2, Availability::Unavailable).await.unwrap();
        assert_eq!(status(check(2, Availability::Available).await), 409);
        let catalog = async || {
            let found = scene.get(&scene.owner, id).await.unwrap().stored;
            found.development.record().catalog_version
        };
        assert_eq!(catalog().await, 2);

        let named = FloorPlanData {
            name: "2 quartos com suíte".into(),
            availability: Availability::Unavailable,
            ..two_bedrooms()
        };
        save(&scene.broker, 3, named).await.unwrap();
        assert_eq!(catalog().await, 3);

        let remove = RemoveFloorPlanUseCase::new(scene.desk());
        for (actor, version, expected) in [
            (&scene.broker, 4, 403),
            (&scene.stranger, 4, 404),
            (&scene.owner, 3, 409),
        ] {
            let refused = remove.handle(actor, RemoveFloorPlanRequest { ids, version });
            assert_eq!(status(refused.await), expected);
        }
        let request = RemoveFloorPlanRequest { ids, version: 4 };
        remove.handle(&scene.owner, request).await.unwrap();
        assert_eq!(catalog().await, 4);
        assert_eq!(status(save(&scene.owner, 5, two_bedrooms()).await), 404);

        let history = scene.history(id).await;
        let kinds: Vec<_> = history.iter().map(|event| event.kind).collect();
        assert_eq!(
            kinds,
            [
                DevelopmentEventKind::FloorPlanRemoved,
                DevelopmentEventKind::FloorPlanChanged,
                DevelopmentEventKind::FloorPlanChanged,
                DevelopmentEventKind::FloorPlanAdded,
                DevelopmentEventKind::Registered,
            ]
        );
        let name = history[0].floor_plan_name.as_deref();
        assert_eq!(name, Some("2 quartos com suíte"));
    }
}
