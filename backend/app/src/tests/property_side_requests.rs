//! A property of an agency changes side only when both sides agree and its customers allow it.

use super::agency_property_people::{Team, refused, terms};
use super::customer_ownership::{erasure_requests::ask_to_erase, wait_for_locks};
use super::deal_properties::{Call, read, spawn};
use super::*;

const NOT_NOW: &str =
    "Este imóvel não pode mudar de lado agora. Fale com o titular ou um administrador.";

fn other_side(side: &str) -> &'static str {
    if side == "agency" { "captor" } else { "agency" }
}

impl Team {
    async fn ask(&self, session: &str, property: Uuid, to: &str) -> (u16, Value) {
        let uri = format!("/api/properties/{property}/side-requests");
        self.call(session, "POST", &uri, json!({ "belongs_to": to }))
            .await
    }

    /// The address of the request, to answer it.
    pub(super) async fn asked(&self, session: &str, property: Uuid, to: &str) -> String {
        let asked = self.ask(session, property, to).await;
        assert_eq!(asked.0, 201, "{}", asked.1);
        let id = asked.1["data"]["id"].as_str().unwrap();
        format!("/api/properties/{property}/side-requests/{id}")
    }

    async fn side(&self, property: Uuid) -> String {
        let side = "SELECT belongs_to FROM properties.properties WHERE id = $1";
        let side = sqlx::query_scalar(side).bind(property);
        side.fetch_one(&self.pool).await.unwrap()
    }

    /// Whatever the order was: only customers of the captor in their own property, and no open request about a
    /// captor or a property that is not there any more.
    async fn check(&self, what: &str) {
        for broken in [
            "SELECT count(*) FROM properties.properties p JOIN properties.owners o ON o.property_id = p.id \
             JOIN customers.contacts c ON c.id = o.contact_id \
             WHERE p.belongs_to = 'captor' AND c.owner_member_id IS DISTINCT FROM p.captor_member_id",
            "SELECT count(*) FROM properties.properties p JOIN properties.side_requests r \
             ON r.property_id = p.id WHERE r.status = 'open' AND (p.deleted_at IS NOT NULL \
             OR p.belongs_to = r.belongs_to OR p.captor_member_id <> r.captor_member_id)",
        ] {
            let found: i64 = sqlx::query_scalar(broken)
                .fetch_one(&self.pool)
                .await
                .unwrap();
            assert_eq!(found, 0, "{what}: {broken}");
        }
    }

    /// A customer that a held deal keeps after their broker left.
    pub(super) async fn retain(&self, contact: Uuid) {
        let departure = "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, \
                         ended_by_member_id, left_at) VALUES ($1, $2, $1, $1, $1, now())";
        let departure_id = Uuid::now_v7();
        let departure = sqlx::query(departure).bind(departure_id).bind(self.agency);
        departure.execute(&self.pool).await.unwrap();
        let kept = "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id) \
                    VALUES ($1, $2, $3)";
        let kept = sqlx::query(kept).bind(self.agency).bind(departure_id);
        kept.bind(contact).execute(&self.pool).await.unwrap();
    }
}

async fn erase(router: Router, session: String, contact: Uuid) -> (u16, Value) {
    let fields: [(&str, &[u8]); 2] = [
        ("reason", b"A pessoa pediu"),
        ("current_password", PASSWORD.as_bytes()),
    ];
    ask_to_erase(&router, &session, contact, &fields).await
}

