use axum::Extension;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use serde_json::{Value, json};
use shared_kernel::{Encryption, InMemoryStorage};
use sqlx::PgPool;
use tower::ServiceExt;

use super::*;
use crate::PropertiesContext;
use crate::application::ports::Member;
use crate::application::ports::fakes::{
    InMemoryFollowedDeals, InMemoryMemberDirectory, InMemoryOwnerDirectory, InMemoryRevealLimit,
};
use crate::application::usecases::property::{MANAGE, READ, WRITE};
use crate::test_support::{DealsOfUnits, NoCustomers, SteadyMembers, actor, ample_space, migrated};

struct Api {
    router: Router,
    members: Arc<InMemoryMemberDirectory>,
}

impl Api {
    async fn new(pool: &PgPool) -> Self {
        migrated(pool).await;
        let members = Arc::new(InMemoryMemberDirectory::default());
        let router = crate::router(&PropertiesContext {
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
            reserved_deals: Arc::new(DealsOfUnits::default()),
            reveal_limit: Arc::new(InMemoryRevealLimit::default()),
            encryption: Encryption::from_hex(&"02".repeat(32)).unwrap(),
        });
        Self { router, members }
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
        answer
    }
}

fn required_fields() -> Value {
    json!({
        "action_id": Uuid::now_v7(), "purpose": "sale", "category": "apartment",
        "state": "go", "city": "Goiânia", "district": "Setor Bueno",
    })
}

fn with(mut body: Value, changes: Value) -> Value {
    let fields = body.as_object_mut().unwrap();
    fields.extend(changes.as_object().unwrap().clone());
    body
}

fn uri_of(property: &Value) -> String {
    format!("/properties/{}", property["data"]["id"].as_str().unwrap())
}

