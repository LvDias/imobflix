use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use axum::Extension;
use axum::body::{Body, to_bytes};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use shared_kernel::{Storage, UseCaseError};

use super::rental::tests::{ASSISTANT, Scene, WHOLE, in_days};
use super::*;
use crate::application::ports::Member;
use crate::application::usecases::property::{READ, READ_DOCUMENTS, WRITE};
use crate::enterprise::entities::{Authorization, Document, Photo, RentalFile};
use crate::infra::images::tests::jpg;

const PDF: &[u8] = b"%PDF-1.7 inventado";
const JSON: &str = "application/json";
/// Answers 404 also to who sees the property, because it was not removed.
const RESTORATION: &str = "POST /properties/{id}/restoration";
/// Also, because it did not arrive from an agency.
const REVIEWED: &str = "POST /properties/{id}/arrival/reviewed";

/// Only who manages the account does it, whatever the property is.
const CAPTOR: &str = "PUT /properties/{id}/captor";
/// Not even who manages the account reads it, only the captor.
const FOLLOWED: &str = "GET /properties/{id}/followed-deals";
/// The requests to change side: of them, even who sees the overview is told nothing.
const SIDE: &str = "/side-requests";
const ASKS_TO_MANAGE: [&str; 2] = [CAPTOR, "DELETE /properties/{id}/rentals/{rental_id}"];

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
    /// Makes each photo another file.
    photos: AtomicU32,
}

/// The ones of `OPEN_TO_AGENCIES` that change something.
fn writes() -> Vec<String> {
    let mut routes = routes_of(|path| path.starts_with("/properties/{id}"));
    routes.retain(|route| {
        let (method, path) = route.split_once(' ').unwrap();
        let is_read = ["/reveals", "/previews", "-previews"]
            .iter()
            .any(|end| path.ends_with(end));
        let reads = method == "GET" || is_read;
        !reads && OPEN_TO_AGENCIES.contains(&(method, path))
    });
    assert_eq!(routes.len(), 38);
    routes
}

async fn wait_for_locks(pool: &PgPool, expected: i64, case: &str) {
    for _ in 0..1_000 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting >= expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("{case}: fewer than {expected} waited for a lock");
}

/// Both already read what there was, and wait to write.
pub(super) async fn both_waiting<T>(
    pool: &PgPool,
    one: impl Future<Output = T>,
    other: impl Future<Output = T>,
) -> (T, T) {
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM properties.properties FOR UPDATE")
        .execute(&mut *held)
        .await
        .unwrap();
    let release = async {
        wait_for_locks(pool, 2, "twice at once").await;
        held.commit().await.unwrap();
    };
    let (one, other, ()) = tokio::join!(one, other, release);
    (one, other)
}

impl Hidden {
    async fn new(pool: &PgPool) -> Self {
        let scene = Scene::new(pool).await;
        let context = &scene.api.context;
        let open = routes(context)
            .merge(rental_month::router(context))
            .merge(ad_text::router(context));
        let month = in_days(0)[..7].to_string();
        let mut hidden = Self {
            open,
            ids: HashMap::from([
                ("id", scene.flat.replace("/properties/", "")),
                ("month", month.clone()),
                ("channel", "portal".into()),
                ("contact_id", scene.rui.to_string()),
            ]),
            scene,
            photos: AtomicU32::new(0),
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
        hidden.ids.insert("request_id", Uuid::now_v7().to_string());
        let flat = hidden.id("id").parse().unwrap();
        // Rui also owns it, which no route takes: here one person is enough for every list.
        hidden.referred(flat, hidden.scene.rui).await;
        hidden
            .asked(flat, "agency", [Uuid::now_v7(), Uuid::now_v7()])
            .await;
        hidden
    }

    /// The only referral there is, valid and in its first version.
    async fn referred(&self, property: Uuid, referrer: Uuid) {
        let pool = &self.scene.api.pool;
        let gone = sqlx::query("DELETE FROM properties.referrals");
        gone.execute(pool).await.unwrap();
        let referred = "INSERT INTO properties.referrals (workspace_id, property_id, referrer_id, \
                        recorded_at, recorded_by_member_id) VALUES ($1, $2, $3, now(), $3)";
        let referred = sqlx::query(referred).bind(self.scene.owner.workspace_id());
        let referred = referred.bind(property).bind(referrer);
        referred.execute(pool).await.unwrap();
    }

    /// The only request there is, open, by the second of the two.
    async fn asked(&self, property: Uuid, to: &str, [captor, asks]: [Uuid; 2]) {
        let pool = &self.scene.api.pool;
        let gone = sqlx::query("DELETE FROM properties.side_requests");
        gone.execute(pool).await.unwrap();
        let asked = "INSERT INTO properties.side_requests (id, workspace_id, property_id, belongs_to, \
                     captor_member_id, requested_by_member_id, created_at) \
                     VALUES ($1::uuid, $2, $3, $4, $5, $6, now())";
        let asked = sqlx::query(asked).bind(self.id("request_id"));
        let asked = asked.bind(self.scene.owner.workspace_id()).bind(property);
        let asked = asked.bind(to).bind(captor).bind(asks);
        asked.execute(pool).await.unwrap();
    }

    /// What `who` sends to do it in `twin`, with somebody of the agency to answer and to be answered.
    async fn asking(&self, route: &str, twin: Uuid, who: &Actor) -> Sent {
        let (pool, api) = (&self.scene.api.pool, &self.scene.api);
        let listing =
            "SELECT belongs_to, captor_member_id FROM properties.properties WHERE id = $1";
        let listing = sqlx::query_as(listing).bind(twin).fetch_one(pool);
        let (belongs_to, captor): (Option<String>, Option<Uuid>) = listing.await.unwrap();
        let (captor, manager) = (captor.unwrap_or_else(Uuid::now_v7), Uuid::now_v7());
        for (id, permissions) in [(captor, &BROKER[..]), (manager, &WHOLE[..])] {
            let (user_id, name) = (Uuid::now_v7(), "Pessoa Inventada".into());
            let member = Member { id, user_id, name };
            api.members.add(self.scene.owner.workspace_id(), member);
            api.members.allow(id, permissions);
        }
        for person in [self.scene.rui, self.scene.lia] {
            api.owners.bring(person, captor);
        }
        let to = match belongs_to.as_deref() {
            Some("captor") => "agency",
            _ => "captor",
        };
        let who = who.agency_member_id().unwrap_or(captor);
        let other = if who == captor { manager } else { captor };
        let asks = if route.ends_with("/cancel") {
            who
        } else {
            other
        };
        self.asked(twin, to, [captor, asks]).await;
        if !route.ends_with(SIDE) {
            return only("");
        }
        let free = sqlx::query("DELETE FROM properties.side_requests");
        free.execute(pool).await.unwrap();
        with(json!({ "belongs_to": to }))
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
            "POST /properties/searches" => with(json!({})),
            route if route.starts_with("GET ") => only(""),
            _ => panic!("say in Hidden::sample_of_list what {route} takes"),
        }
    }

