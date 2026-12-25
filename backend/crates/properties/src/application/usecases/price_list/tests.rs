use shared_kernel::{PageRequest, clock};
use time::{Date, Duration};

use super::correct::{CorrectPriceListRequest, CorrectPriceListUseCase};
use super::get::{GetPriceListRequest, GetPriceListUseCase};
use super::list::{ListPriceListsRequest, ListPriceListsUseCase};
use super::list_changes::{ListPriceListChangesRequest, ListPriceListChangesUseCase};
use super::list_notices::{ListPriceListNoticesRequest, ListPriceListNoticesUseCase};
use super::remove::{RemovePriceListRequest, RemovePriceListUseCase};
use super::save::{SavePriceListRequest, SavePriceListUseCase};
use super::*;
use crate::application::usecases::development::scene::{Scene, status};
use crate::application::usecases::floor_plan::add::{AddFloorPlanRequest, AddFloorPlanUseCase};
use crate::application::usecases::floor_plan::set_availability::{
    SetFloorPlanAvailabilityRequest, SetFloorPlanAvailabilityUseCase,
};
use crate::enterprise::entities::{FloorPlanData, PriceListDays, PriceListState, TypedPrice};
use crate::enterprise::value_objects::{Availability, DevelopmentEventKind};
use crate::test_support::two_bedrooms;

fn today() -> Date {
    clock::business_date(clock::now())
}

fn days(from: i64, to: Option<i64>) -> PriceListDays {
    let day = |days| today() + Duration::days(days);
    PriceListDays {
        starts_on: day(from),
        ends_on: to.map(day),
    }
}

fn priced(floor_plan_id: Uuid, cents: i64) -> Vec<TypedPrice> {
    vec![TypedPrice {
        floor_plan_id,
        price_cents: Some(cents),
        down_payment_cents: None,
        installment_cents: None,
    }]
}

struct Tower {
    scene: Scene,
    id: Uuid,
    plan: Uuid,
}

impl Tower {
    async fn new() -> Self {
        let scene = Scene::new();
        let id = scene.registered(&scene.owner).await;
        let mut tower = Self {
            scene,
            id,
            plan: Uuid::nil(),
        };
        tower.plan = tower.add_plan("2 quartos").await;
        tower
    }

    async fn add_plan(&self, name: &str) -> Uuid {
        let request = AddFloorPlanRequest {
            development_id: self.id,
            action_id: Uuid::now_v7(),
            data: FloorPlanData {
                name: name.into(),
                ..two_bedrooms()
            },
        };
        let use_case = AddFloorPlanUseCase::new(self.scene.desk());
        let added = use_case.handle(&self.scene.owner, request).await.unwrap();
        added.data.floor_plan.record().id
    }

    async fn version(&self) -> i64 {
        let details = self.scene.get(&self.scene.owner, self.id).await.unwrap();
        details.stored.development.record().catalog_version
    }

    fn request(&self, catalog_version: i64, days: PriceListDays) -> SavePriceListRequest {
        SavePriceListRequest {
            development_id: self.id,
            action_id: Uuid::now_v7(),
            catalog_version,
            days,
            prices: priced(self.plan, 100),
        }
    }

    async fn send(
        &self,
        actor: &Actor,
        request: SavePriceListRequest,
    ) -> Result<PriceListDetails, UseCaseError> {
        let use_case = SavePriceListUseCase::new(self.scene.desk());
        Ok(use_case.handle(actor, request).await?.data)
    }

    async fn saved(&self, days: PriceListDays) -> StoredPriceList {
        let request = self.request(self.version().await, days);
        self.send(&self.scene.owner, request).await.unwrap().stored
    }

    async fn correct(
        &self,
        actor: &Actor,
        id: Uuid,
        days: PriceListDays,
        prices: Vec<TypedPrice>,
    ) -> Result<PriceListDetails, UseCaseError> {
        let request = CorrectPriceListRequest {
            ids: (self.id, id),
            catalog_version: self.version().await,
            days,
            prices,
        };
        let use_case = CorrectPriceListUseCase::new(self.scene.desk());
        Ok(use_case.handle(actor, request).await?.data)
    }

    async fn remove(&self, actor: &Actor, id: Uuid, version: i64) -> Result<(), UseCaseError> {
        let request = RemovePriceListRequest {
            ids: (self.id, id),
            catalog_version: version,
        };
        let use_case = RemovePriceListUseCase::new(self.scene.desk());
        use_case.handle(actor, request).await
    }