#[sqlx::test(migrations = false)]
async fn a_property_is_registered_completed_repriced_sold_removed_and_restored(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(Uuid::now_v7(), "Ana Inventada", &[READ, WRITE, MANAGE]);
    let body = required_fields();
    let created = api.ok(&ana, "POST", "/properties", body.clone()).await;
    let again = api.ok(&ana, "POST", "/properties", body).await;
    assert_eq!(again["data"]["id"], created["data"]["id"]);
    let data = &created["data"];
    for (field, expected) in [
        ("code", json!("IM-0001")),
        ("version", json!(1)),
        ("status", json!("available")),
        ("state", json!("GO")),
        ("title", json!("Apartamento, Setor Bueno")),
        ("title_is_manual", json!(false)),
        ("guarantees", json!([])),
        ("private_notes", Value::Null),
        ("can_manage", json!(true)),
        ("has_price_history", json!(false)),
        (
            "missing",
            json!(["price", "area", "bedrooms", "address", "description"]),
        ),
    ] {
        assert_eq!(data[field], expected, "{field}");
    }
    // An answer of an individual account does not change with the agencies.
    assert!(data.get("listing").is_none());
    let uri = uri_of(&created);
    let complete = json!({
        "version": 1, "purpose": "sale_and_rent", "sale_price_cents": 45_000_000,
        "rent_cents": 250_000, "condominium_fee_cents": 48_000, "property_tax_cents": 120_000,
        "property_tax_period": "yearly", "guarantees": ["deposit", "investment_fund_shares"],
        "available_from": "2027-01-10", "private_area": "82.50", "bedrooms": 3, "suites": 1,
        "zip_code": "74000-000", "number": "10", "unit": "101", "description": "Texto",
        "private_notes": "Nota", "reference_points": ["Parque"],
    });
    let saved = api.ok(&ana, "PATCH", &uri, complete.clone()).await;
    let data = &saved["data"];
    assert_eq!(data["monthly_total_cents"], 308_000);
    assert_eq!(data["private_area"], "82.5");
    assert_eq!(data["total_area_unit"], "square_meter");
    assert_eq!(data["available_from"], "2027-01-10");
    assert_eq!(data["title"], "Apartamento de 3 quartos, Setor Bueno");
    assert_eq!(data["missing"], json!([]));
    assert_eq!(data["guarantees"], complete["guarantees"]);
    let (status, stale) = api.send(&ana, "PATCH", &uri, &complete).await;
    assert_eq!((status, &stale["error"]["code"]), (409, &json!("conflict")));

    for (version, price) in [(2, 46_000_000), (3, 44_000_000)] {
        let change = json!({ "version": version, "sale_price_cents": price });
        api.ok(&ana, "PATCH", &uri, change).await;
    }
    let prices = api
        .ok(&ana, "GET", &format!("{uri}/price-changes"), Value::Null)
        .await;
    assert_eq!(prices["meta"]["total"], 4);
    let last = &prices["data"][0];
    assert_eq!(
        json!([
            last["kind"],
            last["from_cents"],
            last["to_cents"],
            last["changed_by"]["name"]
        ]),
        json!(["sale", 46_000_000, 44_000_000, "Ana Inventada"])
    );

    let address = json!({ "zip_code": "74000000", "number": "10", "unit": "101" });
    let matches = "/properties/matches";
    let found = api.ok(&ana, "POST", matches, address.clone()).await;
    assert_eq!(found["data"][0]["reason"], "address");
    let except = with(address, json!({ "except_id": created["data"]["id"] }));
    let found = api.ok(&ana, "POST", matches, except).await;
    assert_eq!(found["data"], json!([]));

    let sold = json!({ "version": 4, "status": "sold" });
    api.ok(&ana, "PUT", &format!("{uri}/status"), sold).await;
    let listed = async |query: &str| {
        let uri = format!("/properties?{query}");
        api.ok(&ana, "GET", &uri, Value::Null).await["meta"]["total"].clone()
    };
    assert_eq!(listed("").await, 0);
    assert_eq!(listed("status=all").await, 1);
    for (query, total) in [
        ("status=all&state=go&city=goiania&district=setor%20bueno", 1),
        ("status=all&state=&city=&district=", 1),
        ("status=all&state=sp", 0),
        ("status=all&text=GOIANIA", 1),
        ("status=all&text=bueno%20goi%C3%A2nia", 1),
        ("status=all&text=anapolis", 0),
        ("status=all&text=74000", 0),
    ] {
        assert_eq!(listed(query).await, total, "{query}");
    }
    assert_eq!(
        listed("status=sold&purpose=rent&text=im-1&sort=price_asc").await,
        1
    );

    let (status, _) = api
        .send(&ana, "DELETE", &format!("{uri}?version=5"), &Value::Null)
        .await;
    assert_eq!(status, 204);
    assert_eq!(api.send(&ana, "GET", &uri, &Value::Null).await.0, 404);
    let removed = api
        .ok(&ana, "GET", "/properties/removed", Value::Null)
        .await;
    assert_eq!(removed["data"][0]["removed_by"]["name"], "Ana Inventada");
    let restoration = format!("{uri}/restoration");
    let restored = api.ok(&ana, "POST", &restoration, Value::Null).await;
    assert_eq!(restored["data"]["status"], "sold");
    assert_eq!(
        api.send(&ana, "POST", &restoration, &Value::Null).await.0,
        404
    );

    let history = api
        .ok(&ana, "GET", &format!("{uri}/history"), Value::Null)
        .await;
    let kinds: Vec<_> = history["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["kind"].as_str().unwrap())
        .collect();
    let expected = [
        "restored",
        "removed",
        "status_changed",
        "price_changed",
        "price_changed",
        "price_changed",
        "price_changed",
        "updated",
        "registered",
    ];
    assert_eq!(kinds, expected);
    assert_eq!(history["data"][2]["to_status"], "sold");
    let places = api.ok(&ana, "GET", "/properties/places", Value::Null).await;
    assert_eq!(
        places["data"],
        json!([{ "state": "GO", "city": "Goiânia", "districts": ["Setor Bueno"] }])
    );
}

#[sqlx::test(migrations = false)]
async fn every_field_comes_back_as_it_was_sent(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(Uuid::now_v7(), "Ana Inventada", &[READ, WRITE, MANAGE]);
    let house = json!({
        "purpose": "sale_and_rent", "category": "penthouse", "state": "GO", "city": "Goiânia",
        "district": "Setor Bueno", "title": "Título inventado", "sale_price_cents": 90_000_000,
        "accepts_financing": true, "accepts_exchange": false, "rent_cents": 250_000,
        "guarantees": ["deposit"], "available_from": "2027-01-10",
        "condominium_fee_cents": 48_000, "property_tax_cents": 120_000,
        "property_tax_period": "yearly", "private_area": "82.5", "total_area": "120.25",
        "bedrooms": 4, "suites": 1, "bathrooms": 3, "parking_spaces": 2, "floor": 12,
        "built_in": 2015, "furnished": false, "condominium_name": "Condomínio Inventado",
        "zip_code": "74000000", "street": "Rua Inventada", "number": "10",
        "complement": "Fundos", "block": "B", "unit": "1201",
        "reference_points": ["Parque", "Escola"], "description": "Texto",
        "private_notes": "Nota",
    });
    let office = json!({
        "purpose": "rent", "category": "office", "state": "SP", "city": "Campinas",
        "district": "Centro", "title": "Outro título", "rent_cents": 310_000,
        "guarantees": ["investment_fund_shares"], "available_from": "2027-02-11",
        "condominium_fee_cents": 51_000, "property_tax_cents": 9_000,
        "property_tax_period": "monthly", "private_area": "41", "total_area": "52.5",
        "bathrooms": 1, "parking_spaces": 5, "rooms": 6, "floors": 2, "floor": 7,
        "built_in": 1998, "furnished": true, "private_bathroom": true,
        "condominium_name": "Outro condomínio", "zip_code": "13000000",
        "street": "Outra rua", "number": "20", "complement": "Frente", "block": "C",
        "unit": "702", "reference_points": ["Praça"], "description": "Outro texto",
        "private_notes": "Outra nota",
    });
    let same = |answer: &Value, sent: &Value| {
        for (field, value) in sent.as_object().unwrap() {
            assert_eq!(&answer["data"][field], value, "{field}");
        }
    };
    let action = json!({ "action_id": Uuid::now_v7() });
    let created = with(house.clone(), action);
    let created = api.ok(&ana, "POST", "/properties", created).await;
    same(&created, &house);
    let uri = uri_of(&created);
    let change = json!({ "version": 1, "accepts_loss": true });
    api.ok(&ana, "PATCH", &uri, with(office.clone(), change))
        .await;
    same(&api.ok(&ana, "GET", &uri, Value::Null).await, &office);
}

#[sqlx::test(migrations = false)]
async fn repeating_the_action_of_a_removed_property_is_404_and_creates_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(Uuid::now_v7(), "Ana Inventada", &[READ, WRITE, MANAGE]);
    let body = required_fields();
    let created = api.ok(&ana, "POST", "/properties", body.clone()).await;
    let removal = format!("{}?version=1", uri_of(&created));
    api.ok(&ana, "DELETE", &removal, Value::Null).await;

    let (status, _) = api.send(&ana, "POST", "/properties", &body).await;

    assert_eq!(status, 404);
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.properties")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 1);
}

