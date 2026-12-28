use axum::Extension;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::{Encryption, InMemoryStorage, clock};
use sqlx::PgPool;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;

use super::*;
use crate::application::ports::Member;
use crate::application::ports::fakes::{
    InMemoryFollowedDeals, InMemoryMemberDirectory, InMemoryOwnerDirectory, InMemoryRevealLimit,
};
use crate::application::usecases::property::MANAGE;
use crate::test_support::{DealsOfUnits, NoCustomers, SteadyMembers, actor, ample_space, migrated};

const DEALS: &str = "customer:write";

struct Api {
    pool: PgPool,
    router: Router,
    members: Arc<InMemoryMemberDirectory>,
    deals: Arc<DealsOfUnits>,
}

fn in_hours(hours: i64) -> String {
    let at: OffsetDateTime = clock::now() + Duration::hours(hours);
    at.format(&Rfc3339).unwrap()
}

impl Api {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let members = Arc::new(InMemoryMemberDirectory::default());
        let deals = Arc::new(DealsOfUnits::default());
        let context = PropertiesContext {
            pool: pool.clone(),
            members: members.clone(),
            storage: Arc::new(InMemoryStorage::default()),
            photo_space: ample_space(),
            agency_properties_enabled: false,
            referrals_enabled: false,
            owner_search_enabled: true,
            rental_fees_enabled: false,
            transfer_shares_enabled: false,
            is_delivery_paused: false,
            owners: Arc::new(InMemoryOwnerDirectory::default()),
            followed_deals: Arc::new(InMemoryFollowedDeals::default()),
            owner_lock: Arc::new(NoCustomers),
            member_lock: Arc::new(SteadyMembers),
            reserved_deals: deals.clone(),
            reveal_limit: Arc::new(InMemoryRevealLimit::default()),
            encryption: Encryption::from_hex(&"02".repeat(32)).unwrap(),
        };
        Self {
            pool: pool.clone(),
            router: crate::developments_router(&context).merge(crate::units_router(&context)),
            members,
            deals,
        }
    }

    fn person(&self, workspace_id: Uuid, name: &str, permissions: &[&str]) -> Actor {
        let actor = actor(workspace_id, permissions);
        let member = Member {
            id: Uuid::now_v7(),
            user_id: actor.user_id(),
            name: name.into(),
        };
        self.members.add(workspace_id, member);
        actor
    }

    async fn send(&self, who: &Actor, method: &str, uri: &str, body: &Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let router = self.router.clone().layer(Extension(who.clone()));
        let response = router.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn ok(&self, who: &Actor, method: &str, uri: &str, body: Value) -> Value {
        let (status, answer) = self.send(who, method, uri, &body).await;
        assert!((200..300).contains(&status), "{method} {uri} {answer}");
        answer["data"].clone()
    }

    async fn message(&self, who: &Actor, method: &str, uri: &str, body: Value) -> String {
        let (status, answer) = self.send(who, method, uri, &body).await;
        assert_eq!(status, 409, "{method} {uri} {answer}");
        answer["error"]["message"].as_str().unwrap().into()
    }

    /// The address of a development, and its floor plan.
    async fn launch(&self, who: &Actor) -> (String, Value) {
        let body = json!({
            "action_id": Uuid::now_v7(), "name": format!("Inventado {}", Uuid::now_v7()),
            "developer_name": "Construtora Exemplo", "category": "apartment",
            "state": "GO", "city": "Goiânia", "district": "Setor Bueno",
        });
        let development = self.ok(who, "POST", "/developments", body).await;
        let uri = format!("/developments/{}", development["id"].as_str().unwrap());
        let plan = json!({ "action_id": Uuid::now_v7(), "floor_plan": { "name": "2 quartos",
            "category": "apartment", "bedrooms": 2, "availability": "available" } });
        let plan = self
            .ok(who, "POST", &format!("{uri}/floor-plans"), plan)
            .await;
        (uri, plan["id"].clone())
    }

    async fn unit(&self, who: &Actor, uri: &str, plan_id: &Value, number: &str) -> String {
        let body = json!({ "action_id": Uuid::now_v7(),
            "unit": { "floor_plan_id": plan_id, "block": "A", "number": number } });
        let unit = self.ok(who, "POST", &format!("{uri}/units"), body).await;
        format!("{uri}/units/{}", unit["id"].as_str().unwrap())
    }

    fn link(&self, unit: &str) -> Uuid {
        self.deals
            .link(unit.rsplit('/').next().unwrap().parse().unwrap())
    }

    /// As if the day and time had come.
    async fn expire(&self) {
        sqlx::query(
            "UPDATE properties.unit_reservations SET ends_at = now() - interval '1 second'",
        )
        .execute(&self.pool)
        .await
        .unwrap();
    }
}

