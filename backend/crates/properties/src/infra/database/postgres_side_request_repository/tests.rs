use shared_kernel::{AuditAction, AuditChanges, clock};
use time::macros::date;

use super::super::ownership::erase_owner;
use super::super::postgres_property_repository::PostgresPropertyRepository;
use super::*;
use crate::application::audit::property_event;
use crate::application::repositories::traits::PropertyRepository;
use crate::application::scope::Access;
use crate::application::usecases::property::{MANAGE, READ, READ_DOCUMENTS, WRITE};
use crate::enterprise::entities::{Listing, Property, TeamMember};
use crate::test_support::{NoCustomers, SteadyMembers, actor, flat, migrated};

const WHOLE: [&str; 4] = [READ, WRITE, MANAGE, READ_DOCUMENTS];

struct Scene {
    pool: PgPool,
    properties: PostgresPropertyRepository,
    requests: PostgresSideRequestRepository,
    ana: Actor,
    bia: Uuid,
}

impl Scene {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let door = WriteDoor::new(pool.clone(), Arc::new(SteadyMembers));
        Self {
            pool: pool.clone(),
            properties: PostgresPropertyRepository::new(door.clone()),
            requests: PostgresSideRequestRepository::new(door, Arc::new(NoCustomers)),
            ana: actor(Uuid::now_v7(), &WHOLE).in_agency(Uuid::now_v7()),
            bia: Uuid::now_v7(),
        }
    }

    fn event(&self, property: &Property) -> OutboxEvent {
        let changes = AuditChanges::new();
        property_event(&self.ana, AuditAction::Updated, property, changes).unwrap()
    }

    /// Of the agency, and captured by Bia.
    async fn property(&self) -> Property {
        let listing = Listing {
            belongs_to: BelongsTo::Agency,
            captor_member_id: Some(self.bia),
        };
        let account = self.ana.workspace_id();
        let today = date!(2026 - 12 - 25);
        let property = Property::new(account, self.bia, Some(listing), flat(), today).unwrap();
        let event = self.event(&property);
        let id = self
            .properties
            .register(&self.ana, &property, Uuid::now_v7(), event);
        let id = id.await.unwrap();
        let stored = self.properties.find(account, id).await.unwrap();
        stored.unwrap().property
    }

    async fn ask(&self, property: &Property, asks: Uuid) -> Result<SideRequest, UseCaseError> {
        let request = SideRequest {
            id: Uuid::now_v7(),
            property_id: property.record().id,
            change: SideChange {
                to: BelongsTo::Captor,
                captor_member_id: self.bia,
                requested_by: asks,
            },
            status: SideRequestStatus::Open,
            created_at: clock::now(),
            answered_at: None,
            answered_by: None,
        };
        let event = self.event(property);
        self.requests
            .open(&self.ana, property.record(), &request, event)
            .await?;
        Ok(request)
    }

    async fn status(&self, request: &SideRequest) -> SideRequest {
        let (account, property) = (self.ana.workspace_id(), request.property_id);
        let found = self.requests.find(account, property, request.id).await;
        found.unwrap().unwrap().request
    }

    async fn list(&self, seen: SeenBy, filter: SideRequestFilter) -> Vec<Uuid> {
        let listed = self.requests.list(seen, filter, PageRequest::default());
        let (listed, total) = listed.await.unwrap();
        assert_eq!(listed.len() as u64, total);
        listed.iter().map(|one| one.request.id).collect()
    }
}

#[sqlx::test(migrations = false)]
async fn another_account_never_reaches_a_request(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let property = scene.property().await;
    let request = scene.ask(&property, scene.bia).await.unwrap();
    let other = actor(Uuid::now_v7(), &WHOLE).in_agency(Uuid::now_v7());
    let (account, id) = (other.workspace_id(), request.property_id);
    let found = scene.requests.find(account, id, request.id).await;
    assert_eq!(found.unwrap(), None);
    let seen = Scope::from(&other).seen(Access::Everything);
    let everything = SideRequestFilter::default();
    assert!(scene.list(seen, everything).await.is_empty());

    let status = SideRequestStatus::Refused;
    let (record, event) = (property.record(), scene.event(&property));
    let closed = scene
        .requests
        .close(&other, record, &request, status, event);
    let closed = closed.await.unwrap_err();
    assert_eq!(closed.status().as_u16(), 404);
    assert_eq!(scene.status(&request).await.status, SideRequestStatus::Open);
}

/// The query and `SideChange::can_answer` have the same rule.
#[sqlx::test(migrations = false)]
async fn the_ones_to_answer_are_the_ones_the_rule_says(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let ana = scene.ana.agency_member_id().unwrap();
    let mut requests = Vec::new();
    for asks in [scene.bia, ana] {
        let property = scene.property().await;
        requests.push(scene.ask(&property, asks).await.unwrap());
    }
    let property = scene.property().await;
    let closed = scene.ask(&property, scene.bia).await.unwrap();
    let (record, event) = (property.record(), scene.event(&property));
    let status = SideRequestStatus::Cancelled;
    let cancelled = scene
        .requests
        .close(&scene.ana, record, &closed, status, event);
    cancelled.await.unwrap();

    let seen = Scope::from(&scene.ana).seen(Access::Everything);
    for (id, is_manager) in [
        (ana, true),
        (scene.bia, false),
        (scene.bia, true),
        (Uuid::now_v7(), false),
        (Uuid::now_v7(), true),
    ] {
        let who = TeamMember { id, is_manager };
        let theirs = requests.iter().rev();
        let theirs = theirs.filter(|request| request.change.can_answer(who));
        let expected: Vec<Uuid> = theirs.map(|request| request.id).collect();
        let filter = SideRequestFilter {
            answerable_by: Some(who),
            ..SideRequestFilter::default()
        };
        assert_eq!(scene.list(seen, filter).await, expected);
    }
    // The open ones come first, though the closed one is the last asked.
    let all = scene.list(seen, SideRequestFilter::default()).await;
    assert_eq!(all, [requests[1].id, requests[0].id, closed.id]);
    let filter = SideRequestFilter {
        status: Some(status),
        property_id: Some(closed.property_id),
        ..SideRequestFilter::default()
    };
    assert_eq!(scene.list(seen, filter).await, [closed.id]);
}

#[sqlx::test(migrations = false)]
async fn a_property_has_one_open_request_and_erasing_its_owner_cancels_it(pool: PgPool) {
    let scene = Scene::new(&pool).await;
    let property = scene.property().await;
    let request = scene.ask(&property, scene.bia).await.unwrap();
    let again = scene.ask(&property, scene.bia).await.unwrap_err();
    assert_eq!(again.body().error.message, ALREADY_OPEN);

    let (account, rui) = (scene.ana.workspace_id(), Uuid::now_v7());
    let owner = "INSERT INTO properties.owners VALUES ($1, $2, $3, $2, now())";
    let owner = sqlx::query(owner)
        .bind(account)
        .bind(request.property_id)
        .bind(rui);
    owner.execute(&scene.pool).await.unwrap();
    let mut conn = scene.pool.acquire().await.unwrap();
    let erased = erase_owner(&mut conn, account, rui, clock::now()).await;
    assert_eq!(erased.unwrap().ids, [request.property_id]);
    let cancelled = scene.status(&request).await;
    assert_eq!(cancelled.status, SideRequestStatus::Cancelled);
    assert!(cancelled.answered_at.is_some() && cancelled.answered_by.is_none());
}
