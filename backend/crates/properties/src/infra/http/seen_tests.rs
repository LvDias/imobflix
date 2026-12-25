use std::collections::HashMap;

use axum::Extension;
use axum::body::{Body, to_bytes};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::rental::tests::{ASSISTANT, Scene, WHOLE, in_days};
use super::*;
use crate::application::usecases::property::{READ, READ_DOCUMENTS, WRITE};
use crate::enterprise::entities::{Authorization, Document, Photo, RentalFile};
use crate::infra::images::tests::jpg;

const PDF: &[u8] = b"%PDF-1.7 inventado";
const JSON: &str = "application/json";
/// Answers 404 also to who sees the property, because it was not removed.
const RESTORATION: &str = "POST /properties/{id}/restoration";

struct Sent {
    query: String,
    content_type: &'static str,
    body: Vec<u8>,
}

fn sent(query: &str, content_type: &'static str, body: Vec<u8>) -> Sent {
    Sent {
        query: query.into(),
        content_type,
        body,
    }
}

fn with(body: Value) -> Sent {
    sent("", JSON, body.to_string().into())
}

fn only(query: &str) -> Sent {
    sent(query, JSON, vec![])
}

/// A property with everything that has an id of its own, and the routes without the door that hides them from
/// the agencies: with it every answer is 404 and proves nothing.
struct Hidden {
    scene: Scene,
    open: Router,
    ids: HashMap<&'static str, String>,
}

impl Hidden {
    async fn new(pool: &PgPool) -> Self {
        let scene = Scene::new(pool).await;
        let open = routes(&scene.api.context).merge(rental_month::router(&scene.api.context));
        let month = in_days(0)[..7].to_string();
        let mut hidden = Self {
            open,
            ids: HashMap::from([
                ("id", scene.flat.replace("/properties/", "")),
                ("month", month.clone()),
                ("contact_id", scene.rui.to_string()),
            ]),
            scene,
        };
        let version = hidden.scene.version(&hidden.scene.flat).await;
        let address = json!({ "version": version, "zip_code": "74000000", "number": "10" });
        hidden.done("PATCH /properties/{id}", with(address)).await;
        let version = hidden.scene.version(&hidden.scene.flat).await;
        let number = json!({ "version": version, "registry_number": "54321" });
        let route = "PUT /properties/{id}/registry-number";
        hidden.done(route, with(number)).await;
        for (route, id) in [
            ("POST /properties/{id}/photos", "photo_id"),
            ("POST /properties/{id}/documents", "document_id"),
            ("POST /properties/{id}/authorizations", "authorization_id"),
        ] {
            let saved = hidden.done(route, hidden.sample(route)).await;
            hidden.keep(id, &saved);
        }
        let managed = json!({ "ends_on": in_days(20), "management": { "rent_receiver": "broker",
            "fee_cents": null, "fee_percentage": "10.00", "fee_base": "rent", "transfer_day": 5 } });
        let rental = hidden.scene.registered(managed).await;
        hidden.keep("rental_id", &json!({ "data": rental }));
        let route = "POST /properties/{id}/rentals/{rental_id}/files";
        let file = hidden.done(route, hidden.sample(route)).await;
        hidden.keep("file_id", &file);
        let route = "POST /properties/{id}/rentals/{rental_id}/adjustments";
        hidden.done(route, hidden.sample(route)).await;
        let route = "PUT /properties/{id}/rentals/{rental_id}/month-control";
        let control =
            json!({ "rental_version": 2, "first_month": month, "charged_month": "current" });
        hidden.done(route, with(control)).await;
        let route = "POST /properties/{id}/rentals/{rental_id}/months/{month}/records";
        let record = json!({ "action_id": Uuid::now_v7(), "rental_version": 3, "month_version": 0,
            "record": { "kind": "receipt", "on": in_days(0), "amount_cents": 1000 } });
        hidden.done(route, with(record)).await;
        for (id, sql) in [
            (
                "adjustment_id",
                "SELECT id::text FROM properties.rental_adjustments",
            ),
            (
                "record_id",
                "SELECT id::text FROM properties.rental_month_records",
            ),
        ] {
            let found = sqlx::query_scalar(sql).fetch_one(pool).await.unwrap();
            hidden.ids.insert(id, found);
        }
        hidden
    }

    fn keep(&mut self, id: &'static str, saved: &Value) {
        let value = saved["data"]["id"].as_str().unwrap().to_string();
        self.ids.insert(id, value);
    }

    fn id(&self, name: &str) -> &str {
        let id = self.ids.get(name);
        id.unwrap_or_else(|| panic!("no id of {name}: register one in Hidden::new"))
    }

    /// As its owner in an individual account, before it is of an agency.
    async fn done(&self, route: &str, sent: Sent) -> Value {
        let (status, answer) = self.answer(&self.scene.owner, route, sent, None).await;
        assert!((200..300).contains(&status), "{route} {status} {answer}");
        answer
    }