    fn authorization(&self, given_to: &str) -> Value {
        json!({ "purpose": "rent", "signer_ids": [self.scene.rui], "given_to": given_to,
            "is_exclusive": false, "starts_on": in_days(-10), "ends_on": in_days(10) })
    }

    /// The ones of the rental that every test starts with, as its page reads them.
    fn terms(&self, changes: Value) -> Value {
        let mut terms = json!({ "ends_on": in_days(20), "rent_cents": 262_500,
            "management": { "rent_receiver": "broker", "fee_cents": null, "fee_percentage": "10.00",
                "fee_base": "rent", "transfer_day": 5 } });
        let changes = changes.as_object().unwrap().clone();
        terms.as_object_mut().unwrap().extend(changes);
        self.scene.terms(terms)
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
        let authorization = self.authorization("Pessoa Inventada");
        let Some((method, path)) = route.split_once(" /properties/{id}") else {
            panic!("{route} is not of a property");
        };
        match (method, path) {
            ("GET", _)
            | ("POST", "/restoration" | "/arrival/reviewed" | "/registry-number/reveals")
            | ("POST", "/documents/{document_id}/reveals" | "/documents/{document_id}/previews")
            | ("POST", "/authorizations/{authorization_id}/file/reveals")
            | ("POST", "/rentals/{rental_id}/files/{file_id}/reveals")
            | ("POST", "/rentals/{rental_id}/files/{file_id}/previews")
            | ("POST", "/photos/{photo_id}/preparation")
            | ("DELETE", "/photos/{photo_id}" | "/documents/{document_id}")
            | ("DELETE", "/rentals/{rental_id}/files/{file_id}") => only(""),
            ("DELETE", "" | "/ad-texts/{channel}")
            | ("DELETE", "/rentals/{rental_id}" | "/rentals/{rental_id}/ending")
            | ("DELETE", "/rentals/{rental_id}/adjustments/{adjustment_id}")
            | ("POST", "/rentals/{rental_id}/renewal-dismissal") => only("?version=1"),
            ("DELETE", "/rentals/{rental_id}/months/{month}/dismissal")
            | ("DELETE", "/rentals/{rental_id}/months/{month}/records/{record_id}") => {
                only("?rental_version=1&month_version=0")
            }
            ("PATCH", "") => with(json!({ "version": 1 })),
            ("PUT", "/status") => with(json!({ "version": 1, "status": "reserved" })),
            ("PUT", "/captor") => with(json!({ "version": 1, "member_id": key })),
            ("POST", SIDE) => with(json!({ "belongs_to": "agency" })),
            ("POST", path) if path.starts_with(SIDE) => only(""),
            ("PUT", "/owners") => with(json!({ "version": 1, "contact_ids": [scene.rui] })),
            ("PUT", "/referral") => with(json!({ "referrer_id": key, "version": 1 })),
            ("POST", "/referral/remove") => with(json!({ "version": 1, "reason": "Engano" })),
            ("PUT", "/referral/validity") => {
                with(json!({ "version": 1, "is_valid": false, "reason": "Engano" }))
            }
            ("PUT", "/registry-number") => {
                with(json!({ "version": 1, "registry_number": "54321" }))
            }
            ("PUT", "/ad-texts/{channel}") => {
                with(json!({ "version": 0, "source_hash": "0".repeat(64), "text": "Inventado" }))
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
            ("PUT", "/rentals/{rental_id}")
            | ("POST", "/rentals/{rental_id}/correction-previews") => {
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
            ("PUT", "/rentals/{rental_id}/month-control")
            | ("POST", "/rentals/{rental_id}/month-control-previews") => {
                with(json!({ "rental_version": 1,
                "first_month": self.id("month"), "charged_month": "current" }))
            }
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

    /// With their key on, by the same router that the API serves.
    fn open_to_agencies(&mut self) {
        let context = PropertiesContext {
            agency_properties_enabled: true,
            referrals_enabled: true,
            rental_fees_enabled: false,
            transfer_shares_enabled: false,
            ..self.scene.api.context.clone()
        };
        self.open = crate::router(&context).merge(crate::ad_texts_router(&context));
    }

    async fn number(&self, sql: &'static str, id: &str) -> i64 {
        let id: Uuid = id.parse().unwrap();
        let found = sqlx::query_scalar(sql).bind(id);
        found.fetch_one(&self.scene.api.pool).await.unwrap()
    }

    /// What each open route that writes takes to do it, with the version of now, and the property it is sent
    /// to: `twin` where the rental of the other one would refuse it.
    async fn valid(&self, route: &str, twin: Uuid, who: &Actor) -> (Sent, Option<Uuid>) {
        let pool = &self.scene.api.pool;
        let back =
            "UPDATE properties.properties SET deleted_at = NULL, removed_by_member_id = NULL";
        sqlx::query(back).execute(pool).await.unwrap();
        // The other one is free again, and the rental is as it began.
        for (reset, id) in [
            (
                "DELETE FROM properties.rentals WHERE property_id = $1 AND $2 <> ''",
                twin,
            ),
            (
                "UPDATE properties.properties SET status = 'available' WHERE id = $1 AND $2 <> ''",
                twin,
            ),
            (
                "UPDATE properties.rentals SET ended_on = NULL, ending_reason = NULL, \
                 agreed_penalty_cents = NULL, penalty_cents = NULL, is_renewal_dismissed = false, \
                 term_started_on = starts_on, ends_on = $2::date WHERE id = $1",
                self.id("rental_id").parse().unwrap(),
            ),
        ] {
            let reset = sqlx::query(reset).bind(id).bind(in_days(20));
            reset.execute(pool).await.unwrap();
        }
        let rental = "SELECT coalesce(max(version), 0) FROM properties.rentals WHERE id = $1";
        let rental = self.number(rental, self.id("rental_id")).await;
        let version = "SELECT version FROM properties.properties WHERE id = $1";
        let version = self.number(version, &twin.to_string()).await;
        let signed = "SELECT version FROM properties.authorizations WHERE id = $1";
        let signed = self.number(signed, self.id("authorization_id")).await;
        let key = Uuid::now_v7();
        let (method, path) = route.split_once(" /properties/{id}").unwrap();
        let to_twin = match (method, path) {
            ("PATCH", "") => with(json!({ "version": version, "private_notes": key })),
            ("PUT", "/status") => with(json!({ "version": version, "status": "reserved" })),
            ("PUT", "/registry-number") => {
                let number = format!("5432{version}");
                with(json!({ "version": version, "registry_number": number }))
            }
            ("PUT", "/ad-texts/{channel}") => {
                let read = "GET /properties/{id}/ad-texts";
                let read = self.answer(who, read, only(""), Some(twin)).await.1;
                let saved = "SELECT coalesce(max(version), 0) FROM properties.ad_texts \
                             WHERE property_id = $1 AND body IS NOT NULL";
                let saved = self.number(saved, &twin.to_string()).await;
                with(json!({ "version": saved, "text": key,
                    "source_hash": read["data"]["source_hash"] }))
            }
            ("DELETE", "/ad-texts/{channel}") => {
                let saved = "INSERT INTO properties.ad_texts (workspace_id, property_id, channel, body, source_hash, version) \
                             SELECT workspace_id, id, 'portal', 'Inventado', repeat('0', 64), 1 \
                             FROM properties.properties WHERE id = $1 \
                             ON CONFLICT (property_id, channel) DO UPDATE SET body = excluded.body RETURNING version";
                let saved = self.number(saved, &twin.to_string()).await;
                only(&format!("?version={saved}"))
            }
            ("DELETE", "") => only(&format!("?version={version}")),
            ("POST", "/restoration") => {
                let removed = "UPDATE properties.properties SET deleted_at = now(), \
                               removed_by_member_id = $1 WHERE id = $1";
                let removed = sqlx::query(removed).bind(twin);
                removed.execute(pool).await.unwrap();
                only("")
            }
            ("POST", "/photos") => {
                let width = 12 + 2 * self.photos.fetch_add(1, Ordering::Relaxed);
                let query = format!("?action_id={key}&batch_id={key}&place=1");
                sent(&query, JSON, jpg(width, 10))
            }
            ("POST", "/documents") => sent("?kind=other", JSON, PDF.into()),
            ("PUT", "/captor") => with(json!({ "version": version, "member_id": key })),
            ("POST", path) if path.starts_with(SIDE) => self.asking(route, twin, who).await,
            ("PUT", "/owners") => {
                let owners = [self.scene.rui, self.scene.lia];
                with(json!({ "version": version, "contact_ids": owners }))
            }
            (_, path) if path.starts_with(REFERRAL) => {
                let account = self.scene.owner.workspace_id();
                let owners = &self.scene.api.owners;
                let [ivo, eva] =
                    ["Ivo Inventado", "Eva Inventada"].map(|name| owners.add(account, name));
                self.referred(twin, ivo).await;
                match path {
                    REFERRAL => {
                        with(json!({ "referrer_id": eva, "version": 1, "reason": "Engano" }))
                    }
                    _ => self.sample(route),
                }
            }
            ("POST", "/authorizations") => self.sample(route),
            ("POST", "/rentals") => {
                let terms = self.scene.terms(json!({}));
                let body = json!({ "property_version": version, "terms": terms });
                sent(&format!("?action_id={key}"), JSON, body.to_string().into())
            }
            _ => {
                let to_flat = match (method, path) {
                    ("PUT", "/photos/order") => {
                        let version =
                            "SELECT photos_version FROM properties.properties WHERE id = $1";
                        let version = self.number(version, self.id("id")).await;
                        with(json!({ "version": version, "photo_ids": [self.id("photo_id")] }))
                    }
                    ("PATCH", "/photos/{photo_id}") => with(json!({ "caption": key })),
                    ("POST", "/photos/{photo_id}/preparation") => {
                        let failed = "UPDATE properties.photos SET status = 'failed'";
                        sqlx::query(failed).execute(pool).await.unwrap();
                        only("")
                    }
                    ("POST", "/authorizations/{authorization_id}/file") => {
                        let query = format!("?version={signed}&replaces_file=true");
                        sent(&query, JSON, PDF.into())
                    }
                    ("POST", "/authorizations/{authorization_id}/ending") => {
                        with(json!({ "version": signed, "last_day": in_days(0) }))
                    }
                    ("PUT", "/authorizations/{authorization_id}") => {
                        let terms = self.authorization("Outra Inventada");
                        with(json!({ "version": signed, "terms": terms }))
                    }
                    ("PUT", "/rentals/{rental_id}") => {
                        let terms = self.terms(json!({ "due_day": 7 }));
                        with(json!({ "version": rental, "terms": terms }))
                    }
                    ("POST", "/rentals/{rental_id}/adjustments") => with(
                        json!({ "version": rental, "percentage": "5.00", "starts_on": in_days(5),
                        "from_rent_cents": 262_500, "confirms_early_adjustment": true }),
                    ),
                    ("DELETE", "/rentals/{rental_id}/adjustments/{adjustment_id}") => {
                        let last = "DELETE FROM properties.rental_adjustments WHERE id <> $1::uuid";
                        let last = sqlx::query(last).bind(self.id("adjustment_id"));
                        last.execute(pool).await.unwrap();
                        only(&format!("?version={rental}"))
                    }
                    ("PUT", "/rentals/{rental_id}/end") => {
                        with(json!({ "version": rental, "ends_on": in_days(400) }))
                    }
                    ("POST", "/rentals/{rental_id}/ending") => {
                        with(json!({ "version": rental, "ended_on": in_days(0) }))
                    }
                    ("DELETE", "/rentals/{rental_id}/ending") => {
                        let ended = "UPDATE properties.rentals SET ended_on = $1::date \
                                     WHERE id = $2::uuid";
                        let ended = sqlx::query(ended).bind(in_days(0));
                        let ended = ended.bind(self.id("rental_id"));
                        ended.execute(pool).await.unwrap();
                        only(&format!("?version={rental}"))
                    }
                    ("DELETE", "/rentals/{rental_id}") => {
                        // One with payments is not removed.
                        let paid = "DELETE FROM properties.rental_month_records";
                        sqlx::query(paid).execute(pool).await.unwrap();
                        only(&format!("?version={rental}"))
                    }
                    ("POST", "/rentals/{rental_id}/renewal-dismissal") => {
                        only(&format!("?version={rental}"))
                    }
                    ("POST", "/rentals/{rental_id}/files")
                    | ("DELETE", "/photos/{photo_id}" | "/documents/{document_id}")
                    | ("DELETE", "/rentals/{rental_id}/files/{file_id}") => self.sample(route),
                    _ => panic!("say in Hidden::valid what {route} takes to be done"),
                };
                return (to_flat, None);
            }
        };
        (to_twin, Some(twin))
    }

    async fn twin(&self) -> Uuid {
        let twin = self.scene.property("rent", &[self.scene.rui]).await;
        twin.replace("/properties/", "").parse().unwrap()
    }

    async fn belongs(&self, belongs_to: &str, captor: Uuid) {
        // The lot that `Api::new` registers stays without a side, which hides it from everybody.
        let lot = self.scene.api.property.replace("/properties/", "");
        let moved = "UPDATE properties.properties SET belongs_to = $1, captor_member_id = $2, \
                     status = 'available' WHERE id <> $3";
        let moved = sqlx::query(moved).bind(belongs_to).bind(captor);
        let moved = moved.bind(lot.parse::<Uuid>().unwrap());
        moved.execute(&self.scene.api.pool).await.unwrap();
    }

    /// Its broker leaves the agency: the property goes too, or waits for a customer held by a deal.
    async fn leaves(&self, captor: Uuid, has_gone: bool) {
        self.belongs("captor", captor).await;
        let leaving = "UPDATE properties.properties SET leaving_since = now(), \
                       transferred_at = CASE WHEN $1 THEN now() END WHERE belongs_to IS NOT NULL";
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
            "referrals",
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
            "side_requests",
            "ad_texts",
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

/// They stay closed to the agencies. Who sees what in them is in the tests of the months.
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

const REFERRAL: &str = "/referral";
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
        let mut refused = writes();
        refused.retain(|route| route != RESTORATION && !route.contains(SIDE));
        // They only calculate, for who may change the rental.
        for calculated in ["penalty-previews", "correction-previews"] {
            refused.push(format!(
                "POST /properties/{{id}}/rentals/{{rental_id}}/{calculated}"
            ));
        }
        refused.extend([FOLLOWED.into(), REVIEWED.into()]);
        for route in &routes {
            let is_overview = route == "GET /properties/{id}/overview";
            for (role, who) in [("broker", &colleague), ("assistant", &assistant)] {
                let answer = hidden.answer(who, route, hidden.sample(route), None).await;
                if is_overview && belongs_to == "agency" {
                    assert_eq!(answer.0, 200, "{role} {}", answer.1);
                    continue;
                }
                // They know that it exists, and read its overview.
                if belongs_to == "agency" && refused.contains(route) {
                    assert_eq!(answer.0, 403, "{role} {route} {}", answer.1);
                    continue;
                }
                let nowhere = Some(Uuid::now_v7());
                let unknown = hidden.answer(who, route, hidden.sample(route), nowhere);
                assert_eq!(answer, unknown.await, "{role} {belongs_to} {route}");
                // Refused by the permission, before any property is read: the assistant has no documents.
                let expected: &[u16] = match role {
                    _ if ASKS_TO_MANAGE.contains(&route.as_str()) => &[403],
                    "assistant" => &[403, 404],
                    _ => &[404],
                };
                assert!(expected.contains(&answer.0), "{role} {route} {answer:?}");
            }
        }
        assert_eq!(hidden.trace().await, before, "{belongs_to}");
    }

    // The ids above are real: who captures it is answered about each one.
    let captor = hidden.person(&BROKER, captor);
    let answered = |route: &&String| *route != RESTORATION && *route != REVIEWED;
    for route in routes.iter().filter(answered) {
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
                "POST /properties/searches",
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
    // One with a rental in force is neither removed nor restored.
    let ended = "UPDATE properties.rentals SET ended_on = starts_on";
    sqlx::query(ended).execute(&pool).await.unwrap();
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

/// The exact address, which the overview keeps from the team, is found by nobody.
#[sqlx::test(migrations = false)]
async fn a_search_by_place_finds_only_what_the_person_sees(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    let captor_id = Uuid::now_v7();
    let captor = hidden.person(&BROKER, captor_id);
    let other = hidden.person(&BROKER, Uuid::now_v7());
    let total = async |who: &Actor, text: &str| {
        let query = format!("?status=all&text={text}");
        let (status, listed) = hidden
            .answer(who, "GET /properties", only(&query), None)
            .await;
        assert_eq!(status, 200, "{listed}");
        listed["meta"]["total"].as_u64().unwrap()
    };
    let place = "UPDATE properties.properties SET title = 'Refúgio 100%', city = 'Anápolis', \
                 district = 'Bairro Inventado', street = 'Rua do Segredo'";
    sqlx::query(place).execute(&pool).await.unwrap();
    for (belongs, found) in [("agency", 1), ("captor", 0)] {
        hidden.belongs(belongs, captor_id).await;
        for text in ["anapolis", "bairro%20inventado"] {
            assert_eq!(total(&captor, text).await, 1, "{belongs} {text}");
            assert_eq!(total(&other, text).await, found, "{belongs} {text}");
        }
        for who in [&captor, &other] {
            assert_eq!(total(who, "segredo").await, 0, "{belongs}");
        }
        // The signs of a pattern are read as they were typed.
        assert_eq!(total(&captor, "100%25").await, 1, "{belongs}");
        for text in ["_", "an_polis", "an%25polis", "bairro%25", "1%250"] {
            assert_eq!(total(&captor, text).await, 0, "{belongs} {text}");
        }
    }
}

/// Whether a field anywhere offers something that `is_closed`, by its name.
fn promises(answer: &Value, is_closed: fn(&str) -> bool) -> bool {
    match answer {
        Value::Object(fields) => fields.iter().any(|(name, value)| {
            (is_closed(name) && *value == json!(true)) || promises(value, is_closed)
        }),
        Value::Array(rows) => rows.iter().any(|row| promises(row, is_closed)),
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
    let routes =
        routes_of(|path| path.starts_with("/properties") || path.starts_with("/followed-deals"));
    let is_open = |route: &str| {
        let route = route.split_once(' ').unwrap();
        OPEN_TO_AGENCIES.contains(&route)
    };
    let opened = routes.iter().filter(|route| is_open(route)).count();
    // The logo of the account is of no property, and has its own tests.
    let of_logo = |(_, path): &&(&str, &str)| *path == "/photo-logo";
    let written = OPEN_TO_AGENCIES.iter().filter(|route| !of_logo(route));
    assert_eq!(opened, written.count(), "a written route is gone");
    for agency_properties_enabled in [false, true] {
        let context = PropertiesContext {
            agency_properties_enabled,
            ..hidden.scene.api.context.clone()
        };
        hidden.open = crate::router(&context)
            .merge(crate::rental_months_router(&context))
            .merge(crate::ad_texts_router(&context));
        let before = hidden.trace().await;
        // The ones that write have the next tests, and the registration has its own.
        let mut writes = if agency_properties_enabled {
            writes()
        } else {
            vec![]
        };
        if agency_properties_enabled {
            writes.push("POST /properties".into());
        }
        for route in routes.iter().filter(|route| !writes.contains(route)) {
            let is_open = agency_properties_enabled && is_open(route);
            for (is_captor, person) in [(false, &people[0]), (true, &people[1])] {
                let sample = match (is_open, route.contains("/{id}")) {
                    (true, false) => Hidden::sample_of_list(route),
                    (true, true) => hidden.sample(route),
                    // The door closes before the body is read.
                    (false, _) => only(""),
                };
                let (status, answer) = hidden.answer(person, route, sample, None).await;
                let expected = match is_open {
                    true if route == FOLLOWED && !is_captor => 403,
                    true => 200,
                    false => 404,
                };
                assert_eq!(status, expected, "{route} {answer}");
                // No button for what the closed routes would refuse.
                assert!(
                    !promises(&answer, |name| name == "can_change"),
                    "{route} {answer}"
                );
            }
        }
        // The six that reveal or preview something are audited, once for each person, and nothing else is recorded.
        let revealed = if agency_properties_enabled { 12 } else { 0 };
        assert_eq!(hidden.trace().await, (before.0 + revealed, before.1));
    }
}

const GIVE: &str =
    "UPDATE properties.properties SET captor_member_id = $1 WHERE belongs_to IS NOT NULL";

/// The request read the property when it still was theirs, and waits for the change of the captor.
#[sqlx::test(migrations = false)]
async fn who_stops_being_the_captor_meanwhile_writes_nothing(pool: PgPool) {
    let mut hidden = Hidden::new(&pool).await;
    hidden.open_to_agencies();
    let twin = hidden.twin().await;
    let (captor_id, colleague) = (Uuid::now_v7(), Uuid::now_v7());
    let captor = hidden.person(&BROKER, captor_id);
    let manager = hidden.person(&WHOLE, Uuid::now_v7());
    for route in writes() {
        for (belongs_to, who, expected) in [
            ("agency", &captor, 403),
            ("captor", &captor, 404),
            ("agency", &manager, 409),
        ] {
            // Refused before the property is locked.
            if ASKS_TO_MANAGE.contains(&route.as_str()) && expected != 409 {
                continue;
            }
            hidden.belongs(belongs_to, captor_id).await;
            let (sent, to) = hidden.valid(&route, twin, who).await;
            let before = hidden.trace().await;
            let mut giving = pool.begin().await.unwrap();
            let given = sqlx::query(GIVE).bind(colleague);
            given.execute(&mut *giving).await.unwrap();
            let (answer, ()) = tokio::join!(hidden.answer(who, &route, sent, to), async {
                wait_for_locks(&pool, 1, &route).await;
                giving.commit().await.unwrap();
            });
            // The team does not see a removed one.
            let expected = match (route.as_str(), expected) {
                (RESTORATION, 403) => 404,
                (route, 403) if route.contains(SIDE) => 404,
                (_, expected) => expected,
            };
            assert_eq!(answer.0, expected, "{belongs_to} {route} {}", answer.1);
            if expected == 409 {
                assert_eq!(answer.1["error"]["code"], "conflict", "{route}");
            }
            let back = sqlx::query(GIVE).bind(captor_id);
            back.execute(&pool).await.unwrap();
            assert_eq!(hidden.trace().await, before, "{belongs_to} {route}");
        }
    }
}

/// The broker leaves before the request, or while it waits for the property that it read as one that stays.
#[sqlx::test(migrations = false)]
async fn a_property_whose_broker_leaves_meanwhile_is_written_by_nobody(pool: PgPool) {
    let mut hidden = Hidden::new(&pool).await;
    hidden.open_to_agencies();
    let twin = hidden.twin().await;
    let captor_id = Uuid::now_v7();
    let captor = hidden.person(&BROKER, captor_id);
    let manager = hidden.person(&WHOLE, Uuid::now_v7());
    let leave = "UPDATE properties.properties SET leaving_since = now(), \
                 transferred_at = CASE WHEN $1 THEN now() END WHERE belongs_to IS NOT NULL";
    let stay = "UPDATE properties.properties SET leaving_since = NULL, transferred_at = NULL";
    for route in writes() {
        for (who, has_gone, expected) in [
            (&captor, false, 404),
            (&captor, true, 404),
            (&manager, false, 409),
            (&manager, true, 404),
        ] {
            // Only its captor removes and restores one of the captor.
            let is_removal = route == RESTORATION || route == "DELETE /properties/{id}";
            if is_removal && who.user_id() == manager.user_id() {
                continue;
            }
            // Refused before anything is locked: by the permission, or because nobody gives one of the
            // captor to another person, and only those leave.
            let is_of_manager = ASKS_TO_MANAGE.contains(&route.as_str());
            let is_captor = who.user_id() == captor.user_id();
            // Nor does who manages choose the owners of one of the captor, or say who referred it.
            let is_of_captor =
                (route.ends_with("/owners") || route.contains(REFERRAL)) && !is_captor;
            if route == CAPTOR || (is_of_manager && is_captor) || is_of_captor {
                hidden.belongs("captor", captor_id).await;
                let (sent, to) = hidden.valid(&route, twin, who).await;
                let before = hidden.trace().await;
                let answer = hidden.answer(who, &route, sent, to).await;
                assert_eq!(answer.0, 403, "{route} {}", answer.1);
                assert_eq!(hidden.trace().await, before, "{route}");
                continue;
            }
            for is_meanwhile in [true, false] {
                let case = format!("{route}, gone: {has_gone}, meanwhile: {is_meanwhile}");
                hidden.belongs("captor", captor_id).await;
                let (sent, to) = hidden.valid(&route, twin, who).await;
                let before = hidden.trace().await;
                let mut leaving = pool.begin().await.unwrap();
                let left = sqlx::query(leave).bind(has_gone);
                left.execute(&mut *leaving).await.unwrap();
                let answer = if is_meanwhile {
                    let (answer, ()) = tokio::join!(hidden.answer(who, &route, sent, to), async {
                        wait_for_locks(&pool, 1, &case).await;
                        leaving.commit().await.unwrap();
                    });
                    answer
                } else {
                    leaving.commit().await.unwrap();
                    hidden.answer(who, &route, sent, to).await
                };
                assert_eq!(answer.0, expected, "{case} {}", answer.1);
                if expected == 409 {
                    let error = &answer.1["error"];
                    assert_eq!(error["code"], "refused", "{case}");
                    let message = error["message"].as_str().unwrap();
                    assert!(message.contains("saiu da imobiliária"), "{case} {message}");
                }
                sqlx::query(stay).execute(&pool).await.unwrap();
                assert_eq!(hidden.trace().await, before, "{case}");
            }
        }
    }
}

/// The other order: each write is done, and the change of the captor waits for it.
#[sqlx::test(migrations = false)]
async fn a_change_of_the_captor_waits_for_each_write_under_way(pool: PgPool) {
    let mut hidden = Hidden::new(&pool).await;
    hidden.open_to_agencies();
    let twin = hidden.twin().await;
    let captor_id = Uuid::now_v7();
    let captor = hidden.person(&BROKER, captor_id);
    let manager = hidden.person(&WHOLE, Uuid::now_v7());
    let events = async || -> i64 {
        let count = sqlx::query_scalar("SELECT count(*) FROM kernel.outbox");
        count.fetch_one(&pool).await.unwrap()
    };
    for route in writes() {
        hidden.belongs("agency", captor_id).await;
        let who = match ASKS_TO_MANAGE.contains(&route.as_str()) {
            true => &manager,
            false => &captor,
        };
        let (sent, to) = hidden.valid(&route, twin, who).await;
        let before = events().await;
        let mut held = pool.begin().await.unwrap();
        // Where every write ends, with the property already locked.
        let stop = sqlx::query("LOCK TABLE kernel.outbox IN SHARE MODE");
        stop.execute(&mut *held).await.unwrap();
        let give = async {
            wait_for_locks(&pool, 1, &route).await;
            let given = sqlx::query(GIVE).bind(Uuid::now_v7());
            given.execute(&pool).await.unwrap();
        };
        let release = async {
            wait_for_locks(&pool, 2, &route).await;
            held.commit().await.unwrap();
        };
        let (answer, (), ()) = tokio::join!(hidden.answer(who, &route, sent, to), give, release);
        // Some answers read the property again after the write, when it already is of another one.
        assert!(answer.0 < 409, "{route} {answer:?}");
        // A rental that begins or ends is told of the property too.
        let recorded = events().await - before;
        assert!((1..=2).contains(&recorded), "{route} {recorded} {answer:?}");
    }
}

/// An individual account has no captor. `SteadyMembers` fails if it is asked to lock a membership.
#[sqlx::test(migrations = false)]
async fn an_individual_account_writes_without_the_locks_of_an_agency(pool: PgPool) {
    let mut hidden = Hidden::new(&pool).await;
    hidden.open_to_agencies();
    let twin = hidden.twin().await;
    for route in writes() {
        let who = &hidden.scene.owner;
        let (sent, to) = hidden.valid(&route, twin, who).await;
        let (status, answer) = hidden.answer(who, &route, sent, to).await;
        if route == CAPTOR || route.contains(SIDE) {
            assert_eq!(status, 403, "{answer}");
            continue;
        }
        assert!((200..300).contains(&status), "{route} {status} {answer}");
    }
    let told = "SELECT count(*) FROM kernel.outbox WHERE event_type = 'property.captor_told'";
    let told: i64 = sqlx::query_scalar(told).fetch_one(&pool).await.unwrap();
    assert_eq!(told, 0);
}

/// Changes the captor when the file is in the storage and is not recorded yet.
struct GivesMeanwhile {
    storage: Arc<dyn Storage>,
    pool: PgPool,
}

#[async_trait::async_trait]
impl Storage for GivesMeanwhile {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        let stored = self.storage.put(workspace_id, key, bytes, content_type);
        stored.await?;
        let given = sqlx::query(GIVE).bind(Uuid::now_v7());
        given.execute(&self.pool).await?;
        Ok(())
    }
    async fn read(&self, workspace_id: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        self.storage.read(workspace_id, key).await
    }
    async fn presigned_get(
        &self,
        workspace_id: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError> {
        let address = self.storage.presigned_get(workspace_id, key, expires_in);
        address.await
    }
    async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.storage.delete(workspace_id, key).await
    }
    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        self.storage.list(workspace_id, folder).await
    }
}

#[sqlx::test(migrations = false)]
async fn a_file_already_sent_leaves_the_storage_when_the_captor_changed(pool: PgPool) {
    let mut hidden = Hidden::new(&pool).await;
    let twin = hidden.twin().await;
    let context = PropertiesContext {
        agency_properties_enabled: true,
        referrals_enabled: true,
        rental_fees_enabled: false,
        transfer_shares_enabled: false,
        storage: Arc::new(GivesMeanwhile {
            storage: hidden.scene.api.context.storage.clone(),
            pool: pool.clone(),
        }),
        ..hidden.scene.api.context.clone()
    };
    hidden.open = crate::router(&context);
    let captor_id = Uuid::now_v7();
    let captor = hidden.person(&BROKER, captor_id);
    for route in [
        "POST /properties/{id}/photos",
        "POST /properties/{id}/documents",
        "POST /properties/{id}/authorizations/{authorization_id}/file",
        "POST /properties/{id}/rentals/{rental_id}/files",
    ] {
        hidden.belongs("agency", captor_id).await;
        let (sent, to) = hidden.valid(route, twin, &captor).await;
        let before = hidden.trace().await;
        let answer = hidden.answer(&captor, route, sent, to).await;
        assert_eq!(answer.0, 403, "{route} {}", answer.1);
        let back = sqlx::query(GIVE).bind(captor_id);
        back.execute(&pool).await.unwrap();
        assert_eq!(hidden.trace().await, before, "{route}");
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
        // Whoever does not see who referred learns only that there is a referral.
        let referral = read("GET /properties/{id}/referral").await;
        let referrer = &referral["details"]["referrer"]["id"];
        assert_eq!(*referrer, json!(is_seen.then_some(rui)), "{referral}");
        assert_eq!(referral["details"].is_null(), !is_seen);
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
    for list in ["of-owner", "referred-by", "rentals-of"] {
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
    // Of a property of a broker, the team is told nothing.
    hidden.belongs("captor", captor).await;
    for (who, is_told) in [
        (hidden.person(&BROKER, captor), true),
        (hidden.person(&WHOLE, Uuid::now_v7()), true),
        (hidden.person(&BROKER, Uuid::now_v7()), false),
        (hidden.person(&ASSISTANT, Uuid::now_v7()), false),
    ] {
        let copy = deal_copy(&pool, &who, id).await.unwrap();
        assert_eq!(copy.is_some(), is_told);
    }
}

#[sqlx::test(migrations = false)]
async fn a_rental_is_offered_to_who_sees_the_whole_property(pool: PgPool) {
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
        assert_eq!(offered(&who).await, true);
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
            // The permission answers before any property is read, so an invented one gives the same.
            let is_closed = role == "who left" && ASKS_TO_MANAGE.contains(&route.as_str());
            let expected = if is_closed { 403 } else { 404 };
            assert_eq!(answer.0, expected, "{role} {route} {}", answer.1);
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
    let naming = crate::captors_naming(&mut conn, account, &[rui]).await;
    assert_eq!(naming.unwrap(), [] as [Uuid; 0]);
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
        route.starts_with("GET ") || route.ends_with("/reveals") || route.ends_with("previews")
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
            let is_closed = ASKS_TO_MANAGE.contains(&route.as_str());
            let expected = if is_closed { 403 } else { 404 };
            assert_eq!(answer.0, expected, "{route} {}", answer.1);
        }
    }
    assert_eq!(hidden.trace().await, before);
    for route in &reads {
        let (status, answer) = hidden
            .answer(&owner, route, hidden.sample(route), None)
            .await;
        assert!(status != 404 && status < 500, "{route} {status} {answer}");
        assert!(
            !promises(&answer, |name| name.starts_with("can_")),
            "{route} {answer}"
        );
    }

    // Until it leaves, who brought its people does not change.
    let mut conn = pool.acquire().await.unwrap();
    let rui = [hidden.scene.rui];
    let naming = crate::captors_naming(&mut conn, owner.workspace_id(), &rui).await;
    assert_eq!(naming.unwrap(), [captor]);
    drop(conn);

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

/// The owner and the admins find in the search also customers that the captor did not bring, so each list says
/// why it refuses them.
#[sqlx::test(migrations = false)]
async fn the_own_property_of_a_broker_takes_only_customers_they_brought(pool: PgPool) {
    let hidden = Hidden::new(&pool).await;
    let twin = hidden.twin().await;
    let (captor_id, owners) = (Uuid::now_v7(), &hidden.scene.api.owners);
    let account = hidden.scene.owner.workspace_id();
    let [nina, otto] = ["Nina Inventada", "Otto Inventado"].map(|name| owners.add(account, name));
    owners.bring(hidden.scene.rui, captor_id);
    owners.bring(nina, captor_id);
    owners.bring(otto, Uuid::now_v7());
    hidden.belongs("captor", captor_id).await;
    let captor = hidden.person(&BROKER, captor_id);
    let manager = hidden.person(&WHOLE, Uuid::now_v7());
    let version = async || {
        let version = "SELECT version FROM properties.properties WHERE id = $1";
        hidden.number(version, &twin.to_string()).await
    };
    let rent = async |changes: Value| {
        let terms = hidden.scene.terms(changes);
        let body = json!({ "property_version": version().await, "terms": terms });
        let sent = sent(
            &format!("?action_id={}", Uuid::now_v7()),
            JSON,
            body.to_string().into(),
        );
        let route = "POST /properties/{id}/rentals";
        hidden.answer(&manager, route, sent, Some(twin)).await
    };
    let own = async |who: &Actor| {
        let ids = [hidden.scene.rui, otto];
        let sent = with(json!({ "version": version().await, "contact_ids": ids }));
        let route = "PUT /properties/{id}/owners";
        hidden.answer(who, route, sent, Some(twin)).await
    };
    let refused = |answer: (u16, Value), field: &str, message: &str| {
        assert_eq!(answer.0, 422, "{}", answer.1);
        assert_eq!(answer.1["error"]["field"], field);
        assert_eq!(answer.1["error"]["message"], message);
    };
    const RENTAL: &str = "Este cliente não foi trazido pelo corretor deste imóvel. A locação de um imóvel de corretor só aceita clientes que ele trouxe.";
    let before = hidden.trace().await;
    refused(
        rent(json!({ "tenant_ids": [otto] })).await,
        "tenant_ids",
        RENTAL,
    );
    let guaranteed =
        |id: Uuid| json!({ "tenant_ids": [nina], "guarantor_ids": [id], "guarantee": "guarantor" });
    refused(rent(guaranteed(otto)).await, "guarantor_ids", RENTAL);
    refused(
        own(&captor).await,
        "contact_ids",
        "Este cliente é da imobiliária. Um imóvel seu só aceita proprietário que você trouxe.",
    );
    assert_eq!(own(&manager).await.0, 403);
    let route = "PUT /properties/{id}/authorizations/{authorization_id}";
    let mut terms = hidden.authorization("Pessoa Inventada");
    terms["signer_ids"] = json!([hidden.scene.rui, otto]);
    let sent = with(json!({ "version": 1, "terms": terms }));
    refused(
        hidden.answer(&manager, route, sent, None).await,
        "signer_ids",
        "Este cliente não foi trazido pelo corretor deste imóvel. A autorização de um imóvel de corretor só aceita clientes que ele trouxe.",
    );
    assert_eq!(hidden.trace().await, before);

    // Lia was in the rental before, and only who enters is asked about.
    let rental = "SELECT version FROM properties.rentals WHERE id = $1";
    let route = "PUT /properties/{id}/rentals/{rental_id}";
    for (changes, expected) in [
        (json!({ "due_day": 7 }), 200),
        (
            json!({ "guarantor_ids": [otto], "guarantee": "guarantor" }),
            422,
        ),
    ] {
        let version = hidden.number(rental, hidden.id("rental_id")).await;
        let sent = with(json!({ "version": version, "terms": hidden.terms(changes) }));
        let answer = hidden.answer(&manager, route, sent, None).await;
        assert_eq!(answer.0, expected, "{}", answer.1);
        if expected == 422 {
            refused(answer, "guarantor_ids", RENTAL);
        }
    }
    let saved = rent(json!({ "tenant_ids": [nina] })).await;
    assert_eq!(saved.0, 201, "{}", saved.1);
    hidden.belongs("agency", captor_id).await;
    let saved = own(&captor).await;
    assert_eq!(saved.0, 200, "{}", saved.1);
}

/// What the captor is told when another person writes by each route in their own property. A new route is
/// decided here.
fn told(route: &str) -> Option<(&'static str, Vec<&'static str>)> {
    let (method, path) = route.split_once(" /properties/{id}").unwrap();
    let edited = |section| Some(("property_edited", vec![section]));
    match (method, path) {
        // Only the captor does these in an own property.
        ("DELETE", "") | ("POST", "/restoration") | ("PUT", "/captor" | "/owners") => None,
        (_, path) if path.starts_with(REFERRAL) => None,
        // The text is to announce elsewhere and changes no data of the property. The audit says who wrote it.
        (_, path) if path.starts_with("/ad-texts") => None,
        // Whoever does not ask answers, and both read the request in the property.
        ("POST", path) if path.starts_with(SIDE) => None,
        // It changes no data of the rental.
        ("POST", "/rentals/{rental_id}/renewal-dismissal") => None,
        ("PUT", "/status") => Some(("property_status_changed", vec![])),
        ("PATCH", "") => edited("data"),
        ("PUT", "/registry-number") => edited("registry_number"),
        (_, path) if path.starts_with("/photos") => edited("photos"),
        (_, path) if path.starts_with("/documents") => edited("files"),
        (_, path) if path.starts_with("/authorizations") => edited("authorization"),
        (_, path) if path.starts_with("/rentals") => edited("rental"),
        _ => panic!("say in told what the captor reads of {route}"),
    }
}

/// Writes by every route and compares what was told, whole: a value would be one more field.
async fn tells(pool: PgPool, belongs_to: &str, is_by_another: bool) {
    let mut hidden = Hidden::new(&pool).await;
    hidden.open_to_agencies();
    let twin = hidden.twin().await;
    let [captor_id, manager_id] = [(); 2].map(|()| Uuid::now_v7());
    for person in [hidden.scene.rui, hidden.scene.lia] {
        hidden.scene.api.owners.bring(person, captor_id);
    }
    let who = match is_by_another {
        true => hidden.person(&WHOLE, manager_id),
        false => hidden.person(&WHOLE, captor_id),
    };
    for route in writes() {
        hidden.belongs(belongs_to, captor_id).await;
        let (sent, to) = hidden.valid(&route, twin, &who).await;
        let (status, answer) = hidden.answer(&who, &route, sent, to).await;
        let expected = told(&route);
        if expected.is_some() {
            assert!((200..300).contains(&status), "{route} {status} {answer}");
        }
        let expected = expected.filter(|_| is_by_another && belongs_to == "captor");
        let property = to.map_or_else(|| hidden.id("id").to_string(), |id| id.to_string());
        let expected = expected.map(|(kind, sections)| {
            json!({ "property_id": property, "captor_member_id": captor_id,
                "actor_member_id": manager_id, "kind": kind, "sections": sections })
        });
        let events = "DELETE FROM kernel.outbox WHERE event_type = 'property.captor_told' \
                      RETURNING payload";
        let events: Vec<Value> = sqlx::query_scalar(events).fetch_all(&pool).await.unwrap();
        assert_eq!(events, Vec::from_iter(expected), "{route}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_captor_is_told_what_another_person_changes_in_their_own_property(pool: PgPool) {
    tells(pool, "captor", true).await;
}

#[sqlx::test(migrations = false)]
async fn nobody_is_told_of_what_they_change_themselves(pool: PgPool) {
    tells(pool, "captor", false).await;
}

#[sqlx::test(migrations = false)]
async fn nobody_is_told_of_a_property_of_the_agency(pool: PgPool) {
    tells(pool, "agency", true).await;
}