#[sqlx::test(migrations = false)]
async fn each_route_is_closed_to_another_account_an_agency_and_who_has_no_permission(pool: PgPool) {
    let api = Api::new(&pool).await;
    let all = [READ, WRITE, MANAGE];
    let workspace_id = Uuid::now_v7();
    let ana = api.person(workspace_id, "Ana Inventada", &all);
    let bia = api.person(Uuid::now_v7(), "Bia Inventada", &all);
    let finance = api.person(workspace_id, "Financeiro", &[]);
    let reader = api.person(workspace_id, "Leitora", &[READ]);
    let agency = actor(Uuid::now_v7(), &all).in_agency(Uuid::now_v7());
    let created = api.ok(&ana, "POST", "/properties", required_fields()).await;
    let uri = uri_of(&created);
    let status = json!({ "version": 1, "status": "reserved" });
    let captor = json!({ "version": 1, "member_id": Uuid::now_v7() });
    let side = json!({ "belongs_to": "agency" });
    let request = format!("{uri}/side-requests/{}", Uuid::now_v7());
    for (method, uri, body, by_bia, is_write) in [
        ("GET", "/properties".into(), Value::Null, 200, false),
        ("POST", "/properties".into(), required_fields(), 201, true),
        ("GET", "/properties/places".into(), Value::Null, 200, false),
        ("POST", "/properties/matches".into(), json!({}), 200, false),
        ("POST", "/properties/searches".into(), json!({}), 200, false),
        ("GET", "/properties/removed".into(), Value::Null, 200, true),
        ("GET", uri.clone(), Value::Null, 404, false),
        ("GET", format!("{uri}/overview"), Value::Null, 404, false),
        ("PATCH", uri.clone(), json!({ "version": 1 }), 404, true),
        ("PUT", format!("{uri}/status"), status, 404, true),
        ("PUT", format!("{uri}/captor"), captor, 404, true),
        // Only an agency has sides.
        (
            "GET",
            "/properties/side-requests".into(),
            Value::Null,
            200,
            false,
        ),
        ("POST", format!("{uri}/side-requests"), side, 403, true),
        ("POST", format!("{request}/accept"), Value::Null, 403, true),
        ("POST", format!("{request}/refuse"), Value::Null, 403, true),
        ("POST", format!("{request}/cancel"), Value::Null, 403, true),
        (
            "GET",
            format!("{uri}/price-changes"),
            Value::Null,
            404,
            false,
        ),
        ("GET", format!("{uri}/history"), Value::Null, 404, false),
        ("DELETE", format!("{uri}?version=1"), Value::Null, 404, true),
        ("POST", format!("{uri}/restoration"), Value::Null, 404, true),
        ("GET", "/properties/nope".into(), Value::Null, 404, false),
    ] {
        let name = format!("{method} {uri}");
        assert_eq!(
            api.send(&bia, method, &uri, &body).await.0,
            by_bia,
            "{name}"
        );
        assert_eq!(
            api.send(&agency, method, &uri, &body).await.0,
            404,
            "{name}"
        );
        if uri != "/properties/nope" {
            assert_eq!(
                api.send(&finance, method, &uri, &body).await.0,
                403,
                "{name}"
            );
        }
        if is_write {
            assert_eq!(
                api.send(&reader, method, &uri, &body).await.0,
                403,
                "{name}"
            );
        }
    }
    let wrong = json!("not a body");
    assert_eq!(
        api.send(&agency, "POST", "/properties", &wrong).await.0,
        404
    );
    let read = api.ok(&reader, "GET", &uri, Value::Null).await;
    assert_eq!(read["data"].get("private_notes"), None);
    assert_eq!(read["data"]["can_manage"], false);
}