    async fn answer(
        &self,
        who: &Actor,
        route: &str,
        sent: Sent,
        another_property: Option<Uuid>,
    ) -> (u16, Value) {
        let (method, path) = route.split_once(' ').unwrap();
        let part = |part: &str| match part.strip_prefix('{') {
            Some(name) => match (name.trim_end_matches('}'), another_property) {
                ("id", Some(another)) => another.to_string(),
                (name, _) => self.id(name).to_string(),
            },
            None => part.to_string(),
        };
        let uri = path.split('/').map(part).collect::<Vec<_>>().join("/");
        let request = Request::builder()
            .method(method)
            .uri(format!("{uri}{}", sent.query))
            .header("content-type", sent.content_type)
            .header("x-file-name", "inventado.pdf")
            .body(Body::from(sent.body))
            .unwrap();
        let router = self.open.clone().layer(Extension(who.clone()));
        let response = router.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    /// The same for the routes of the lists.
    fn sample_of_list(route: &str) -> Sent {
        match route {
            "POST /properties/matches" => with(json!({ "zip_code": "74000000", "number": "10" })),
            "POST /properties/matches/registry-number" => {
                with(json!({ "registry_number": "54321" }))
            }
            route if route.starts_with("GET ") => only(""),
            _ => panic!("say in Hidden::sample_of_list what {route} takes"),
        }
    }

    /// What a page sends in each route. It is well formed, so that only the property may refuse it.
    fn sample(&self, route: &str) -> Sent {
        let scene = &self.scene;
        let key = Uuid::now_v7();
        let versions = json!({ "rental_version": 1, "month_version": 0 });
        let month = |fields: Value| {
            let mut body = json!({ "action_id": key });
            for part in [&versions, &fields] {
                body.as_object_mut()
                    .unwrap()
                    .extend(part.as_object().unwrap().clone());
            }
            with(body)
        };
        let authorization = json!({ "purpose": "rent", "signer_ids": [scene.rui],
            "given_to": "Pessoa Inventada", "is_exclusive": false,
            "starts_on": in_days(-10), "ends_on": in_days(10) });
        let Some((method, path)) = route.split_once(" /properties/{id}") else {
            panic!("{route} is not of a property");
        };
        match (method, path) {
            ("GET", _)
            | ("POST", "/restoration" | "/registry-number/reveals")
            | ("POST", "/documents/{document_id}/reveals")
            | ("POST", "/authorizations/{authorization_id}/file/reveals")
            | ("POST", "/rentals/{rental_id}/files/{file_id}/reveals")
            | ("POST", "/photos/{photo_id}/preparation")
            | ("DELETE", "/photos/{photo_id}" | "/documents/{document_id}")
            | ("DELETE", "/rentals/{rental_id}/files/{file_id}") => only(""),
            ("DELETE", "" | "/rentals/{rental_id}" | "/rentals/{rental_id}/ending")
            | ("DELETE", "/rentals/{rental_id}/adjustments/{adjustment_id}")
            | ("POST", "/rentals/{rental_id}/renewal-dismissal") => only("?version=1"),
            ("DELETE", "/rentals/{rental_id}/months/{month}/dismissal")
            | ("DELETE", "/rentals/{rental_id}/months/{month}/records/{record_id}") => {
                only("?rental_version=1&month_version=0")
            }
            ("PATCH", "") => with(json!({ "version": 1 })),
            ("PUT", "/status") => with(json!({ "version": 1, "status": "reserved" })),
            ("PUT", "/owners") => with(json!({ "version": 1, "contact_ids": [scene.rui] })),
            ("PUT", "/registry-number") => {
                with(json!({ "version": 1, "registry_number": "54321" }))
            }
            ("POST", "/photos") => sent(
                &format!("?action_id={key}&batch_id={key}&place=1"),
                JSON,
                jpg(10, 10),
            ),
            ("PUT", "/photos/order") => {
                with(json!({ "version": 1, "photo_ids": [self.id("photo_id")] }))
            }
            ("PATCH", "/photos/{photo_id}") => with(json!({ "caption": "Sala" })),
            ("POST", "/documents") => sent("?kind=other", JSON, PDF.into()),
            ("POST", "/authorizations") => {
                let mut form = format!(
                    "--limit\r\ncontent-disposition: form-data; name=\"terms\"\r\n\r\n{authorization}\r\n\
                     --limit\r\ncontent-disposition: form-data; name=\"file\"; filename=\"a.pdf\"\r\n\r\n"
                )
                .into_bytes();
                form.extend(PDF);
                form.extend(b"\r\n--limit--\r\n");
                let kind = "multipart/form-data; boundary=limit";
                sent(&format!("?action_id={key}"), kind, form)
            }
            ("PUT", "/authorizations/{authorization_id}") => {
                with(json!({ "version": 1, "terms": authorization }))
            }
            ("POST", "/authorizations/{authorization_id}/file") => {
                sent("?version=1&replaces_file=true", JSON, PDF.into())
            }
            ("POST", "/authorizations/{authorization_id}/ending") => {
                with(json!({ "version": 1, "last_day": in_days(0) }))
            }
            ("POST", "/rentals") => {
                let body = json!({ "property_version": 1, "terms": scene.terms(json!({})) });
                let body = body.to_string().into_bytes();
                sent(&format!("?action_id={key}"), JSON, body)
            }
            ("PUT", "/rentals/{rental_id}") => {
                with(json!({ "version": 1, "terms": scene.terms(json!({})) }))
            }
            ("POST", "/rentals/{rental_id}/adjustments") => with(
                json!({ "version": 1, "percentage": "5.00", "starts_on": in_days(0),
                "from_rent_cents": 250_000, "confirms_early_adjustment": true }),
            ),
            ("PUT", "/rentals/{rental_id}/end") => {
                with(json!({ "version": 1, "ends_on": in_days(400) }))
            }
            ("POST", "/rentals/{rental_id}/ending") => {
                with(json!({ "version": 1, "ended_on": in_days(0) }))
            }
            ("POST", "/rentals/{rental_id}/penalty-previews") => {
                with(json!({ "ended_on": in_days(0), "agreed_penalty_cents": 1000 }))
            }
            ("POST", "/rentals/{rental_id}/files") => sent("?kind=contract", JSON, PDF.into()),
            ("PUT", "/rentals/{rental_id}/month-control") => with(json!({ "rental_version": 1,
                "first_month": self.id("month"), "charged_month": "current" })),
            ("POST", "/rentals/{rental_id}/months/{month}/records") => month(
                json!({ "record": { "kind": "receipt", "on": in_days(0), "amount_cents": 1 } }),
            ),
            ("PUT", "/rentals/{rental_id}/months/{month}/amounts")
            | ("POST", "/rentals/{rental_id}/months/{month}/contract-amounts") => {
                month(json!({ "rent_cents": 250_000, "fee_cents": 0 }))
            }
            ("POST", "/rentals/{rental_id}/months/{month}/dismissal") => with(versions),
            _ => panic!("say in Hidden::sample what {route} takes"),
        }
    }

    async fn belongs(&self, belongs_to: &str, captor: Uuid) {
        let moved = "UPDATE properties.properties SET belongs_to = $1, captor_member_id = $2, \
                     status = 'available'";
        let moved = sqlx::query(moved).bind(belongs_to).bind(captor);
        moved.execute(&self.scene.api.pool).await.unwrap();
    }

    /// Its broker leaves the agency: the property goes too, or waits for a customer held by a deal.
    async fn leaves(&self, captor: Uuid, has_gone: bool) {
        self.belongs("captor", captor).await;
        let leaving = "UPDATE properties.properties SET leaving_since = now(), \
                       transferred_at = CASE WHEN $1 THEN now() END";
        let leaving = sqlx::query(leaving).bind(has_gone);
        leaving.execute(&self.scene.api.pool).await.unwrap();
    }

    /// As one of the members of the account, whose name the answers have.
    async fn member(&self) -> Uuid {
        let context = &self.scene.api.context;
        let members = context.members.list_active(self.scene.owner.workspace_id());
        members.await.unwrap()[0].id
    }

    fn person(&self, permissions: &[&str], member_id: Uuid) -> Actor {
        let account = self.scene.owner.workspace_id();
        self.scene
            .api
            .person(account, permissions)
            .in_agency(member_id)
    }

    /// Everything recorded, also in the audit and in the storage.
    async fn trace(&self) -> (i64, String) {
        let rows = [
            "properties",
            "owners",
            "photos",
            "documents",
            "authorizations",
            "authorization_events",
            "rentals",
            "rental_adjustments",
            "rental_events",
            "rental_files",
            "rental_months",
            "rental_month_records",
            "history",
        ]
        .map(|table| {
            format!("(SELECT string_agg(t::text, ' ' ORDER BY t::text) FROM properties.{table} t)")
        })
        .join(", ");
        let trace =
            format!("SELECT (SELECT count(*) FROM kernel.outbox), concat_ws(' | ', {rows})");
        let trace = sqlx::query_as(sqlx::AssertSqlSafe(trace));
        let (events, mut rows): (i64, String) =
            trace.fetch_one(&self.scene.api.pool).await.unwrap();
        let account = self.scene.owner.workspace_id();
        for folder in [
            Photo::FOLDER,
            Document::FOLDER,
            Authorization::FOLDER,
            RentalFile::FOLDER,
        ] {
            let files = self.scene.api.storage.list(account, folder);
            let mut files = files.await.unwrap();
            assert!(!files.is_empty(), "{folder}");
            files.sort_unstable();
            rows.push_str(&files.join(" "));
        }
        (events, rows)
    }
}

/// From the contract, so that a new route enters by itself, but not one that is served and was left out of
/// `ApiDoc`. The ones that erase come last, the deepest first.
fn routes_of(is_theirs: impl Fn(&str) -> bool) -> Vec<String> {
    let doc = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let mut routes = Vec::new();
    for (path, operations) in doc["paths"].as_object().unwrap() {
        for method in operations.as_object().unwrap().keys() {
            if is_theirs(path) {
                routes.push(format!("{} {path}", method.to_uppercase()));
            }
        }
    }
    routes.sort_by_key(|route| {
        let erases = route.starts_with("DELETE");
        (erases, erases.then(|| usize::MAX - route.len()))
    });
    routes
}

/// They stay closed to the agencies, and still read only by the account.
const MONTHS: [&str; 3] = [
    "/properties/rental-months",
    "/properties/rental-months/summary",
    "/properties/rental-month-notices",
];
const REMOVED: &str = "/properties/removed";
/// Whole, without pages.
const WITHOUT_TOTAL: [&str; 4] = [
    "GET /properties/captors",
    "GET /properties/places",
    "POST /properties/matches",
    "POST /properties/matches/registry-number",
];

const BROKER: [&str; 4] = [READ, WRITE, READ_DOCUMENTS, "customer:read"];

#[sqlx::test(migrations = false)]
async fn every_route_of_a_hidden_property_answers_as_if_it_did_not_exist(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    let captor = Uuid::now_v7();
    let colleague = hidden.person(&BROKER, Uuid::now_v7());
    let assistant = hidden.person(&ASSISTANT, Uuid::now_v7());
    let routes = routes_of(|path| path.starts_with("/properties/{id}"));
    assert!(routes.len() > 50, "{}", routes.len());
    for belongs_to in ["captor", "agency"] {
        hidden.belongs(belongs_to, captor).await;
        let before = hidden.trace().await;
        for route in &routes {
            let is_overview = route == "GET /properties/{id}/overview";
            for (role, who) in [("broker", &colleague), ("assistant", &assistant)] {
                let answer = hidden.answer(who, route, hidden.sample(route), None).await;
                if is_overview && belongs_to == "agency" {
                    assert_eq!(answer.0, 200, "{role} {}", answer.1);
                    continue;
                }
                let nowhere = Some(Uuid::now_v7());
                let unknown = hidden.answer(who, route, hidden.sample(route), nowhere);
                assert_eq!(answer, unknown.await, "{role} {belongs_to} {route}");
                // The assistant has no documents: refused before any property is read.
                let is_refused = answer.0 == 404 || (role == "assistant" && answer.0 == 403);
                assert!(is_refused, "{role} {route} {answer:?}");
            }
        }
        assert_eq!(hidden.trace().await, before, "{belongs_to}");
    }

    // The ids above are real: who captures it is answered about each one.
    let captor = hidden.person(&BROKER, captor);
    for route in routes.iter().filter(|route| *route != RESTORATION) {
        let answer = hidden.answer(&captor, route, hidden.sample(route), None);
        let (status, answer) = answer.await;
        assert!(status != 404 && status < 500, "{route} {status} {answer}");
    }
}

#[sqlx::test(migrations = false)]
async fn every_list_leaves_out_what_the_reader_does_not_see(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    let captor = hidden.member().await;
    let owner = hidden.person(&WHOLE, Uuid::now_v7());
    let colleague = hidden.person(&BROKER, Uuid::now_v7());
    let of_captor = hidden.person(&BROKER, captor);
    // The removed ones have the next test.
    let routes = routes_of(|path| {
        let has_own_test = MONTHS.contains(&path) || path == REMOVED;
        path.starts_with("/properties") && !path.contains("{id}") && !has_own_test
    });
    for belongs_to in ["captor", "agency"] {
        hidden.belongs(belongs_to, captor).await;
        for route in routes.iter().filter(|route| *route != "POST /properties") {
            let of_the_team = [
                "GET /properties",
                "GET /properties/captors",
                "GET /properties/places",
            ];
            let is_seen = belongs_to == "agency" && of_the_team.contains(&route.as_str());
            for (who, expected) in [
                (&owner, 1),
                (&of_captor, 1),
                (&colleague, usize::from(is_seen)),
            ] {
                let (status, answer) = hidden
                    .answer(who, route, Hidden::sample_of_list(route), None)
                    .await;
                assert_eq!(status, 200, "{route} {answer}");
                let found = answer["data"].as_array().unwrap().len();
                assert_eq!(found, expected, "{belongs_to} {route} {answer}");
                let total = answer["meta"]["total"].as_u64();
                let has_total = !WITHOUT_TOTAL.contains(&route.as_str());
                let expected = has_total.then_some(expected as u64);
                assert_eq!(total, expected, "{belongs_to} {route}");
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_removed_property_is_listed_and_restored_only_by_who_may_remove_it(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    let captor = Uuid::now_v7();
    let people = [
        ("owner", hidden.person(&WHOLE, Uuid::now_v7())),
        ("captor", hidden.person(&BROKER, captor)),
        ("colleague", hidden.person(&BROKER, Uuid::now_v7())),
        ("assistant", hidden.person(&ASSISTANT, Uuid::now_v7())),
    ];
    for (belongs_to, allowed) in [
        ("captor", &["captor"][..]),
        ("agency", &["owner", "captor"][..]),
    ] {
        hidden.belongs(belongs_to, captor).await;
        for (role, person) in &people {
            // Each one finds it removed, also after the one before restored it.
            sqlx::query(
                "UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = $1",
            )
            .bind(captor)
            .execute(&pool)
            .await
            .unwrap();
            let is_allowed = allowed.contains(role);
            let listed = hidden.answer(person, "GET /properties/removed", only(""), None);
            let (status, listed) = listed.await;
            assert_eq!(status, 200, "{role} {listed}");
            let found = listed["data"].as_array().unwrap().len();
            assert_eq!(found, usize::from(is_allowed), "{belongs_to} {role}");
            assert_eq!(listed["meta"]["total"], found, "{belongs_to} {role}");

            let before = hidden.trace().await;
            let restored = hidden.answer(person, RESTORATION, only(""), None).await;
            if is_allowed {
                assert_eq!(restored.0, 200, "{belongs_to} {role} {}", restored.1);
                continue;
            }
            assert_eq!(restored.0, 404, "{belongs_to} {role} {}", restored.1);
            let nowhere = Some(Uuid::now_v7());
            let unknown = hidden.answer(person, RESTORATION, only(""), nowhere).await;
            assert_eq!(restored, unknown, "{belongs_to} {role}");
            assert_eq!(hidden.trace().await, before, "{belongs_to} {role}");
        }
    }
}

/// The situation of the authorization is closed to who sees the overview, so its filter finds nothing.
#[sqlx::test(migrations = false)]
async fn the_filter_by_authorization_tells_the_team_nothing(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    let captor = Uuid::now_v7();
    hidden.belongs("agency", captor).await;
    let knows = [
        hidden.person(&WHOLE, Uuid::now_v7()),
        hidden.person(&BROKER, captor),
    ];
    let does_not = [
        hidden.person(&BROKER, Uuid::now_v7()),
        hidden.person(&ASSISTANT, Uuid::now_v7()),
    ];
    let found = async |who: &Actor, filter: &str| {
        let sent = only(&format!("?authorization={filter}"));
        let (status, listed) = hidden.answer(who, "GET /properties", sent, None).await;
        assert_eq!(status, 200, "{listed}");
        let rows = listed["data"].as_array().unwrap().len();
        assert_eq!(listed["meta"]["total"], rows, "{filter}");
        rows
    };
    // It ends in 10 days, and then never existed.
    for expected in [
        [("in_force", 1), ("expiring", 1), ("missing", 0)],
        [("in_force", 0), ("expiring", 0), ("missing", 1)],
    ] {
        for (filter, expected) in expected {
            for who in &knows {
                assert_eq!(found(who, filter).await, expected, "{filter}");
            }
            for who in &does_not {
                assert_eq!(found(who, filter).await, 0, "{filter}");
            }
        }
        sqlx::query("UPDATE properties.authorizations SET starts_on = starts_on + 400, ends_on = ends_on + 400")
            .execute(&pool)
            .await
            .unwrap();
    }
}

const EMPTIED: &str = "UPDATE properties.properties SET anonymized_at = now(), status = 'off_market', \
     title_is_manual = false, registry_number = NULL, registry_number_hash = NULL";

#[sqlx::test(migrations = false)]
async fn an_emptied_property_leaves_the_list_and_the_overview_of_the_team(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    let captor = Uuid::now_v7();
    hidden.belongs("agency", captor).await;
    let captor = hidden.person(&BROKER, captor);
    let team = [
        hidden.person(&BROKER, Uuid::now_v7()),
        hidden.person(&ASSISTANT, Uuid::now_v7()),
    ];
    let overview = "GET /properties/{id}/overview";
    let total = async |who: &Actor, query: &str| {
        let listed = hidden
            .answer(who, "GET /properties", only(query), None)
            .await;
        listed.1["meta"]["total"].as_u64().unwrap()
    };
    for (is_emptied, status, expected) in [(false, 200, 1), (true, 404, 0)] {
        if is_emptied {
            sqlx::query(EMPTIED).execute(&pool).await.unwrap();
        }
        for who in &team {
            let read = hidden.answer(who, overview, only(""), None).await;
            assert_eq!(read.0, status, "{}", read.1);
            for query in ["?status=all", "?status=all&without_anonymized=true"] {
                assert_eq!(total(who, query).await, expected, "{query}");
            }
        }
        let read = hidden.answer(&captor, overview, only(""), None).await;
        assert_eq!((read.0, total(&captor, "?status=all").await), (200, 1));
    }
}

/// Whether a field anywhere says that the person can do something.
fn promises(answer: &Value) -> bool {
    match answer {
        Value::Object(fields) => fields.iter().any(|(name, value)| {
            (name.starts_with("can_") && *value == json!(true)) || promises(value)
        }),
        Value::Array(rows) => rows.iter().any(promises),
        _ => false,
    }
}

#[sqlx::test(migrations = false)]
async fn with_their_key_an_agency_reaches_only_the_written_routes(pool: PgPool) {
    let mut hidden = Hidden::new(&pool).await;
    let captor = Uuid::now_v7();
    hidden.belongs("captor", captor).await;
    let people = [
        hidden.person(&WHOLE, Uuid::now_v7()),
        hidden.person(&BROKER, captor),
    ];
    let routes = routes_of(|path| path.starts_with("/properties"));
    let is_open = |route: &str| {
        let route = route.split_once(' ').unwrap();
        OPEN_TO_AGENCIES.contains(&route)
    };
    let opened = routes.iter().filter(|route| is_open(route)).count();
    assert_eq!(opened, OPEN_TO_AGENCIES.len(), "a written route is gone");
    for agency_properties_enabled in [false, true] {
        let context = PropertiesContext {
            agency_properties_enabled,
            ..hidden.scene.api.context.clone()
        };
        hidden.open = crate::router(&context).merge(crate::rental_months_router(&context));
        let before = hidden.trace().await;
        for route in &routes {
            let is_open = agency_properties_enabled && is_open(route);
            for person in &people {
                let sample = match (is_open, route.contains("/{id}")) {
                    (true, false) => Hidden::sample_of_list(route),
                    (true, true) => hidden.sample(route),
                    // The door closes before the body is read.
                    (false, _) => only(""),
                };
                let (status, answer) = hidden.answer(person, route, sample, None).await;
                let expected = if is_open { 200 } else { 404 };
                assert_eq!(status, expected, "{route} {answer}");
                // No button for what the closed routes would refuse.
                assert!(!promises(&answer), "{route} {answer}");
            }
        }
        // The four that reveal something are audited, once for each person, and nothing else is recorded.
        let revealed = if agency_properties_enabled { 8 } else { 0 };
        assert_eq!(hidden.trace().await, (before.0 + revealed, before.1));
    }
}

/// Rui owns it, rents it out and signed, and is the customer of another broker.
#[sqlx::test(migrations = false)]
async fn who_captures_reads_the_people_of_others_by_name_and_never_by_id(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    let captor = Uuid::now_v7();
    hidden.belongs("agency", captor).await;
    let captor = hidden.person(&BROKER, captor);
    let (rui, lia) = (hidden.scene.rui, hidden.scene.lia);
    let read = async |route: &str| {
        let (status, answer) = hidden.answer(&captor, route, only(""), None).await;
        assert_eq!(status, 200, "{route} {answer}");
        answer["data"].clone()
    };
    for is_seen in [true, false] {
        let reference = (!is_seen).then(|| hidden.scene.api.owners.hide(rui));
        let owners = read("GET /properties/{id}/owners").await;
        let authorizations = read("GET /properties/{id}/authorizations").await;
        let rentals = read("GET /properties/{id}/rentals").await;
        let whatsapp = "+5562900000001";
        let mut owner = json!({ "contact_id": is_seen.then_some(rui), "name": "Rui Inventado",
            "whatsapp": whatsapp, "is_removed": false });
        if let Some(reference) = reference {
            owner["reference"] = json!(reference);
        }
        assert_eq!(owners["owners"], json!([owner]));
        // Beside a customer of the captor these stay as they were.
        let mut person = owner.clone();
        if is_seen {
            person.as_object_mut().unwrap().remove("whatsapp");
        }
        assert_eq!(authorizations[0]["signers"], json!([person]));
        assert_eq!(rentals[0]["landlords"], json!([person]));
        let tenant = json!({ "contact_id": lia, "name": "Lia Vizinha", "is_removed": false });
        assert_eq!(rentals[0]["tenants"], json!([tenant]));
        for answer in [&owners, &authorizations, &rentals] {
            let has_id = answer.to_string().contains(&rui.to_string());
            assert_eq!(has_id, is_seen, "{answer}");
        }
    }
    for list in ["of-owner", "rentals-of"] {
        let of = async |id: Uuid| {
            let route = format!("GET /properties/{list}/{id}");
            hidden.answer(&captor, &route, only(""), None).await
        };
        let hidden_one = of(rui).await;
        assert_eq!(hidden_one.0, 404, "{}", hidden_one.1);
        assert_eq!(hidden_one, of(Uuid::now_v7()).await, "{list}");
    }
}

/// Every answer that the captor reads is the same before and after another broker has the same property.
#[sqlx::test(migrations = false)]
async fn a_repeated_property_is_told_only_to_who_manages_the_agency(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    let captor = hidden.member().await;
    let twin = hidden.scene.property("rent", &[]).await;
    let number = twin.replace("/properties/", "");
    hidden.belongs("agency", captor).await;
    let of_another = "UPDATE properties.properties SET belongs_to = 'captor', captor_member_id = $1, \
                      zip_code = $2, street_number = '10' WHERE id = $1::uuid";
    let twin = async |zip_code: &str| {
        let changed = sqlx::query(of_another).bind(number.parse::<Uuid>().unwrap());
        changed.bind(zip_code).execute(&pool).await.unwrap();
    };
    let captor = hidden.person(&BROKER, captor);
    let manager = hidden.person(&WHOLE, Uuid::now_v7());
    let read = async |who: &Actor| {
        let mut answers = Vec::new();
        for (route, query) in [
            ("GET /properties", ""),
            ("GET /properties", "?may_be_repeated=true"),
            ("GET /properties/{id}", ""),
            ("GET /properties/{id}/overview", ""),
        ] {
            let (status, answer) = hidden.answer(who, route, only(query), None).await;
            assert_eq!(status, 200, "{route} {answer}");
            answers.push(answer);
        }
        answers
    };
    twin("75000000").await;
    let (alone, managed_alone) = (read(&captor).await, read(&manager).await);
    twin("74000000").await;
    let (repeated, managed) = (read(&captor).await, read(&manager).await);
    assert_eq!(alone, repeated);
    assert!(
        !alone
            .iter()
            .any(|answer| answer.to_string().contains("repeated"))
    );

    assert_eq!(managed_alone[1]["meta"]["total"], 0);
    assert_eq!(managed_alone[2]["data"]["may_be_repeated_of"], json!([]));
    assert_eq!(managed[1]["meta"]["total"], 2);
    assert_eq!(managed[2]["data"]["may_be_repeated_of"][0]["id"], number);
    // Once it left, the notice would say what the broker took.
    let left = async |zip_code: &str| {
        let undone = "UPDATE properties.properties SET leaving_since = NULL, transferred_at = NULL";
        sqlx::query(undone).execute(&pool).await.unwrap();
        twin(zip_code).await;
        let left = "UPDATE properties.properties SET leaving_since = now(), transferred_at = now() \
                    WHERE belongs_to = 'captor'";
        sqlx::query(left).execute(&pool).await.unwrap();
    };
    left("75000000").await;
    let elsewhere = read(&manager).await;
    left("74000000").await;
    assert_eq!(read(&manager).await, elsewhere);
    assert_eq!(elsewhere[0]["meta"]["total"], 1);

    for (answers, expected) in [(&managed_alone, false), (&managed, true)] {
        for line in answers[0]["data"].as_array().unwrap() {
            assert_eq!(line["may_be_repeated"], expected);
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_deal_says_of_the_owners_only_to_who_sees_the_whole_property(pool: PgPool) {
    use crate::infra::database::deal_copy;
    let hidden = Hidden::new(&pool).await;
    let id: Uuid = hidden.id("id").parse().unwrap();
    let owners = async |who: &Actor| deal_copy(&pool, who, id).await.unwrap().unwrap().owner_ids;
    let rui = Some(vec![hidden.scene.rui]);
    assert_eq!(owners(&hidden.scene.owner).await, rui);
    let captor = Uuid::now_v7();
    hidden.belongs("agency", captor).await;
    for (who, expected) in [
        (hidden.person(&BROKER, captor), &rui),
        (hidden.person(&WHOLE, Uuid::now_v7()), &rui),
        (hidden.person(&BROKER, Uuid::now_v7()), &None),
        (hidden.person(&ASSISTANT, Uuid::now_v7()), &None),
    ] {
        assert_eq!(&owners(&who).await, expected);
    }
}

#[sqlx::test(migrations = false)]
async fn a_rental_is_not_offered_in_an_agency_while_none_can_be_registered(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    let free = hidden.scene.property("rent", &[hidden.scene.rui]).await;
    let free: Uuid = free.replace("/properties/", "").parse().unwrap();
    let offered = async |who: &Actor| {
        let route = "GET /properties/{id}/rentals";
        let (status, answer) = hidden.answer(who, route, only(""), Some(free)).await;
        assert_eq!((status, &answer["data"]), (200, &json!([])), "{answer}");
        answer["can_register"].clone()
    };
    assert_eq!(offered(&hidden.scene.owner).await, true);
    let captor = Uuid::now_v7();
    hidden.belongs("agency", captor).await;
    for who in [
        hidden.person(&BROKER, captor),
        hidden.person(&WHOLE, Uuid::now_v7()),
    ] {
        assert_eq!(offered(&who).await, false);
    }
}

#[sqlx::test(migrations = false)]
async fn a_property_that_left_with_its_broker_does_not_exist_for_anybody(pool: PgPool) {
    use crate::infra::database::{deal_copy, hold_property, hold_property_owners};
    let hidden = Hidden::new(&pool).await;
    let id: Uuid = hidden.id("id").parse().unwrap();
    let captor = hidden.member().await;
    let owner = hidden.person(&WHOLE, Uuid::now_v7());
    let who_left = hidden.person(&BROKER, captor);
    hidden.leaves(captor, true).await;
    let before = hidden.trace().await;
    for (role, who) in [("owner", &owner), ("who left", &who_left)] {
        for route in routes_of(|path| path.starts_with("/properties/{id}")) {
            let answer = hidden
                .answer(who, &route, hidden.sample(&route), None)
                .await;
            let nowhere = Some(Uuid::now_v7());
            let unknown = hidden.answer(who, &route, hidden.sample(&route), nowhere);
            assert_eq!(answer, unknown.await, "{role} {route}");
            assert_eq!(answer.0, 404, "{role} {route} {}", answer.1);
        }
        let lists = routes_of(|path| {
            path.starts_with("/properties") && !path.contains("{id}") && !MONTHS.contains(&path)
        });
        for route in lists.iter().filter(|route| *route != "POST /properties") {
            let sent = Hidden::sample_of_list(route);
            let (status, answer) = hidden.answer(who, route, sent, None).await;
            assert_eq!(
                (status, &answer["data"]),
                (200, &json!([])),
                "{role} {route}"
            );
        }
    }
    let months = "GET /properties/rental-months";
    let (status, answer) = hidden.answer(&owner, months, only(""), None).await;
    assert_eq!((status, &answer["meta"]["total"]), (200, &json!(0)));
    assert_eq!(hidden.trace().await, before);

    // Neither in a deal, whose closing then keeps no owner.
    assert!(deal_copy(&pool, &owner, id).await.unwrap().is_none());
    let mut tx = pool.begin().await.unwrap();
    let account = owner.workspace_id();
    let version: i64 = sqlx::query_scalar("SELECT version FROM properties.properties")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    let held = hold_property(&mut tx, account, id, version).await;
    assert_eq!(held.unwrap_err().status(), 409);
    let owners = hold_property_owners(&mut tx, account, id).await.unwrap();
    assert!(owners.is_empty());
    tx.rollback().await.unwrap();

    // The data is still here: only who takes the customer out of the agency is not stopped by it.
    let mut conn = pool.acquire().await.unwrap();
    let rui = hidden.scene.rui;
    assert!(!crate::owns_any(&mut conn, account, rui).await.unwrap());
    assert!(crate::is_named(&mut conn, account, rui).await.unwrap());
    let owned = crate::list_owned(&mut conn, account, rui).await.unwrap();
    assert_eq!(owned.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_property_that_waits_to_leave_is_read_by_who_manages_and_written_by_nobody(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    // The versions that the samples send, so that no write is refused only for being late.
    for table in ["properties", "authorizations", "rentals"] {
        let first = format!("UPDATE properties.{table} SET version = 1");
        let first = sqlx::query(sqlx::AssertSqlSafe(first));
        first.execute(&pool).await.unwrap();
    }
    let captor = Uuid::now_v7();
    let owner = hidden.person(&WHOLE, Uuid::now_v7());
    let who_left = hidden.person(&BROKER, captor);
    let colleague = hidden.person(&BROKER, Uuid::now_v7());
    let is_read = |route: &str| {
        route.starts_with("GET ")
            || route.ends_with("/reveals")
            || route.ends_with("/penalty-previews")
    };
    let (reads, writes): (Vec<_>, Vec<_>) = routes_of(|path| path.starts_with("/properties/{id}"))
        .into_iter()
        .partition(|route| is_read(route));
    hidden.leaves(captor, false).await;
    let before = hidden.trace().await;
    for route in &writes {
        let (status, answer) = hidden
            .answer(&owner, route, hidden.sample(route), None)
            .await;
        assert!(status < 500, "{route} {answer}");
        assert_eq!(hidden.trace().await, before, "{route} {status} {answer}");
    }
    for who in [&who_left, &colleague] {
        for route in reads.iter().chain(&writes) {
            let answer = hidden.answer(who, route, hidden.sample(route), None).await;
            assert_eq!(answer.0, 404, "{route} {}", answer.1);
        }
    }
    assert_eq!(hidden.trace().await, before);
    for route in &reads {
        let (status, answer) = hidden
            .answer(&owner, route, hidden.sample(route), None)
            .await;
        assert!(status != 404 && status < 500, "{route} {status} {answer}");
    }

    // The same writes are accepted while its broker stays, each one by another of the locks.
    sqlx::query("UPDATE properties.properties SET leaving_since = NULL")
        .execute(&pool)
        .await
        .unwrap();
    for route in [
        "POST /properties/{id}/documents",
        "POST /properties/{id}/rentals/{rental_id}/files",
        "PATCH /properties/{id}/photos/{photo_id}",
        "PUT /properties/{id}/rentals/{rental_id}/end",
    ] {
        hidden.belongs("captor", captor).await;
        let before = hidden.trace().await;
        let (status, answer) = hidden
            .answer(&owner, route, hidden.sample(route), None)
            .await;
        assert!((200..300).contains(&status), "{route} {status} {answer}");
        assert_ne!(hidden.trace().await, before, "{route}");
    }
}

/// The routine has no broker to ask: a photo sent before the departure still goes with the property.
#[sqlx::test(migrations = false)]
async fn a_photo_is_finished_also_in_a_property_that_left(pool: PgPool) {
    use crate::application::usecases::photo::prepare::PreparePhotoUseCase;
    use crate::infra::database::PostgresPhotoRepository;
    let hidden = Hidden::new(&pool).await;
    hidden.leaves(Uuid::now_v7(), true).await;
    let context = &hidden.scene.api.context;
    let photos = PostgresPhotoRepository::new(pool.clone(), context.photo_space.clone());
    let prepare = PreparePhotoUseCase::new(
        std::sync::Arc::new(photos),
        context.storage.clone(),
        std::sync::Arc::new(crate::infra::images::WebpPreparer),
    );
    assert!(prepare.handle().await.unwrap());
    let status: String = sqlx::query_scalar("SELECT status FROM properties.photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "ready");
}