#[sqlx::test(migrations = false)]
async fn a_property_changes_side_when_the_other_side_accepts(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    for side in ["agency", "captor"] {
        for (asks, answers) in [(&team.of_bia, &team.of_ana), (&team.of_ana, &team.of_bia)] {
            let to = other_side(side);
            let property = team.property(side, team.bia_id, &[rui]).await;
            let unseen = team.ask(&team.of_caio, property, to).await;
            refused(&unseen, 404, "not_found");
            assert_eq!(unseen, team.ask(&team.of_caio, Uuid::now_v7(), to).await);
            let uri = team.asked(asks, property, to).await;
            let again = team.ask(answers, property, to).await;
            refused(&again, 409, "refused");

            let list = format!("/api/properties/side-requests?property_id={property}");
            for (session, total) in [(asks, 1), (answers, 1), (&team.of_caio, 0)] {
                let listed = read(&team.router, session, &list).await;
                assert_eq!(listed["meta"]["total"], total, "{listed}");
            }
            let to_answer = format!("{list}&answerable=true");
            for (session, total) in [(asks, 0), (answers, 1)] {
                let listed = read(&team.router, session, &to_answer).await;
                assert_eq!(listed["meta"]["total"], total, "{listed}");
            }
            let accept = format!("{uri}/accept");
            let by_colleague = team.call(&team.of_caio, "POST", &accept, Value::Null).await;
            refused(&by_colleague, 404, "not_found");
            let by_who_asked = team.call(asks, "POST", &accept, Value::Null).await;
            refused(&by_who_asked, 403, "forbidden");
            assert_eq!(team.version(property).await, 1);

            let accepted = team.call(answers, "POST", &accept, Value::Null).await;
            assert_eq!(accepted.0, 200, "{}", accepted.1);
            assert_eq!(accepted.1["data"]["status"], "accepted");
            assert_eq!(team.side(property).await, to);
            assert_eq!(team.version(property).await, 2);
            let history = format!("/api/properties/{property}/history");
            let history = read(&team.router, answers, &history).await;
            assert_eq!(history["data"][0]["sections"], json!(["side"]));
            let again = team.call(answers, "POST", &accept, Value::Null).await;
            refused(&again, 409, "refused");
        }
    }
    team.check("accepted").await;
}

/// The reason may be that somebody asked to erase their data: the answer is the same, to whoever manages the
/// agency too, and in both directions.
#[sqlx::test(migrations = false)]
async fn the_refusal_never_says_why(pool: PgPool) {
    let team = Team::new(&pool).await;
    let mut answers = Vec::new();
    for (side, reason) in [
        ("agency", "origin"),
        ("agency", "erasure"),
        ("agency", "deal"),
        ("captor", "erasure"),
        ("captor", "deal"),
    ] {
        let to = other_side(side);
        let rui = team.customer(&team.of_bia, "Rui da Bia").await;
        let lia = team.customer(&team.of_caio, "Lia do Caio").await;
        let asked = team.property(side, team.bia_id, &[rui]).await;
        let late = team.property(side, team.bia_id, &[rui]).await;
        let uri = team.asked(&team.of_bia, asked, to).await;
        match reason {
            "origin" => {
                let owner = "INSERT INTO properties.owners \
                             SELECT $1, id, $2, id, now() FROM unnest($3::uuid[]) id";
                let owner = sqlx::query(owner).bind(team.agency).bind(lia);
                let owner = owner.bind(vec![asked, late]);
                owner.execute(&pool).await.unwrap();
            }
            "erasure" => {
                let opened = erase(team.router.clone(), team.of_ana.clone(), rui).await;
                assert_eq!(opened.0, 201, "{}", opened.1);
            }
            _ => team.retain(rui).await,
        }
        answers.push(team.ask(&team.of_bia, late, to).await);
        answers.push(team.ask(&team.of_ana, late, to).await);
        let accept = format!("{uri}/accept");
        answers.push(team.call(&team.of_ana, "POST", &accept, Value::Null).await);
        for property in [asked, late] {
            assert_eq!(team.side(property).await, side, "{reason}");
            assert_eq!(team.version(property).await, 1, "{reason}");
        }
        // It may still be refused or cancelled.
        let cancel = format!("{uri}/cancel");
        let cancelled = team.call(&team.of_bia, "POST", &cancel, Value::Null).await;
        assert_eq!(cancelled.0, 200, "{}", cancelled.1);
    }
    refused(&answers[0], 409, "refused");
    assert_eq!(answers[0].1["error"]["message"], NOT_NOW);
    for answer in &answers {
        assert_eq!(answer, &answers[0]);
    }
}