fn reserve(version: i64, deal_id: Uuid, ends_at: String) -> Value {
    json!({ "version": version, "action_id": Uuid::now_v7(), "deal_id": deal_id,
        "ends_at": ends_at, "accepts_missing_registration": true })
}

#[sqlx::test(migrations = false)]
async fn a_unit_goes_from_available_to_sold_and_only_a_person_answers_a_reservation(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(
        Uuid::now_v7(),
        "Ana Inventada",
        &[READ, WRITE, MANAGE, DEALS],
    );
    let (uri, plan_id) = api.launch(&ana).await;
    let unit = api.unit(&ana, &uri, &plan_id, "101").await;
    let shown = api.ok(&ana, "GET", &unit, Value::Null).await;
    assert_eq!(shown["situation"], "available");
    let same = json!({ "action_id": Uuid::now_v7(),
        "unit": { "floor_plan_id": plan_id, "block": "a", "number": " 101 " } });
    let (status, answer) = api.send(&ana, "POST", &format!("{uri}/units"), &same).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("number")));

    let reservation = format!("{unit}/reservation");
    let deal_id = api.link(&unit);
    let mut unconfirmed = reserve(1, deal_id, in_hours(48));
    unconfirmed["accepts_missing_registration"] = json!(false);
    let (status, answer) = api.send(&ana, "POST", &reservation, &unconfirmed).await;
    assert_eq!(status, 422);
    assert_eq!(answer["error"]["field"], "accepts_missing_registration");
    let past = reserve(1, deal_id, in_hours(-1));
    let (status, answer) = api.send(&ana, "POST", &reservation, &past).await;
    assert_eq!(
        (status, &answer["error"]["field"]),
        (422, &json!("ends_at"))
    );

    let body = reserve(1, deal_id, in_hours(48));
    let reserved = api.ok(&ana, "POST", &reservation, body.clone()).await;
    assert_eq!(reserved["situation"], "reserved");
    assert_eq!(reserved["reservation"]["deal_id"], json!(deal_id));
    // The answer was lost, and it was sent again.
    assert_eq!(
        api.ok(&ana, "POST", &reservation, body).await["version"],
        json!(2)
    );
    let notices = "/developments/reservation-notices";
    assert_eq!(
        api.ok(&ana, "GET", notices, Value::Null).await,
        json!([]),
        "48 hours are left"
    );

    // Never released alone: it stays there, says so, and leads to who answers.
    api.expire().await;
    let expired = api.ok(&ana, "GET", &unit, Value::Null).await;
    assert_eq!(expired["situation"], "expired");
    let noticed = api.ok(&ana, "GET", notices, Value::Null).await;
    assert_eq!(noticed[0]["unit"]["number"], "101");
    let renew = json!({ "version": 2, "ends_at": in_hours(23) });
    let renewed = api.ok(&ana, "PUT", &reservation, renew).await;
    assert_eq!(renewed["situation"], "reserved");
    let noticed = api.ok(&ana, "GET", notices, Value::Null).await;
    assert_eq!(noticed.as_array().unwrap().len(), 1, "less than a day");

    let sale = format!("{unit}/sale");
    let refused = api.message(&ana, "PUT", &sale, json!({ "version": 3 }));
    assert!(refused.await.contains("está reservada"));
    // The deal was closed, lost, removed or changed its unit.
    api.deals.end(deal_id);
    let ended = api.ok(&ana, "GET", &unit, Value::Null).await;
    assert_eq!(ended["situation"], "deal_ended");
    let renew = json!({ "version": 3, "ends_at": in_hours(72) });
    let refused = api.message(&ana, "PUT", &reservation, renew).await;
    assert_eq!(refused, "O negócio desta reserva não está mais aberto.");
    let sold = api.ok(&ana, "PUT", &sale, json!({ "version": 3 })).await;
    assert_eq!(
        (&sold["situation"], &sold["reservation"]),
        (&json!("sold"), &Value::Null)
    );
    let undo = format!("{sale}?version=4");
    let undone = api.ok(&ana, "DELETE", &undo, Value::Null).await;
    assert_eq!(undone["situation"], "available");

    let history = api
        .ok(&ana, "GET", &format!("{unit}/history"), Value::Null)
        .await;
    let kinds: Vec<_> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["kind"])
        .collect();
    assert_eq!(
        kinds,
        ["sale_undone", "sold", "renewed", "reserved", "added"]
    );
    assert_eq!(history[2]["to_ends_at"], renewed["reservation"]["ends_at"]);
    assert_ne!(history[2]["from_ends_at"], Value::Null);
    assert!(!history.to_string().contains(&deal_id.to_string()));
    let audited: Vec<String> = sqlx::query_scalar("SELECT payload::text FROM kernel.outbox")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(
        audited
            .iter()
            .any(|event| event.contains("unit_reservation"))
    );
    assert!(
        !audited
            .iter()
            .any(|event| event.contains(&deal_id.to_string()))
    );
}