#[sqlx::test(migrations = false)]
async fn a_wrong_field_is_refused_on_it(pool: PgPool) {
    let api = Api::new(&pool).await;
    let ana = api.person(Uuid::now_v7(), "Ana Inventada", &[READ, WRITE, MANAGE]);
    for (field, value) in [
        ("purpose", Value::Null),
        ("category", Value::Null),
        ("state", json!("XX")),
        ("city", json!(" ")),
        ("district", json!("")),
        ("title", json!("a".repeat(201))),
        ("rent_cents", json!(1)),
        ("rooms", json!(1)),
        ("sale_price_cents", json!(0)),
        ("private_area", json!("82,5")),
        ("private_area", json!("1e3")),
        ("total_area", json!("1000000001")),
        ("bedrooms", json!(70_000)),
        ("built_in", json!(1499)),
        ("zip_code", json!("123")),
        ("reference_points", json!(["a", "b", "c", "d"])),
        ("private_notes", json!("a".repeat(2_001))),
    ] {
        let body = with(required_fields(), json!({ field: value }));
        let (status, refused) = api.send(&ana, "POST", "/properties", &body).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!(field)));
    }
    for (query, field) in [
        ("sort=price_desc", "purpose"),
        ("price_from=1", "purpose"),
        ("purpose=sale&price_from=2&price_to=1", "price_to"),
        ("bedrooms_from=6", "bedrooms_from"),
        ("city=Goiania", "state"),
        ("state=XX", "state"),
        ("state=GO&city=%00", "city"),
        ("state=GO&city=Goiania&district=%00", "district"),
        ("status=nope", "status"),
        ("per_page=101", "per_page"),
    ] {
        let uri = format!("/properties?{query}");
        let (status, refused) = api.send(&ana, "GET", &uri, &Value::Null).await;
        assert_eq!((status, &refused["error"]["field"]), (422, &json!(field)));
    }
    let created = with(required_fields(), json!({ "bedrooms": 3 }));
    let created = api.ok(&ana, "POST", "/properties", created).await;
    let uri = uri_of(&created);
    let (status, refused) = api.send(&ana, "DELETE", &uri, &Value::Null).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("version"))
    );
    let lot = json!({ "version": 1, "category": "lot" });
    let (status, refused) = api.send(&ana, "PATCH", &uri, &lot).await;
    assert_eq!(status, 422);
    assert_eq!(refused["error"]["field"], "accepts_loss");
    assert_eq!(
        refused["error"]["message"],
        "Ao salvar, estes dados saem: quartos."
    );
    let accepted = with(lot, json!({ "accepts_loss": true }));
    let changed = api.ok(&ana, "PATCH", &uri, accepted).await;
    assert_eq!(changed["data"]["bedrooms"], Value::Null);
}