/// After a restore, for example: nobody accepts it, and it never keeps another one from being opened.
#[sqlx::test(migrations = false)]
async fn a_request_about_another_captor_is_still_refused_or_cancelled(pool: PgPool) {
    let team = Team::new(&pool).await;
    let (ana, bia, caio) = (&team.of_ana, &team.of_bia, &team.of_caio);
    for side in ["agency", "captor"] {
        let to = other_side(side);
        for (asks, closing) in [(bia, "refuse"), (ana, "cancel")] {
            let property = team.property(side, team.bia_id, &[]).await;
            let uri = team.asked(asks, property, to).await;
            let captor = "UPDATE properties.properties SET captor_member_id = $2 WHERE id = $1";
            let captor = sqlx::query(captor).bind(property).bind(team.caio_id);
            captor.execute(&pool).await.unwrap();

            if closing == "refuse" {
                let accept = format!("{uri}/accept");
                let accepted = team.call(ana, "POST", &accept, Value::Null).await;
                refused(&accepted, 409, "refused");
            }
            let blocked = team.ask(caio, property, to).await;
            refused(&blocked, 409, "refused");
            let closed = format!("{uri}/{closing}");
            let closed = team.call(ana, "POST", &closed, Value::Null).await;
            assert_eq!(closed.0, 200, "{side} {closing} {}", closed.1);
            assert_eq!(team.side(property).await, side);
            team.asked(caio, property, to).await;
            team.check(closing).await;
        }
    }
}

/// Only the owners are asked about, but everybody named has to come with the broker.
#[sqlx::test(migrations = false)]
async fn a_tenant_of_another_origin_keeps_the_property_in_the_agency(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(&team.of_caio, "Lia do Caio").await;
    let property = team.property("agency", team.bia_id, &[rui]).await;
    let terms = terms(&[&rui.to_string()], &lia.to_string(), 5);
    let rented = team.rent(&team.of_ana, property, terms).await;
    assert_eq!(rented.0, 201, "{}", rented.1);
    let asked = team.ask(&team.of_bia, property, "captor").await;
    refused(&asked, 409, "refused");
    assert_eq!(asked.1["error"]["message"], NOT_NOW);
}

pub(super) const PROPERTY: &str = "SELECT 1 FROM properties.properties WHERE id = $1 FOR UPDATE";
pub(super) const CUSTOMER: &str = "SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE";

/// Both wait for the same row, the first one first.
pub(super) async fn in_order(
    pool: &PgPool,
    held: &'static str,
    id: Uuid,
    calls: [&dyn Fn() -> Call; 2],
) -> [(u16, Value); 2] {
    let mut holding = pool.begin().await.unwrap();
    let held = sqlx::query(held).bind(id).execute(&mut *holding).await;
    held.unwrap();
    let first = calls[0]();
    wait_for_locks(pool, 1).await;
    let second = calls[1]();
    wait_for_locks(pool, 2).await;
    holding.commit().await.unwrap();
    [first.await.unwrap(), second.await.unwrap()]
}