#[sqlx::test(migrations = false)]
async fn who_does_not_see_the_deal_is_told_only_that_the_unit_is_reserved(pool: PgPool) {
    let api = Api::new(&pool).await;
    let account = Uuid::now_v7();
    let ana = api.person(account, "Ana Inventada", &[READ, WRITE, MANAGE, DEALS]);
    let reader = api.person(account, "Lia Inventada", &[READ]);
    let writer = api.person(account, "Rui Inventado", &[READ, WRITE]);
    let stranger = api.person(Uuid::now_v7(), "Outra Conta", &[READ, WRITE, MANAGE, DEALS]);
    let (uri, plan_id) = api.launch(&ana).await;
    let unit = api.unit(&ana, &uri, &plan_id, "101").await;
    let reservation = format!("{unit}/reservation");
    let deal_id = api.link(&unit);

    let body = reserve(1, deal_id, in_hours(12));
    for (who, expected) in [(&reader, 403), (&writer, 403), (&stranger, 404)] {
        let (status, _) = api.send(who, "POST", &reservation, &body).await;
        assert_eq!(status, expected);
    }
    api.ok(&ana, "POST", &reservation, body).await;
    let (status, _) = api.send(&stranger, "GET", &unit, &Value::Null).await;
    assert_eq!(status, 404);

    api.deals.hidden.lock().unwrap().push(deal_id);
    let other = api.link(&unit);
    for path in [
        unit.clone(),
        format!("{uri}/units"),
        "/developments/reservation-notices".into(),
        format!("{unit}/history"),
    ] {
        let shown = api.ok(&reader, "GET", &path, Value::Null).await;
        assert!(!shown.to_string().contains(&deal_id.to_string()), "{path}");
    }
    let shown = api.ok(&reader, "GET", &unit, Value::Null).await;
    assert_eq!(shown["situation"], "reserved");
    assert_eq!(shown["reservation"]["is_deal_open"], true);
    let taken = api
        .message(&ana, "POST", &reservation, reserve(2, other, in_hours(12)))
        .await;
    assert_eq!(taken, "Esta unidade acabou de ser reservada.");
    let release = format!("{reservation}?version=2");
    let refused = api.message(&ana, "DELETE", &release, Value::Null).await;
    assert!(refused.contains("negócio que você não vê"), "{refused}");
    api.deals.hidden.lock().unwrap().clear();
    api.ok(&ana, "DELETE", &release, Value::Null).await;
}