    async fn states(&self) -> Vec<PriceListState> {
        let request = ListPriceListsRequest {
            development_id: self.id,
            page: PageRequest::default(),
        };
        let use_case = ListPriceListsUseCase::new(self.scene.desk());
        let lists = use_case.handle(&self.scene.owner, request).await.unwrap();
        lists.data.iter().map(|(_, state, _)| *state).collect()
    }

    async fn notices(&self) -> usize {
        let page = PageRequest::default();
        let use_case = ListPriceListNoticesUseCase::new(self.scene.desk());
        let request = ListPriceListNoticesRequest { page };
        let found = use_case.handle(&self.scene.owner, request).await.unwrap();
        found.data.len()
    }
}

#[tokio::test]
async fn a_new_list_keeps_the_previous_one_and_the_same_send_saves_once() {
    let tower = Tower::new().await;
    let owner = &tower.scene.owner;
    let first = tower.saved(days(-10, Some(-1))).await;
    assert_eq!(first.state, PriceListState::Expired);
    let version = tower.version().await;
    let action_id = Uuid::now_v7();
    let send = async |actor: &Actor| {
        let request = SavePriceListRequest {
            action_id,
            ..tower.request(version, days(0, None))
        };
        tower.send(actor, request).await
    };
    let second = send(owner).await.unwrap();
    assert_eq!(second.stored.state, PriceListState::InForce);
    assert_eq!(second.saved_by.as_deref(), Some("Titular"));
    let again = send(owner).await.unwrap();
    assert_eq!(again.stored, second.stored);
    assert_eq!(status(send(&tower.scene.broker).await), 404);
    tower.saved(days(1, None)).await;
    let expected = [
        PriceListState::Waiting,
        PriceListState::InForce,
        PriceListState::Earlier,
    ];
    assert_eq!(tower.states().await, expected);
    let audit = tower.scene.developments.events();
    let audit = serde_json::to_string(&audit.last().unwrap().payload).unwrap();
    assert!(audit.contains("price_list"), "{audit}");
}

#[tokio::test]
async fn a_plan_added_while_the_list_was_typed_is_a_conflict_and_a_check_is_not() {
    let tower = Tower::new().await;
    let owner = &tower.scene.owner;
    let version = tower.version().await;
    let request = SetFloorPlanAvailabilityRequest {
        ids: (tower.id, tower.plan),
        version: 1,
        availability: Availability::FewUnits,
    };
    let use_case = SetFloorPlanAvailabilityUseCase::new(tower.scene.desk());
    use_case.handle(owner, request).await.unwrap();
    let request = tower.request(version, days(0, None));
    tower.send(owner, request).await.unwrap();

    let version = tower.version().await;
    tower.add_plan("3 quartos").await;
    let late = tower.send(owner, tower.request(version, days(1, None)));
    assert_eq!(status(late.await), 409);
    assert_eq!(tower.states().await.len(), 1);
    let version = tower.version().await;
    let taken = tower.send(owner, tower.request(version, days(0, None)));
    assert_eq!(status(taken.await), 422);
    let empty = SavePriceListRequest {
        prices: Vec::new(),
        ..tower.request(version, days(1, None))
    };
    assert_eq!(status(tower.send(owner, empty).await), 422);
}

#[tokio::test]
async fn an_earlier_list_is_corrected_and_the_same_values_change_nothing() {
    let tower = Tower::new().await;
    let owner = &tower.scene.owner;
    let earlier = tower.saved(days(-10, None)).await.price_list.id;
    tower.saved(days(0, None)).await;
    let version = tower.version().await;
    let same = tower.correct(owner, earlier, days(-10, None), priced(tower.plan, 100));
    assert_eq!(same.await.unwrap().stored.catalog_version, version);
    let right = tower.correct(owner, earlier, days(-9, None), priced(tower.plan, 200));
    let right = right.await.unwrap().stored;
    assert_eq!(right.state, PriceListState::Earlier);
    assert_eq!(right.prices[0].price.price_cents, 200);
    assert_eq!(right.catalog_version, version + 1);
    let taken = tower.correct(owner, earlier, days(0, None), priced(tower.plan, 200));
    assert_eq!(status(taken.await), 422);

    let request = ListPriceListChangesRequest {
        ids: (tower.id, earlier),
        page: PageRequest::default(),
    };
    let use_case = ListPriceListChangesUseCase::new(tower.scene.desk());
    let changes = use_case.handle(owner, request).await.unwrap();
    assert_eq!(changes.meta.total, 2);
    let (days_changed, by) = &changes.data[0];
    let expected = (days(-10, None), days(-9, None));
    assert_eq!(days_changed.days, Some(expected));
    assert_eq!(by.as_deref(), Some("Titular"));
    let price = &changes.data[1].0;
    let cents = |price: Option<crate::enterprise::entities::PlanPrice>| price.unwrap().price_cents;
    assert_eq!((cents(price.from), cents(price.to)), (100, 200));

    let audit = tower.scene.developments.events();
    let expected = serde_json::json!({
        "development_id": tower.id, "days": { "changed": true }, "prices": { "changed": true },
    });
    assert_eq!(audit.last().unwrap().payload["changes"], expected);
}