#[test]
fn the_overview_says_nothing_of_the_owner_the_address_and_the_notes() {
    use crate::application::repositories::traits::StoredProperty;
    use crate::application::usecases::property::ListingDetails;
    use crate::application::usecases::property::get_overview::GetPropertyOverviewResponse;
    use crate::enterprise::entities::Property;
    use crate::enterprise::value_objects::BelongsTo;
    use crate::test_support::flat;

    let hidden = |value: &str| Some(format!("hidden {value}"));
    let mut data = flat();
    data.zip_code = Some("74000000".into());
    data.street = hidden("street");
    data.number = hidden("number");
    data.complement = hidden("complement");
    data.block = hidden("block");
    data.unit = hidden("unit");
    data.reference_points = hidden("point").into_iter().collect();
    data.private_notes = hidden("notes");
    let today = time::macros::date!(2026 - 12 - 25);
    let property = Property::new(Uuid::now_v7(), Uuid::now_v7(), None, flat(), today).unwrap();
    let property = Property::restore(crate::enterprise::entities::PropertyRecord {
        data,
        ..property.record().clone()
    });
    let now = shared_kernel::clock::now();
    let overview = PropertyOverviewResponse::from(GetPropertyOverviewResponse {
        stored: StoredProperty {
            property,
            has_price_history: true,
            is_checked_for_site: None,
            created_at: now,
            updated_at: now,
        },
        listing: ListingDetails {
            belongs_to: BelongsTo::Agency,
            captor: Some("Captadora Inventada".into()),
            following_captor_id: None,
            is_captor: false,
            sees_everything: false,
            can_edit: false,
            can_change_captor: false,
        },
    });
    let answer = serde_json::to_value(overview).unwrap();
    let text = answer.to_string();
    assert!(
        !text.contains("hidden") && !text.contains("74000000"),
        "{text}"
    );
    let mut fields: Vec<_> = answer["data"].as_object().unwrap().keys().collect();
    fields.sort_unstable();
    // A new field is decided here before the team reads it.
    let expected = "accepts_exchange accepts_financing available_from bathrooms bedrooms built_in \
                    category city code condominium_fee_cents condominium_name description district \
                    floor floors furnished guarantees id listing monthly_total_cents parking_spaces \
                    private_area private_bathroom property_tax_cents property_tax_period purpose \
                    rent_cents rooms sale_price_cents state status suites title total_area \
                    total_area_unit";
    assert_eq!(fields, expected.split_whitespace().collect::<Vec<_>>());
    assert_eq!(
        answer["data"]["listing"],
        json!({ "belongs_to": "agency", "captor": { "name": "Captadora Inventada" },
            "following_captor_id": null, "is_captor": false, "sees_everything": false, "can_edit": false, "can_change_captor": false })
    );
}