#[sqlx::test(migrations = false)]
async fn an_acceptance_and_what_changes_the_property_wait_for_each_other(pool: PgPool) {
    let team = Team::new(&pool).await;
    let lia = team.customer(&team.of_caio, "Lia do Caio").await;
    // And what the other one answers when it comes after the acceptance.
    for (what, held, late) in [
        ("owners", PROPERTY, 409),
        ("rental", PROPERTY, 409),
        ("captor", PROPERTY, 409),
        ("removal", PROPERTY, 409),
        ("refusal", PROPERTY, 409),
        ("acceptance", PROPERTY, 409),
        ("origin", CUSTOMER, 409),
        ("merge", CUSTOMER, 200),
        ("erasure", CUSTOMER, 201),
    ] {
        for is_accepted_first in [true, false] {
            let rui = team.customer(&team.of_bia, "Rui da Bia").await;
            let kept = team.customer(&team.of_bia, "Rui de novo").await;
            let property = team.property("agency", team.bia_id, &[rui]).await;
            let request = team.asked(&team.of_bia, property, "captor").await;
            let origin = match what {
                "origin" => {
                    let uri = format!("/api/contacts/{rui}/ownership-requests");
                    let asked = team.call(&team.of_ana, "POST", &uri, json!({})).await;
                    assert_eq!(asked.0, 201, "{}", asked.1);
                    asked.1["data"]["id"].as_str().unwrap().to_owned()
                }
                _ => String::new(),
            };
            let version = "SELECT version FROM customers.contacts WHERE id = $1";
            let version = sqlx::query_scalar(version).bind(rui);
            let version: i64 = version.fetch_one(&pool).await.unwrap();

            let send = |session: &str, method: &'static str, uri: String, body: Value| {
                spawn(&team.router, session, method, uri, body)
            };
            let of_property = format!("/api/properties/{property}");
            let answer = |verb: &str| {
                let uri = format!("{request}/{verb}");
                send(&team.of_ana, "POST", uri, Value::Null)
            };
            let other = || match what {
                "owners" => {
                    let body = json!({ "version": 1, "contact_ids": [rui, lia] });
                    send(&team.of_ana, "PUT", format!("{of_property}/owners"), body)
                }
                "rental" => {
                    let terms = terms(&[&rui.to_string()], &lia.to_string(), 5);
                    let body = json!({ "property_version": 1, "terms": terms });
                    let uri = format!("{of_property}/rentals?action_id={}", Uuid::now_v7());
                    send(&team.of_ana, "POST", uri, body)
                }
                "captor" => {
                    let body = json!({ "version": 1, "member_id": team.caio_id });
                    send(&team.of_ana, "PUT", format!("{of_property}/captor"), body)
                }
                "removal" => {
                    let uri = format!("{of_property}?version=1");
                    send(&team.of_ana, "DELETE", uri, Value::Null)
                }
                "refusal" => answer("refuse"),
                "acceptance" => answer("accept"),
                "origin" => {
                    let uri = format!("/api/ownership-requests/{origin}/accept");
                    send(&team.of_bia, "POST", uri, json!({ "version": version }))
                }
                "merge" => {
                    let body = json!({ "version": 1, "other_id": rui, "other_version": 1 });
                    send(
                        &team.of_bia,
                        "POST",
                        format!("/api/contacts/{kept}/merge"),
                        body,
                    )
                }
                _ => tokio::spawn(erase(team.router.clone(), team.of_ana.clone(), rui)),
            };
            let accept = || answer("accept");
            let row = if held == PROPERTY { property } else { rui };
            let calls: [&dyn Fn() -> Call; 2] = match is_accepted_first {
                true => [&accept, &other],
                false => [&other, &accept],
            };
            let [first, second] = in_order(&pool, held, row, calls).await;
            assert!((200..300).contains(&first.0), "{what} {}", first.1);
            let expected = if is_accepted_first { late } else { 409 };
            assert_eq!(second.0, expected, "{what} {}", second.1);
            let is_changed = is_accepted_first || what == "acceptance";
            let side = if is_changed { "captor" } else { "agency" };
            assert_eq!(team.side(property).await, side, "{what}");
            team.check(what).await;
        }
    }
}

#[sqlx::test(migrations = false)]
async fn no_request_is_left_open_about_another_captor_or_a_removed_property(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    for (what, late) in [("captor", 404), ("removal", 409), ("request", 409)] {
        for is_asked_first in [true, false] {
            let property = team.property("agency", team.bia_id, &[rui]).await;
            let of_property = format!("/api/properties/{property}");
            let ask = |session: &str| {
                let uri = format!("{of_property}/side-requests");
                let body = json!({ "belongs_to": "captor" });
                spawn(&team.router, session, "POST", uri, body)
            };
            let by_bia = || ask(&team.of_bia);
            let other = || match what {
                "captor" => {
                    let body = json!({ "version": 1, "member_id": team.caio_id });
                    let uri = format!("{of_property}/captor");
                    spawn(&team.router, &team.of_ana, "PUT", uri, body)
                }
                "removal" => {
                    let uri = format!("{of_property}?version=1");
                    spawn(&team.router, &team.of_ana, "DELETE", uri, Value::Null)
                }
                _ => ask(&team.of_ana),
            };
            let calls: [&dyn Fn() -> Call; 2] = match is_asked_first {
                true => [&by_bia, &other],
                false => [&other, &by_bia],
            };
            let [first, second] = in_order(&pool, PROPERTY, property, calls).await;
            assert!((200..300).contains(&first.0), "{what} {}", first.1);
            if is_asked_first && what != "request" {
                assert!((200..300).contains(&second.0), "{what} {}", second.1);
            } else {
                assert_eq!(second.0, late, "{what} {}", second.1);
            }
            team.check(what).await;
            let requests = "SELECT status FROM properties.side_requests WHERE property_id = $1";
            let requests = sqlx::query_scalar(requests).bind(property);
            let requests: Vec<String> = requests.fetch_all(&pool).await.unwrap();
            let expected: &[&str] = match (what, is_asked_first) {
                ("request", _) => &["open"],
                (_, true) => &["cancelled"],
                (_, false) => &[],
            };
            assert_eq!(requests, expected, "{what}");
        }
    }
}