#[tokio::test]
async fn only_a_list_that_did_not_start_is_removed() {
    let tower = Tower::new().await;
    let owner = &tower.scene.owner;
    let current = tower.saved(days(0, None)).await.price_list.id;
    let waiting = tower.saved(days(1, None)).await.price_list.id;
    let version = tower.version().await;
    assert_eq!(status(tower.remove(owner, current, version).await), 409);
    assert_eq!(status(tower.remove(owner, waiting, version - 1).await), 409);
    tower.remove(owner, waiting, version).await.unwrap();
    let gone = tower.remove(owner, waiting, version + 1).await;
    assert_eq!(status(gone), 404);
    assert_eq!(tower.states().await, [PriceListState::InForce]);
    let history = tower.scene.history(tower.id).await;
    assert_eq!(history[0].kind, DevelopmentEventKind::PriceListRemoved);
}

#[tokio::test]
async fn moving_the_first_day_of_a_list_that_started_does_not_let_it_be_removed() {
    let tower = Tower::new().await;
    let owner = &tower.scene.owner;
    let started = tower.saved(days(0, None)).await.price_list.id;
    let moved = tower.correct(owner, started, days(1, None), priced(tower.plan, 100));
    let moved = moved.await.unwrap().stored;
    assert_eq!(moved.state, PriceListState::Waiting);
    assert!(moved.price_list.started_before_a_correction);
    let version = tower.version().await;
    assert_eq!(status(tower.remove(owner, started, version).await), 409);
    let waiting = tower.saved(days(2, None)).await.price_list.id;
    let moved = tower.correct(owner, waiting, days(3, None), priced(tower.plan, 100));
    assert!(
        !moved
            .await
            .unwrap()
            .stored
            .price_list
            .started_before_a_correction
    );
    let version = tower.version().await;
    tower.remove(owner, waiting, version).await.unwrap();
}

#[tokio::test]
async fn a_list_is_noticed_5_days_before_its_end_until_a_newer_one() {
    let tower = Tower::new().await;
    let owner = &tower.scene.owner;
    let list = tower.saved(days(-10, Some(6))).await.price_list.id;
    for (ends_in, expected) in [(6, 0), (5, 1), (0, 1), (-1, 1)] {
        let ends = days(-10, Some(ends_in));
        let corrected = tower.correct(owner, list, ends, priced(tower.plan, 100));
        corrected.await.unwrap();
        assert_eq!(tower.notices().await, expected, "{ends_in}");
    }
    tower.saved(days(3, None)).await;
    assert_eq!(tower.notices().await, 0);
}

#[tokio::test]
async fn who_only_reads_changes_nothing_and_another_account_finds_nothing() {
    let tower = Tower::new().await;
    let id = tower.saved(days(1, None)).await.price_list.id;
    let version = tower.version().await;
    let reader = tower
        .scene
        .member("Leitura", &[crate::application::usecases::property::READ]);
    let get = async |actor: &Actor| {
        let use_case = GetPriceListUseCase::new(tower.scene.desk());
        let request = GetPriceListRequest {
            ids: (tower.id, id),
        };
        status(use_case.handle(actor, request).await)
    };
    assert_eq!(get(&tower.scene.stranger).await, 404);
    assert_eq!(get(&tower.scene.finance).await, 403);
    for (actor, expected) in [(&reader, 403), (&tower.scene.stranger, 404)] {
        let sent = tower.send(actor, tower.request(version, days(2, None)));
        assert_eq!(status(sent.await), expected);
        let corrected = tower.correct(actor, id, days(1, None), priced(tower.plan, 9));
        assert_eq!(status(corrected.await), expected);
        assert_eq!(status(tower.remove(actor, id, version).await), expected);
    }
    assert_eq!(tower.version().await, version);
}