#[sqlx::test(migrations = false)]
async fn a_reservation_in_force_keeps_what_it_is_of(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(
        Uuid::now_v7(),
        "Ana Inventada",
        &[READ, WRITE, MANAGE, DEALS],
    );
    let (uri, plan_id) = api.launch(&ana).await;
    let first = api.unit(&ana, &uri, &plan_id, "101").await;
    let second = api.unit(&ana, &uri, &plan_id, "102").await;
    let deal_id = api.link(&first);
    let body = reserve(1, deal_id, in_hours(12));
    api.ok(&ana, "POST", &format!("{first}/reservation"), body)
        .await;

    // A deal has one at a time, also after it changed its unit.
    api.deals.end(deal_id);
    let second_id = second.rsplit('/').next().unwrap().parse().unwrap();
    api.deals.open.lock().unwrap().push((deal_id, second_id));
    let body = reserve(1, deal_id, in_hours(12));
    let refused = api
        .message(&ana, "POST", &format!("{second}/reservation"), body.clone())
        .await;
    assert!(refused.contains("outra unidade"));
    let released = format!("{first}/reservation?version=2");
    api.ok(&ana, "DELETE", &released, Value::Null).await;
    api.ok(&ana, "POST", &format!("{second}/reservation"), body)
        .await;

    let catalog = api.ok(&ana, "GET", &uri, Value::Null).await;
    let version = &catalog["version"];
    let plan = format!("{uri}/floor-plans/{}?version=1", plan_id.as_str().unwrap());
    assert!(
        api.message(&ana, "DELETE", &plan, Value::Null)
            .await
            .contains("unidades nesta planta")
    );
    let whole = format!("{uri}?version={version}");
    let refused = api.message(&ana, "DELETE", &whole, Value::Null).await;
    assert!(refused.contains("unidade reservada") && !refused.contains(&deal_id.to_string()));
    let kept = format!("{second}?version=2");
    assert!(
        api.message(&ana, "DELETE", &kept, Value::Null)
            .await
            .contains("está reservada")
    );

    // A unit comes back, unless another one took its number.
    let removed = api
        .ok(&ana, "DELETE", &format!("{first}?version=3"), Value::Null)
        .await;
    assert_eq!(removed["is_removed"], true);
    let listed = api
        .ok(
            &ana,
            "GET",
            &format!("{uri}/units?removed=true"),
            Value::Null,
        )
        .await;
    assert_eq!(listed.as_array().unwrap().len(), 1);
    let again = api.unit(&ana, &uri, &plan_id, "101").await;
    let restore = format!("{first}/restoration");
    let (status, _) = api
        .send(&ana, "POST", &restore, &json!({ "version": 4 }))
        .await;
    assert_eq!(status, 422);
    api.ok(&ana, "DELETE", &format!("{again}?version=1"), Value::Null)
        .await;
    api.ok(&ana, "POST", &restore, json!({ "version": 4 }))
        .await;

    // What expired is answered by who removes the whole development, and does not hold the deal for ever.
    api.expire().await;
    api.ok(&ana, "DELETE", &whole, Value::Null).await;
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM properties.unit_reservations WHERE closed_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(open, 0);
    let restoration = format!("{uri}/restoration");
    api.ok(&ana, "POST", &restoration, Value::Null).await;
    let history = format!("{second}/history");
    let history = api.ok(&ana, "GET", &history, Value::Null).await;
    assert_eq!(history[0]["kind"], "released");
    assert_eq!(history[0]["changed_by"]["name"], "Ana Inventada");
    assert_ne!(history[0]["from_ends_at"], Value::Null);
    let first = format!("{first}/history");
    let first = api.ok(&ana, "GET", &first, Value::Null).await;
    assert_eq!(first[0]["kind"], "restored", "it had no reservation");
}

