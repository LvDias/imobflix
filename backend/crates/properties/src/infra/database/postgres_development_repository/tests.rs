use shared_kernel::{Actor, AuditAction, AuditChanges};
use time::macros::date;

use super::*;
use crate::application::audit::{developer_renamed, development_event, floor_plan_event};
use crate::application::repositories::traits::{FloorPlanChange, FloorPlanRepository};
use crate::enterprise::entities::{FloorPlan, FloorPlanData, Overview};
use crate::enterprise::value_objects::Availability;
use crate::test_support::{DealsOfUnits, actor, migrated, tower, two_bedrooms};

mod price_lists;

const TODAY: Date = date!(2026 - 12 - 25);

struct Scene {
    pool: PgPool,
    repository: PostgresDevelopmentRepository,
    plans: PostgresFloorPlanRepository,
    ana: Actor,
    member_id: Uuid,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        Self::of(pool)
    }

    /// Another account on each call.
    fn of(pool: &PgPool) -> Self {
        Self {
            pool: pool.clone(),
            repository: PostgresDevelopmentRepository::new(
                pool.clone(),
                Arc::new(DealsOfUnits::default()),
            ),
            plans: PostgresFloorPlanRepository::new(pool.clone()),
            ana: actor(Uuid::now_v7(), &[]),
            member_id: Uuid::now_v7(),
        }
    }

    fn workspace_id(&self) -> Uuid {
        self.ana.workspace_id()
    }

    fn event(&self, development: &Development) -> OutboxEvent {
        let changes = AuditChanges::new();
        development_event(&self.ana, AuditAction::Updated, development, changes).unwrap()
    }

    async fn register(&self, data: DevelopmentData) -> StoredDevelopment {
        let id = self.act(Uuid::now_v7(), data).await.unwrap();
        self.find(id).await.unwrap()
    }

    async fn act(&self, action_id: Uuid, data: DevelopmentData) -> Result<Uuid, UseCaseError> {
        let development = Development::new(self.workspace_id(), self.member_id, data).unwrap();
        let event = self.event(&development);
        self.repository
            .register(&development, action_id, event)
            .await
    }

    async fn find(&self, id: Uuid) -> Option<StoredDevelopment> {
        let found = self.repository.find(self.workspace_id(), id, TODAY);
        found.await.unwrap()
    }

    async fn save(
        &self,
        kind: DevelopmentEventKind,
        before: &Development,
        after: Development,
    ) -> Result<(), UseCaseError> {
        let change = DevelopmentChange {
            kind,
            audit: self.event(before),
            before: before.clone(),
            after,
            member_id: self.member_id,
        };
        self.repository.save(change).await
    }

    async fn update(&self, id: Uuid, data: DevelopmentData) -> Result<(), UseCaseError> {
        let before = self.find(id).await.unwrap().development;
        let after = before.changed(before.record().version, data).unwrap();
        self.save(DevelopmentEventKind::Updated, &before, after)
            .await
    }

    async fn add(
        &self,
        development_id: Uuid,
        action_id: Uuid,
        data: FloorPlanData,
    ) -> Result<Uuid, UseCaseError> {
        let plan = FloorPlan::new(self.workspace_id(), development_id, data, TODAY).unwrap();
        let changes = AuditChanges::new();
        let event = floor_plan_event(&self.ana, AuditAction::Created, &plan, changes).unwrap();
        self.plans
            .add(&plan, self.member_id, action_id, event)
            .await
    }

    async fn plan(&self, development_id: Uuid, data: FloorPlanData) -> Uuid {
        self.add(development_id, Uuid::now_v7(), data)
            .await
            .unwrap()
    }

    async fn change_plan(
        &self,
        kind: DevelopmentEventKind,
        before: &FloorPlan,
        after: FloorPlan,
    ) -> Result<(), UseCaseError> {
        let changes = AuditChanges::new();
        let audit = floor_plan_event(&self.ana, AuditAction::Updated, before, changes).unwrap();
        let change = FloorPlanChange {
            kind,
            before: before.clone(),
            after,
            member_id: self.member_id,
            audit,
        };
        self.plans.save(change).await.map(|_| ())
    }

    async fn price_list(
        &self,
        development_id: Uuid,
        starts_on: Date,
        prices: &[(Uuid, i64)],
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO properties.price_lists (id, workspace_id, development_id, action_id, \
             starts_on, saved_by_member_id, created_at) VALUES ($1, $2, $3, $1, $4, $5, now())",
        )
        .bind(id)
        .bind(self.workspace_id())
        .bind(development_id)
        .bind(starts_on)
        .bind(self.member_id)
        .execute(&self.pool)
        .await
        .unwrap();
        for (floor_plan_id, price_cents) in prices {
            sqlx::query(
                "INSERT INTO properties.price_list_prices (workspace_id, development_id, \
                 price_list_id, floor_plan_id, price_cents) VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(self.workspace_id())
            .bind(development_id)
            .bind(id)
            .bind(floor_plan_id)
            .bind(price_cents)
            .execute(&self.pool)
            .await
            .unwrap();
        }
        id
    }

    async fn rename(&self, renamed: &Developer) -> Result<(), UseCaseError> {
        let audit = developer_renamed(&self.ana, renamed).unwrap();
        self.repository.rename_developer(renamed, audit).await
    }

    async fn listed(&self, filter: DevelopmentFilter) -> Vec<String> {
        let page = PageRequest::default();
        let listed = self
            .repository
            .list(self.workspace_id(), &filter, TODAY, page);
        let (found, total) = listed.await.unwrap();
        assert_eq!(found.len() as u64, total);
        let names = found.iter().map(|one| one.development.data().name.clone());
        names.collect()
    }

    async fn developers(&self) -> Vec<String> {
        sqlx::query_scalar(
            "SELECT name FROM properties.developers WHERE workspace_id = $1 ORDER BY name",
        )
        .bind(self.workspace_id())
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

fn named(name: &str) -> DevelopmentData {
    DevelopmentData {
        name: name.into(),
        ..tower()
    }
}

fn by(developer_name: &str) -> DevelopmentData {
    DevelopmentData {
        developer_name: developer_name.into(),
        ..tower()
    }
}

fn sized(name: &str, area: i64, bedrooms: i16) -> FloorPlanData {
    FloorPlanData {
        name: name.into(),
        private_area: Some(area.into()),
        bedrooms: Some(bedrooms),
        ..two_bedrooms()
    }
}

fn everything() -> DevelopmentFilter {
    DevelopmentFilter {
        text: None,
        state: None,
        city: None,
        district: None,
        works: None,
        bedrooms_from: None,
        price_from: None,
        price_to: None,
        sort: DevelopmentSort::Updated,
    }
}

fn status<T>(result: Result<T, UseCaseError>) -> u16 {
    result.err().unwrap().status().as_u16()
}

#[sqlx::test(migrations = false)]
async fn every_field_comes_back_as_it_was_saved(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let stored = scene.register(tower()).await;
    let text = |value: &str| Some(value.to_string());
    let data = DevelopmentData {
        works: Some(Works::UnderConstruction),
        delivery_month: Some(date!(2028 - 12 - 01)),
        registration_number: text("R-1 inventado"),
        differentials: vec!["Piscina".into(), "Academia".into()],
        zip_code: text("74000000"),
        street: text("Rua Inventada"),
        number: text("10"),
        complement: text("Lote 2"),
        reference_points: vec!["Parque".into()],
        description: text("Texto"),
        private_notes: text("Nota"),
        ..tower()
    };
    let id = stored.development.record().id;
    scene.update(id, data.clone()).await.unwrap();
    let saved = scene.find(id).await.unwrap();
    assert_eq!(saved.development.data(), &data);
    assert_eq!(saved.development.record().version, 2);

    let plan = FloorPlanData {
        total_area: Some(80.into()),
        suites: Some(1),
        bathrooms: Some(2),
        parking_spaces: Some(3),
        ..two_bedrooms()
    };
    scene.plan(id, plan.clone()).await;
    let found = scene.find(id).await.unwrap().floor_plans;
    assert_eq!(found[0].floor_plan.data(), &plan);
    assert_eq!(found[0].floor_plan.record().checked_on, TODAY);
}

#[sqlx::test(migrations = false)]
async fn another_account_reaches_nothing(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let other = Scene::of(&pool);
    let action_id = Uuid::now_v7();
    let id = scene.act(action_id, tower()).await.unwrap();
    let stored = scene.find(id).await.unwrap();
    let plan_id = scene.plan(id, two_bedrooms()).await;
    let account = other.workspace_id();
    let page = PageRequest::default;
    let repository = &other.repository;

    assert!(other.find(id).await.is_none());
    assert!(other.listed(everything()).await.is_empty());
    let places = repository.list_places(account).await.unwrap();
    assert!(places.is_empty());
    let history = repository.list_history(account, id, page()).await.unwrap();
    assert_eq!(history.1, 0);
    let developers = repository.list_developers(account, None, page()).await;
    assert_eq!(developers.unwrap().1, 0);
    let developer = repository
        .find_developer(account, stored.developer.id)
        .await;
    assert!(developer.unwrap().is_none());
    let known = repository.find_developer_name(account, "Construtora Exemplo");
    assert!(known.await.unwrap().is_none());
    let repeated = repository.find_action(account, scene.member_id, action_id);
    assert!(repeated.await.unwrap().is_none());
    let twin = Development::new(account, other.member_id, tower()).unwrap();
    assert!(repository.find_same_name(&twin).await.unwrap().is_none());

    // What a mistake of the layer above would send.
    let mut stolen = stored.development.record().clone();
    stolen.workspace_id = account;
    let stolen = Development::restore(stolen);
    let after = stolen.touched(1).unwrap();
    let removed = other.save(DevelopmentEventKind::Removed, &stolen, after);
    assert_eq!(status(removed.await), 409);
    assert_eq!(
        status(other.add(id, Uuid::now_v7(), two_bedrooms()).await),
        409
    );
    let found = scene.find(id).await.unwrap();
    let mut plan = found.floor_plans[0].floor_plan.record().clone();
    plan.workspace_id = account;
    let plan = FloorPlan::restore(plan);
    let after = plan.touched(1).unwrap();
    let kind = DevelopmentEventKind::FloorPlanRemoved;
    assert_eq!(status(other.change_plan(kind, &plan, after).await), 409);

    assert_eq!(found.floor_plans[0].floor_plan.record().id, plan_id);
    let kind = DevelopmentEventKind::Removed;
    let after = found.development.touched(1).unwrap();
    scene.save(kind, &found.development, after).await.unwrap();
    let taken = repository.find_removed(account, id).await.unwrap();
    assert!(taken.is_none());
    let removed = repository.list_removed(account, None, page()).await;
    assert_eq!(removed.unwrap().1, 0);
}

#[sqlx::test(migrations = false)]
async fn the_prices_shown_are_the_ones_of_the_last_list_that_started(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.register(tower()).await.development.record().id;
    let large = scene.plan(id, sized("4 quartos", 116, 4)).await;
    let medium = scene.plan(id, sized("2 quartos", 65, 2)).await;
    let small = FloorPlanData {
        availability: Availability::Unavailable,
        ..sized("1 quarto", 48, 1)
    };
    let small = scene.plan(id, small).await;
    let earlier = [(large, 1), (medium, 2), (small, 3)];
    scene.price_list(id, date!(2026 - 01 - 01), &earlier).await;
    let current = [
        (large, 105_000_000),
        (medium, 59_600_000),
        (small, 54_000_000),
    ];
    let current = scene.price_list(id, TODAY, &current).await;
    let waiting = [(medium, 4), (large, 5)];
    let waiting = scene.price_list(id, date!(2026 - 12 - 26), &waiting).await;
    scene
        .price_list(id, date!(2027 - 06 - 01), &[(medium, 6)])
        .await;

    let found = scene.find(id).await.unwrap();
    assert_eq!(found.price_list.unwrap().id, current);
    assert_eq!(found.next_price_list.unwrap().id, waiting);
    assert_eq!(found.price_lists_count, 4);
    let names = found.floor_plans.iter().map(|plan| {
        let price = plan.price.unwrap().price_cents;
        (plan.floor_plan.data().name.as_str(), price)
    });
    let expected = [
        ("1 quarto", 54_000_000),
        ("2 quartos", 59_600_000),
        ("4 quartos", 105_000_000),
    ];
    assert_eq!(names.collect::<Vec<_>>(), expected);
    let overview = Overview::of(&found.floor_plans);
    assert_eq!(overview.lowest_price_cents, Some(59_600_000));

    // The removed one leaves the page and no price is erased.
    let plan = &found.floor_plans[1].floor_plan;
    let kind = DevelopmentEventKind::FloorPlanRemoved;
    let after = plan.touched(1).unwrap();
    scene.change_plan(kind, plan, after).await.unwrap();
    let left: Vec<i64> = sqlx::query_scalar(
        "SELECT price_cents FROM properties.price_list_prices WHERE floor_plan_id = $1 \
         ORDER BY price_cents",
    )
    .bind(medium)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(left, [2, 4, 6, 59_600_000]);
    let found = scene.find(id).await.unwrap();
    assert_eq!(found.floor_plans.len(), 2);
    // The name is free again.
    scene.plan(id, sized("2 quartos", 70, 2)).await;
}

#[sqlx::test(migrations = false)]
async fn bedrooms_and_price_are_of_the_same_floor_plan_and_never_of_an_unavailable_one(
    pool: PgPool,
) {
    let scene = Scene::new(&pool).await;
    let place = |name: &str, city: &str, works| DevelopmentData {
        name: name.into(),
        city: city.into(),
        works,
        ..tower()
    };
    let alfa = scene
        .register(DevelopmentData {
            delivery_month: Some(date!(2029 - 01 - 01)),
            ..place("Alfa", "Goiânia", Some(Works::Planned))
        })
        .await;
    let beta = scene
        .register(DevelopmentData {
            developer_name: "Édifica Inventada".into(),
            delivery_month: Some(date!(2027 - 01 - 01)),
            district: "Centro Fictício".into(),
            ..place("Beta", "Anápolis", Some(Works::Ready))
        })
        .await;
    let [alfa, beta] = [alfa, beta].map(|one| one.development.record().id);
    let one = scene.plan(alfa, sized("1 quarto", 48, 1)).await;
    let three = scene.plan(alfa, sized("3 quartos", 90, 3)).await;
    scene
        .price_list(alfa, date!(2026 - 01 - 01), &[(three, 100)])
        .await;
    scene
        .price_list(alfa, TODAY, &[(one, 300), (three, 900)])
        .await;
    let gone = FloorPlanData {
        availability: Availability::Unavailable,
        ..sized("4 quartos", 120, 4)
    };
    let gone = scene.plan(beta, gone).await;
    let two = scene.plan(beta, sized("2 quartos", 60, 2)).await;
    scene
        .price_list(beta, TODAY, &[(gone, 100), (two, 500)])
        .await;
    scene.register(place("Gama", "Goiânia", None)).await;

    let text = |value: &str| Some(value.to_string());
    let base = everything;
    for (filter, expected) in [
        (base(), vec!["Gama", "Beta", "Alfa"]),
        (
            DevelopmentFilter {
                sort: DevelopmentSort::PriceAsc,
                ..base()
            },
            vec!["Alfa", "Beta", "Gama"],
        ),
        (
            DevelopmentFilter {
                sort: DevelopmentSort::DeliveryAsc,
                ..base()
            },
            vec!["Beta", "Alfa", "Gama"],
        ),
        (
            DevelopmentFilter {
                text: text("ALFA"),
                ..base()
            },
            vec!["Alfa"],
        ),
        (
            DevelopmentFilter {
                text: text("edifica"),
                ..base()
            },
            vec!["Beta"],
        ),
        (
            DevelopmentFilter {
                state: text("GO"),
                city: text("anapolis"),
                ..base()
            },
            vec!["Beta"],
        ),
        (
            DevelopmentFilter {
                district: text("CENTRO FICTICIO"),
                ..base()
            },
            vec!["Beta"],
        ),
        (
            DevelopmentFilter {
                works: Some(Works::Planned),
                ..base()
            },
            vec!["Alfa"],
        ),
        (
            DevelopmentFilter {
                bedrooms_from: Some(3),
                ..base()
            },
            vec!["Alfa"],
        ),
        (
            DevelopmentFilter {
                bedrooms_from: Some(3),
                price_to: Some(500),
                ..base()
            },
            vec![],
        ),
        (
            DevelopmentFilter {
                price_to: Some(150),
                ..base()
            },
            vec![],
        ),
        (
            DevelopmentFilter {
                price_from: Some(250),
                price_to: Some(300),
                ..base()
            },
            vec!["Alfa"],
        ),
    ] {
        let shown = format!("{filter:?}");
        assert_eq!(scene.listed(filter).await, expected, "{shown}");
    }

    let account = scene.workspace_id();
    let second = PageRequest::new(Some(2), Some(1)).unwrap();
    let listed = scene
        .repository
        .list(account, &everything(), TODAY, second)
        .await;
    let (found, total) = listed.unwrap();
    assert_eq!((found.len(), total), (1, 3));
    assert_eq!(found[0].development.record().id, beta);
}

#[sqlx::test(migrations = false)]
async fn who_does_not_manage_sees_only_the_removed_ones_they_registered(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let broker = Scene {
        ana: scene.ana.clone(),
        ..Scene::of(&pool)
    };
    for (registered_by, name) in [(&scene, "Da Ana"), (&broker, "Do Caio")] {
        let one = registered_by.register(named(name)).await.development;
        let after = one.touched(1).unwrap();
        let kind = DevelopmentEventKind::Removed;
        scene.save(kind, &one, after).await.unwrap();
    }
    for (registered_by, expected) in [
        (None, vec!["Do Caio", "Da Ana"]),
        (Some(broker.member_id), vec!["Do Caio"]),
        (Some(Uuid::now_v7()), vec![]),
    ] {
        let page = PageRequest::default();
        let account = scene.workspace_id();
        let listed = scene.repository.list_removed(account, registered_by, page);
        let (removed, total) = listed.await.unwrap();
        let names: Vec<&str> = removed.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, expected);
        assert_eq!(total, expected.len() as u64);
    }
}