#[sqlx::test(migrations = false)]
async fn a_unit_that_waits_for_an_answer_is_on_the_first_page(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(
        Uuid::now_v7(),
        "Ana Inventada",
        &[READ, WRITE, MANAGE, DEALS],
    );
    let (uri, plan_id) = api.launch(&ana).await;
    for (number, hours) in [
        ("10", None),
        ("9", None),
        ("11", Some(48)),
        ("12", Some(12)),
    ] {
        let unit = api.unit(&ana, &uri, &plan_id, number).await;
        if let Some(hours) = hours {
            let body = reserve(1, api.link(&unit), in_hours(hours));
            api.ok(&ana, "POST", &format!("{unit}/reservation"), body)
                .await;
        }
    }
    let mut numbers = Vec::new();
    for page in 1..=2 {
        let page = format!("{uri}/units?per_page=2&page={page}");
        let units = api.ok(&ana, "GET", &page, Value::Null).await;
        let units = units.as_array().unwrap().iter();
        numbers.extend(units.map(|unit| unit["number"].clone()));
    }
    assert_eq!(numbers, ["12", "11", "9", "10"]);
}

/// Straight to the tables, without the locks and the checks of the code.
#[sqlx::test(migrations = false)]
async fn the_database_alone_accepts_one_open_reservation_of_a_unit_and_of_a_deal(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(
        Uuid::now_v7(),
        "Ana Inventada",
        &[READ, WRITE, MANAGE, DEALS],
    );
    let (uri, plan_id) = api.launch(&ana).await;
    let mut units = Vec::new();
    for number in ["101", "102"] {
        let unit = api.unit(&ana, &uri, &plan_id, number).await;
        let id: Uuid = unit.rsplit('/').next().unwrap().parse().unwrap();
        units.push(id);
    }
    let (deal, other) = (Uuid::now_v7(), Uuid::now_v7());
    let insert = async |unit: Uuid, deal: Uuid| {
        let written = sqlx::query(
            "INSERT INTO properties.unit_reservations (id, workspace_id, unit_id, deal_id, action_id, \
             reserved_by_member_id, created_at, ends_at) VALUES (gen_random_uuid(), $1, $2, $3, \
             gen_random_uuid(), gen_random_uuid(), now(), now() - interval '1 hour')",
        )
        .bind(ana.workspace_id())
        .bind(unit)
        .bind(deal)
        .execute(&pool)
        .await;
        written.err().map(|error| {
            let database = error.into_database_error().unwrap();
            database.constraint().unwrap().to_string()
        })
    };
    assert_eq!(insert(units[0], deal).await, None);
    // The end already passed, and it counts all the same.
    let of_unit = Some("unit_reservations_open_unit_unique".to_string());
    assert_eq!(insert(units[0], other).await, of_unit);
    let of_deal = Some("unit_reservations_open_deal_unique".to_string());
    assert_eq!(insert(units[1], deal).await, of_deal);
    sqlx::query(
        "UPDATE properties.unit_reservations SET closed_at = now(), closed_as = 'released'",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(insert(units[0], other).await, None);
    assert_eq!(insert(units[1], deal).await, None);
}

#[sqlx::test(migrations = false)]
async fn twenty_people_reserve_and_one_does(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(
        Uuid::now_v7(),
        "Ana Inventada",
        &[READ, WRITE, MANAGE, DEALS],
    );
    let (uri, plan_id) = api.launch(&ana).await;
    let unit = api.unit(&ana, &uri, &plan_id, "101").await;
    let reservation = format!("{unit}/reservation");
    // The first time it is available, and the second one it expired: whoever takes the place closes it.
    for (version, reserved) in [(1, 1_i64), (2, 2)] {
        let mut asked = tokio::task::JoinSet::new();
        for _ in 0..20 {
            let body = reserve(version, api.link(&unit), in_hours(12));
            let request = Request::builder()
                .method("POST")
                .uri(&reservation)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap();
            let router = api.router.clone().layer(Extension(ana.clone()));
            asked.spawn(async move {
                let response = router.oneshot(request).await.unwrap();
                let status = response.status().as_u16();
                let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
                (status, String::from_utf8(bytes.to_vec()).unwrap())
            });
        }
        let answers = asked.join_all().await;
        let won = answers.iter().filter(|(status, _)| *status == 200).count();
        let lost = answers.iter().filter(|(status, body)| {
            *status == 409 && body.contains("Esta unidade acabou de ser reservada.")
        });
        assert_eq!((won, lost.count()), (1, 19), "{answers:?}");
        let (all, open): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE closed_at IS NULL) \
             FROM properties.unit_reservations",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((all, open), (reserved, 1));
        api.expire().await;
    }
}