#[sqlx::test(migrations = false)]
async fn of_two_saves_of_the_same_page_at_once_only_one_enters(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let before = scene.register(tower()).await.development;
    let save = |name: &str| {
        let after = before.changed(1, named(name)).unwrap();
        scene.save(DevelopmentEventKind::Updated, &before, after)
    };
    let (first, second) = tokio::join!(save("Primeiro"), save("Segundo"));
    assert_ne!(first.is_ok(), second.is_ok());
    assert_eq!(status(first.and(second)), 409);
    let saved = scene.find(before.record().id).await.unwrap().development;
    assert_eq!(saved.record().version, 2);
}

/// Until the other one waits for a lock.
async fn somebody_waits(pool: &PgPool) {
    for _ in 0..500 {
        let is_waiting: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock')",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if is_waiting {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("nobody waited");
}

#[sqlx::test(migrations = false)]
async fn a_rename_waits_for_who_is_choosing_the_same_name_and_is_refused(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let known = scene.register(tower()).await.developer;
    let renamed = known.renamed(1, "Outra Exemplo".into()).unwrap();
    let account = scene.workspace_id();
    // As registering and changing the developer of a development do.
    let mut choosing = pool.begin().await.unwrap();
    hold_developers(&mut choosing, account).await.unwrap();
    let name = "OUTRA exemplo";
    choose_developer(&mut choosing, account, name)
        .await
        .unwrap();
    let (refused, ()) = tokio::join!(scene.rename(&renamed), async {
        somebody_waits(&pool).await;
        choosing.commit().await.unwrap();
    });
    assert_eq!(status(refused), 409);

    for round in 0..10 {
        let own = scene.register(by(&format!("Construtora {round}"))).await;
        let moved = scene.register(by(&format!("De passagem {round}"))).await;
        let name = format!("Disputada {round}");
        let renamed = own.developer.renamed(1, name.clone()).unwrap();
        let (renaming, registered, changed) = tokio::join!(
            scene.rename(&renamed),
            scene.act(Uuid::now_v7(), by(&name)),
            scene.update(moved.development.record().id, by(&name)),
        );
        registered.unwrap();
        changed.unwrap();
        if renaming.is_err() {
            assert_eq!(status(renaming), 409);
        }
        let mut same = scene.developers().await;
        same.retain(|one| *one == name);
        assert_eq!(same.len(), 1);
    }
}

#[sqlx::test(migrations = false)]
async fn a_developer_lives_while_a_development_uses_it_even_a_removed_one(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let first = scene.register(tower()).await;
    let second = scene.register(by("CONSTRUTORA EXEMPLO")).await;
    assert_eq!(second.developer.id, first.developer.id);
    assert_eq!(second.developer.name, "Construtora Exemplo");
    assert_eq!(second.developer.developments_count, 2);
    let [first, second] = [first, second].map(|one| one.development);

    let after = first.touched(1).unwrap();
    let kind = DevelopmentEventKind::Removed;
    scene.save(kind, &first, after).await.unwrap();
    let id = second.record().id;
    scene.update(id, by("Outra Exemplo")).await.unwrap();
    let both = ["Construtora Exemplo", "Outra Exemplo"];
    assert_eq!(scene.developers().await, both);
    let page = PageRequest::default();
    let account = scene.workspace_id();
    let listed = scene
        .repository
        .list_developers(account, Some("exemplo"), page);
    let (listed, total) = listed.await.unwrap();
    assert_eq!((listed[0].name.as_str(), total), ("Outra Exemplo", 1));

    scene.update(id, by("Terceira Exemplo")).await.unwrap();
    let left = ["Construtora Exemplo", "Terceira Exemplo"];
    assert_eq!(scene.developers().await, left);

    let renamed = listed_developer(&scene, "Terceira").await;
    let taken = renamed.renamed(1, "construtora exemplo".into()).unwrap();
    let audit = developer_renamed(&scene.ana, &taken).unwrap();
    let refused = scene.repository.rename_developer(&taken, audit.clone());
    let message = refused.await.unwrap_err().body().error.message;
    assert!(message.contains("num empreendimento removido"), "{message}");
    let open = scene.find(id).await.unwrap().development;
    let renamed = renamed.renamed(1, "TERCEIRA Exemplo".into()).unwrap();
    let saved = scene.repository.rename_developer(&renamed, audit.clone());
    saved.await.unwrap();
    let late = scene.repository.rename_developer(&renamed, audit);
    assert_eq!(status(late.await), 409);
    let shown = scene.find(id).await.unwrap();
    assert_eq!(shown.development.data().developer_name, "TERCEIRA Exemplo");
    // The record that was open before the rename still saves, and keeps the new name.
    let data = DevelopmentData {
        description: Some("Texto".into()),
        ..open.data().clone()
    };
    let after = open.changed(open.record().version, data).unwrap();
    let kind = DevelopmentEventKind::Updated;
    scene.save(kind, &open, after).await.unwrap();
    let shown = scene.find(id).await.unwrap().development;
    assert_eq!(shown.data().developer_name, "TERCEIRA Exemplo");
}

async fn listed_developer(scene: &Scene, text: &str) -> Developer {
    let page = PageRequest::default();
    let account = scene.workspace_id();
    let listed = scene.repository.list_developers(account, Some(text), page);
    listed.await.unwrap().0.pop().unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_developer_left_by_one_and_chosen_by_another_at_once_is_never_lost(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    for round in 0..10 {
        let name = format!("Construtora {round}");
        let id = scene.register(by(&name)).await.development.record().id;
        let (left, chosen, new) = tokio::join!(
            scene.update(id, by("Outra Exemplo")),
            scene.act(Uuid::now_v7(), by(&name)),
            scene.act(Uuid::now_v7(), by("Outra Exemplo")),
        );
        left.unwrap();
        let chosen = scene.find(chosen.unwrap()).await.unwrap();
        assert_eq!(chosen.developer.name, name);
        let new = scene.find(new.unwrap()).await.unwrap();
        let moved = scene.find(id).await.unwrap();
        assert_eq!(moved.developer.id, new.developer.id);
    }
}

#[sqlx::test(migrations = false)]
async fn the_same_send_twice_at_once_registers_and_adds_only_one(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let action_id = Uuid::now_v7();
    let (first, second) =
        tokio::join!(scene.act(action_id, tower()), scene.act(action_id, tower()));
    let id = first.unwrap();
    assert_eq!(second.unwrap(), id);
    let (first, second) = tokio::join!(
        scene.add(id, action_id, two_bedrooms()),
        scene.add(id, action_id, two_bedrooms())
    );
    assert_eq!(first.unwrap(), second.unwrap());
    let found = scene.find(id).await.unwrap();
    assert_eq!(found.floor_plans.len(), 1);
    assert_eq!(found.development.record().catalog_version, 2);
    let page = PageRequest::default();
    let account = scene.workspace_id();
    let (_, total) = scene
        .repository
        .list_history(account, id, page)
        .await
        .unwrap();
    assert_eq!(total, 2);
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(events, 2);
}

#[sqlx::test(migrations = false)]
async fn a_floor_plan_needs_a_free_name_a_place_among_the_100_and_its_own_version(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let id = scene.register(tower()).await.development.record().id;
    let first = scene.plan(id, two_bedrooms()).await;
    let same = sized("2 QUARTOS", 70, 2);
    assert_eq!(status(scene.add(id, Uuid::now_v7(), same).await), 422);
    let second = scene.plan(id, sized("3 quartos", 90, 3)).await;
    let found = scene.find(id).await.unwrap().floor_plans;
    let of = |id| {
        let mut plans = found.iter().map(|plan| &plan.floor_plan);
        plans.find(|plan| plan.record().id == id).unwrap()
    };
    let kind = DevelopmentEventKind::FloorPlanChanged;
    let taken = of(second).changed(1, sized("2 Quartos", 90, 3), TODAY);
    let taken = scene.change_plan(kind, of(second), taken.unwrap()).await;
    assert_eq!(status(taken), 422);
    let at = async || scene.find(id).await.unwrap().updated_at;
    let before = at().await;
    let again = of(second).checked(1, Availability::Available, TODAY);
    let again = scene.change_plan(kind, of(second), again.unwrap()).await;
    again.unwrap();
    assert_eq!(at().await, before, "a check alone is not a change");
    // An old page hears that before the name that it repeats.
    let late = of(second).changed(1, sized("2 Quartos", 90, 3), TODAY);
    let late = scene.change_plan(kind, of(second), late.unwrap()).await;
    assert_eq!(status(late), 409);
    let checked = of(first).checked(1, Availability::FewUnits, TODAY).unwrap();
    let (one, other) = tokio::join!(
        scene.change_plan(kind, of(first), checked.clone()),
        scene.change_plan(kind, of(first), checked)
    );
    assert_ne!(one.is_ok(), other.is_ok());
    assert!(at().await > before);
    let development = scene.find(id).await.unwrap().development;
    assert_eq!(development.record().catalog_version, 3);

    sqlx::query(
        "INSERT INTO properties.floor_plans (id, workspace_id, development_id, action_id, \
         added_by_member_id, name, category, availability, checked_on, created_at) \
         SELECT gen_random_uuid(), workspace_id, id, gen_random_uuid(), \
         registered_by_member_id, 'Planta ' || n, 'apartment', 'available', now(), now() \
         FROM properties.developments, generate_series(1, 98) n",
    )
    .execute(&pool)
    .await
    .unwrap();
    let above = scene.add(id, Uuid::now_v7(), sized("Outra", 10, 1)).await;
    assert_eq!(status(above), 409);

    let after = development.touched(1).unwrap();
    let kind = DevelopmentEventKind::Removed;
    scene.save(kind, &development, after).await.unwrap();
    let late = scene.add(id, Uuid::now_v7(), sized("Tarde", 10, 1)).await;
    assert_eq!(status(late), 409);
}

#[sqlx::test(migrations = false)]
async fn a_price_never_belongs_to_a_floor_plan_of_another_development(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let ours = scene.register(tower()).await.development.record().id;
    let theirs = scene.register(named("Outro")).await.development.record().id;
    let plan = scene.plan(theirs, two_bedrooms()).await;
    let list = scene.price_list(ours, TODAY, &[]).await;
    let refused = sqlx::query(
        "INSERT INTO properties.price_list_prices (workspace_id, development_id, price_list_id, \
         floor_plan_id, price_cents) VALUES ($1, $2, $3, $4, 1)",
    )
    .bind(scene.workspace_id())
    .bind(ours)
    .bind(list)
    .bind(plan)
    .execute(&pool)
    .await
    .unwrap_err();
    let code = refused.as_database_error().and_then(|error| error.code());
    assert_eq!(code.as_deref(), Some("23503"));
}
