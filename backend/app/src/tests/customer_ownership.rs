mod closing_owner_questions;
mod closing_questions;
mod departures;
mod erasure_items;
pub(super) mod erasure_requests;
mod owner_notices;
mod ownership_requests;

use std::collections::BTreeSet;

use super::*;

const PEOPLE: [(&str, &str, &str); 3] = [
    ("ana@example.com", "+5562900000001", "owner"),
    ("bia@example.com", "+5562900000002", "broker"),
    ("caio@example.com", "+5562900000003", "broker"),
];

pub(super) async fn agency(pool: &PgPool) -> (Uuid, [Person; 3]) {
    let workspace_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         VALUES ($1, 'Imobiliária Inventada', 'agency', 'cnpj', '11222333000181', now(), now())",
    )
    .bind(workspace_id)
    .execute(pool)
    .await
    .unwrap();
    let people = PEOPLE.map(|(email, _, _)| Person {
        email,
        user_id: Uuid::now_v7(),
        workspace_id,
    });
    for (person, (email, phone, role)) in people.iter().zip(PEOPLE) {
        sqlx::query(
            "INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, \
             email_verified_at, phone_verified_at, created_at, updated_at) \
             VALUES ($1, 'Pessoa Inventada', $2, $2, $3, $4, now(), now(), now(), now())",
        )
        .bind(person.user_id)
        .bind(email)
        .bind(phone)
        .bind(PASSWORD_HASH)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'agency', now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(workspace_id)
        .bind(person.user_id)
        .bind(role)
        .execute(pool)
        .await
        .unwrap();
    }
    // As the acceptance of the invitation does; the owner accepts nothing.
    sqlx::query(
        "INSERT INTO auth.rule_acceptances (id, workspace_id, member_id, workspace_name, \
         text_version, hold_days, accepted_at) \
         SELECT gen_random_uuid(), $1, id, 'Imobiliária Inventada', 1, 90, '2026-01-01' \
         FROM auth.members WHERE workspace_id = $1 AND role <> 'owner'",
    )
    .bind(workspace_id)
    .execute(pool)
    .await
    .unwrap();
    (workspace_id, people)
}

pub(super) async fn wait_for_a_lock(pool: &PgPool) {
    wait_for_locks(pool, 1).await;
}

pub(super) async fn wait_for_locks(pool: &PgPool, expected: i64) {
    for _ in 0..1_000 {
        let blocked: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if blocked >= expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("fewer than {expected} waited for a lock");
}

pub(super) async fn member_of(pool: &PgPool, person: &Person) -> Uuid {
    sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1")
        .bind(person.user_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[derive(Clone, Copy)]
struct Ids {
    contact: Uuid,
    other: Uuid,
    deal: Uuid,
    follow_up: Uuid,
    activity: Uuid,
    item: Uuid,
    file: Uuid,
    lead: Uuid,
    request: Uuid,
    erasure: Uuid,
}

impl Ids {
    fn of_nothing() -> Self {
        let id = Uuid::now_v7;
        Self {
            contact: id(),
            other: id(),
            deal: id(),
            follow_up: id(),
            activity: id(),
            item: id(),
            file: id(),
            lead: id(),
            request: id(),
            erasure: id(),
        }
    }
}

fn id_of(answer: &Value) -> Uuid {
    answer["data"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{answer}"))
        .parse()
        .unwrap()
}

pub(super) async fn register(
    router: &Router,
    session: &str,
    name: &str,
    ownership: Option<&str>,
) -> Uuid {
    let body = json!({ "name": name, "whatsapp": "62987654321", "ownership": ownership });
    let (status, answer) = call(router, session, "POST", "/api/contacts", body).await;
    assert_eq!(status, 201, "{answer}");
    id_of(&answer)
}

async fn customer_of(
    pool: &PgPool,
    router: &Router,
    session: &str,
    person: &Person,
    ownership: Option<&str>,
) -> Ids {
    let post = async |uri: &str, body| {
        let (status, answer) = call(router, session, "POST", uri, body).await;
        assert_eq!(status, 201, "{uri} {answer}");
        id_of(&answer)
    };
    let contact = register(router, session, "Cliente Reservado", ownership).await;
    let other = register(router, session, "Outro Reservado", ownership).await;
    let deal = json!({ "contact_id": contact, "property_title": "Casa Reservada" });
    let deal = post("/api/deals", deal).await;
    let follow_up = json!({
        "action": "Ligar", "due_on": "2027-01-10", "assignee_id": member_of(pool, person).await, "contact_id": contact,
    });
    let activity = json!({ "contact_id": contact, "kind": "note", "occurred_at": "2026-12-20T12:00:00Z", "text": "x" });
    let ids = Ids {
        contact,
        other,
        deal,
        follow_up: post("/api/follow-ups", follow_up).await,
        activity: post("/api/activities", activity).await,
        item: post(
            &format!("/api/deals/{deal}/checklist"),
            json!({ "text": "x" }),
        )
        .await,
        file: Uuid::now_v7(),
        lead: Uuid::now_v7(),
        request: Uuid::now_v7(),
        erasure: Uuid::now_v7(),
    };
    sqlx::query(
        "WITH file AS (INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, \
         storage_key, content_type, size_bytes, created_at, updated_at) \
         SELECT $1, workspace_id, id, 'cpf', 'cpf.pdf', 'contact-documents/x.pdf', 'application/pdf', 1, now(), now() \
         FROM customers.contacts WHERE id = $2) \
         INSERT INTO customers.leads (id, workspace_id, contact_id, deal_id, intent, received_at, created_at, updated_at) \
         SELECT $3, workspace_id, id, $4, 'buy', now(), now(), now() FROM customers.contacts WHERE id = $2",
    )
    .bind(ids.file)
    .bind(ids.contact)
    .bind(ids.lead)
    .bind(ids.deal)
    .execute(pool)
    .await
    .unwrap();
    ids
}

type Case = (&'static str, &'static str, String, Value);

fn cases(ids: Ids, own: Uuid, me: Uuid, stage: &Value) -> Vec<Case> {
    let Ids {
        contact,
        other,
        deal,
        follow_up,
        activity,
        item,
        file,
        lead,
        request,
        erasure,
    } = ids;
    let c = "/api/contacts/{id}";
    let d = "/api/deals/{id}";
    let task = |contact: Uuid, deal: Option<Uuid>| json!({ "action": "x", "due_on": "2027-01-10", "assignee_id": me, "contact_id": contact, "deal_id": deal });
    let note = json!({ "kind": "note", "occurred_at": "2026-12-20T12:00:00Z", "text": "x" });
    let with = |mut body: Value, key: &str, id: Uuid| {
        body[key] = json!(id);
        body
    };
    let versioned = |mut body: Value| {
        body["version"] = json!(1);
        body
    };
    let at = |path: &str, id: Uuid| path.replace("{id}", &id.to_string());
    let none = Value::Null;
    vec![
        ("GET", c, at(c, contact), none.clone()),
        (
            "GET",
            "/api/contacts/{id}/referral",
            at("/api/contacts/{id}/referral", contact),
            none.clone(),
        ),
        (
            "PUT",
            "/api/contacts/{id}/referral",
            at("/api/contacts/{id}/referral", contact),
            json!({ "referrer_id": own }),
        ),
        (
            "GET",
            "/api/contacts/{id}/property-search",
            at("/api/contacts/{id}/property-search", contact),
            none.clone(),
        ),
        (
            "PUT",
            "/api/contacts/{id}/property-search",
            at("/api/contacts/{id}/property-search", contact),
            json!({ "search": { "districts": [], "categories": [], "bedrooms_from": 1 } }),
        ),
        (
            "GET",
            "/api/contacts/{id}/matching-properties",
            at("/api/contacts/{id}/matching-properties", contact),
            none.clone(),
        ),
        (
            "POST",
            "/api/contacts/{id}/referral/remove",
            at("/api/contacts/{id}/referral/remove", contact),
            json!({ "reason": "x", "version": 1 }),
        ),
        (
            "PUT",
            "/api/contacts/{id}/referral/validity",
            at("/api/contacts/{id}/referral/validity", contact),
            json!({ "is_valid": true, "version": 1 }),
        ),
        (
            "GET",
            "/api/contacts/{id}/referrals-made",
            at("/api/contacts/{id}/referrals-made", contact),
            none.clone(),
        ),
        (
            "GET",
            "/api/contacts/{id}/arrival",
            at("/api/contacts/{id}/arrival", contact),
            none.clone(),
        ),
        (
            "POST",
            "/api/contacts/{id}/arrival/told",
            at("/api/contacts/{id}/arrival/told", contact),
            none.clone(),
        ),
        (
            "POST",
            "/api/contacts/{id}/arrival/reviewed",
            at("/api/contacts/{id}/arrival/reviewed", contact),
            none.clone(),
        ),
        (
            "GET",
            "/api/departure-preview/customers/{id}",
            at("/api/departure-preview/customers/{id}", contact),
            none.clone(),
        ),
        (
            "POST",
            "/api/contacts/{id}/ownership-requests",
            at("/api/contacts/{id}/ownership-requests", contact),
            json!({ "reason": "x" }),
        ),
        (
            "POST",
            "/api/contacts/{id}/erasure-requests",
            at("/api/contacts/{id}/erasure-requests", contact),
            json!({}),
        ),
        (
            "GET",
            "/api/contacts/{id}/erasure-items",
            at("/api/contacts/{id}/erasure-items", contact),
            none.clone(),
        ),
        (
            "POST",
            "/api/contacts/{id}/erasure-items",
            at("/api/contacts/{id}/erasure-items", contact),
            json!({ "current_password": "x" }),
        ),
        (
            "POST",
            "/api/erasure-requests/{id}/contest",
            at("/api/erasure-requests/{id}/contest", erasure),
            json!({ "reason": "x", "is_attached": true }),
        ),
        (
            "POST",
            "/api/erasure-requests/{id}/attachment",
            at("/api/erasure-requests/{id}/attachment", erasure),
            none.clone(),
        ),
        (
            "POST",
            "/api/erasure-requests/{id}/attachment/reveals",
            at("/api/erasure-requests/{id}/attachment/reveals", erasure),
            none.clone(),
        ),
        (
            "POST",
            "/api/erasure-requests/{id}/closing-answer",
            at("/api/erasure-requests/{id}/closing-answer", erasure),
            json!({ "keeps_data": true, "closing_ids": [] }),
        ),
        (
            "POST",
            "/api/erasure-requests/{id}/cancel",
            at("/api/erasure-requests/{id}/cancel", erasure),
            none.clone(),
        ),
        (
            "POST",
            "/api/ownership-requests/{id}/accept",
            at("/api/ownership-requests/{id}/accept", request),
            versioned(json!({})),
        ),
        (
            "POST",
            "/api/ownership-requests/{id}/refuse",
            at("/api/ownership-requests/{id}/refuse", request),
            none.clone(),
        ),
        (
            "POST",
            "/api/ownership-requests/{id}/cancel",
            at("/api/ownership-requests/{id}/cancel", request),
            none.clone(),
        ),
        (
            "PATCH",
            c,
            at(c, contact),
            versioned(json!({ "notes": "x" })),
        ),
        ("DELETE", c, at(c, contact), none.clone()),
        (
            "GET",
            "/api/contacts/{id}/anonymize",
            at("/api/contacts/{id}/anonymize", contact),
            none.clone(),
        ),
        (
            "POST",
            "/api/contacts/{id}/anonymize",
            at("/api/contacts/{id}/anonymize", contact),
            json!({ "name": "x" }),
        ),
        (
            "GET",
            "/api/contacts/{id}/restoration",
            at("/api/contacts/{id}/restoration", contact),
            none.clone(),
        ),
        (
            "POST",
            "/api/contacts/{id}/restoration",
            at("/api/contacts/{id}/restoration", contact),
            none.clone(),
        ),
        (
            "GET",
            "/api/contacts/{id}/consents",
            at("/api/contacts/{id}/consents", contact),
            none.clone(),
        ),
        (
            "PUT",
            "/api/contacts/{id}/assignee",
            at("/api/contacts/{id}/assignee", contact),
            versioned(json!({ "assignee_id": null })),
        ),
        (
            "POST",
            "/api/contacts/{id}/restore-data",
            at("/api/contacts/{id}/restore-data", contact),
            versioned(json!({ "block": "address" })),
        ),
        (
            "POST",
            "/api/contacts/{id}/ownership-review",
            at("/api/contacts/{id}/ownership-review", contact),
            json!({ "is_repeated": true }),
        ),
        (
            "POST",
            "/api/contacts/{id}/exports",
            at("/api/contacts/{id}/exports", contact),
            none.clone(),
        ),
        (
            "PATCH",
            "/api/contacts/{id}/labels",
            at("/api/contacts/{id}/labels", contact),
            json!({ "add": [], "remove": [] }),
        ),
        (
            "POST",
            "/api/contacts/{id}/merge",
            at("/api/contacts/{id}/merge", contact),
            versioned(json!({ "other_id": other, "other_version": 1 })),
        ),
        (
            "POST",
            "/api/contacts/{id}/merge",
            at("/api/contacts/{id}/merge", own),
            versioned(json!({ "other_id": contact, "other_version": 1 })),
        ),
        (
            "POST",
            "/api/contacts/{id}/merge-comparison",
            at("/api/contacts/{id}/merge-comparison", contact),
            versioned(json!({ "other_id": other, "other_version": 1 })),
        ),
        (
            "POST",
            "/api/contacts/{id}/merge-comparison",
            at("/api/contacts/{id}/merge-comparison", own),
            versioned(json!({ "other_id": contact, "other_version": 1 })),
        ),
        (
            "POST",
            "/api/contacts/{id}/reveals",
            at("/api/contacts/{id}/reveals", contact),
            json!({ "field": "document" }),
        ),
        (
            "GET",
            "/api/contacts/{id}/timeline",
            at("/api/contacts/{id}/timeline", contact),
            none.clone(),
        ),
        (
            "POST",
            "/api/deals",
            "/api/deals".into(),
            json!({ "contact_id": contact }),
        ),
        (
            "GET",
            "/api/deals",
            format!("/api/deals?contact_id={contact}"),
            none.clone(),
        ),
        ("GET", d, at(d, deal), none.clone()),
        (
            "PATCH",
            d,
            at(d, deal),
            versioned(json!({ "description": "x" })),
        ),
        ("DELETE", d, at(d, deal), none.clone()),
        (
            "GET",
            "/api/deals/{id}/checklist",
            at("/api/deals/{id}/checklist", deal),
            none.clone(),
        ),
        (
            "POST",
            "/api/deals/{id}/checklist",
            at("/api/deals/{id}/checklist", deal),
            json!({ "text": "x" }),
        ),
        (
            "PATCH",
            "/api/deals/{id}/checklist/{item_id}",
            format!("/api/deals/{deal}/checklist/{item}"),
            versioned(json!({ "done": true })),
        ),
        (
            "DELETE",
            "/api/deals/{id}/checklist/{item_id}",
            format!("/api/deals/{deal}/checklist/{item}"),
            none.clone(),
        ),
        (
            "POST",
            "/api/deals/{id}/close",
            at("/api/deals/{id}/close", deal),
            versioned(json!({ "sale_value_cents": 1 })),
        ),
        (
            "PATCH",
            "/api/deals/{id}/labels",
            at("/api/deals/{id}/labels", deal),
            json!({ "add": [], "remove": [] }),
        ),
        (
            "POST",
            "/api/deals/{id}/lose",
            at("/api/deals/{id}/lose", deal),
            versioned(json!({ "reason": "price" })),
        ),
        (
            "POST",
            "/api/deals/{id}/release",
            at("/api/deals/{id}/release", deal),
            versioned(json!({})),
        ),
        (
            "POST",
            "/api/deals/{id}/place",
            at("/api/deals/{id}/place", deal),
            versioned(json!({ "stage_id": stage, "place": "first" })),
        ),
        (
            "DELETE",
            "/api/deals/{id}/possible-duplicate",
            at("/api/deals/{id}/possible-duplicate", deal),
            none.clone(),
        ),
        (
            "POST",
            "/api/deals/{id}/reopen",
            at("/api/deals/{id}/reopen", deal),
            versioned(json!({ "reason": "x", "stage_id": stage })),
        ),
        (
            "GET",
            "/api/deals/{id}/timeline",
            at("/api/deals/{id}/timeline", deal),
            none.clone(),
        ),
        (
            "GET",
            "/api/follow-ups",
            format!("/api/follow-ups?contact_id={contact}"),
            none.clone(),
        ),
        (
            "GET",
            "/api/follow-ups",
            format!("/api/follow-ups?deal_id={deal}"),
            none.clone(),
        ),
        (
            "POST",
            "/api/follow-ups",
            "/api/follow-ups".into(),
            task(contact, None),
        ),
        (
            "POST",
            "/api/follow-ups",
            "/api/follow-ups".into(),
            task(contact, Some(deal)),
        ),
        (
            "PUT",
            "/api/follow-ups/{id}",
            at("/api/follow-ups/{id}", follow_up),
            task(own, None),
        ),
        (
            "DELETE",
            "/api/follow-ups/{id}",
            at("/api/follow-ups/{id}", follow_up),
            none.clone(),
        ),
        (
            "POST",
            "/api/follow-ups/{id}/complete",
            at("/api/follow-ups/{id}/complete", follow_up),
            json!({}),
        ),
        (
            "POST",
            "/api/activities",
            "/api/activities".into(),
            with(note.clone(), "contact_id", contact),
        ),
        (
            "POST",
            "/api/activities",
            "/api/activities".into(),
            with(note.clone(), "deal_id", deal),
        ),
        (
            "PUT",
            "/api/activities/{id}",
            at("/api/activities/{id}", activity),
            versioned(note.clone()),
        ),
        (
            "DELETE",
            "/api/activities/{id}",
            at("/api/activities/{id}", activity),
            none.clone(),
        ),
        (
            "POST",
            "/api/activities/{id}/answer",
            at("/api/activities/{id}/answer", activity),
            versioned(json!({ "action_id": Uuid::now_v7(), "status": "accepted" })),
        ),
        (
            "GET",
            "/api/contact-documents",
            format!("/api/contact-documents?contact_id={contact}"),
            none.clone(),
        ),
        (
            "GET",
            "/api/contact-documents",
            format!("/api/contact-documents?deal_id={deal}"),
            none.clone(),
        ),
        (
            "POST",
            "/api/contact-documents",
            format!("/api/contact-documents?kind=cpf&contact_id={contact}"),
            none.clone(),
        ),
        (
            "POST",
            "/api/contact-documents",
            format!("/api/contact-documents?kind=contract&deal_id={deal}"),
            none.clone(),
        ),
        (
            "DELETE",
            "/api/contact-documents/{id}",
            at("/api/contact-documents/{id}", file),
            none.clone(),
        ),
        (
            "POST",
            "/api/contact-documents/{id}/reveals",
            at("/api/contact-documents/{id}/reveals", file),
            none.clone(),
        ),
        (
            "POST",
            "/api/contact-documents/{id}/previews",
            at("/api/contact-documents/{id}/previews", file),
            none.clone(),
        ),
        (
            "PATCH",
            "/api/leads/{id}",
            at("/api/leads/{id}", lead),
            versioned(json!({ "message": "x" })),
        ),
    ]
}

const SEARCHES: [(&str, &str, &str); 18] = [
    ("GET", "/api/departure-preview", "/api/departure-preview"),
    (
        "GET",
        "/api/departure-preview/customers",
        "/api/departure-preview/customers?group=goes",
    ),
    ("GET", "/api/contacts/removed", "/api/contacts/removed"),
    ("GET", "/api/erasure-requests", "/api/erasure-requests"),
    ("GET", "/api/owner-notices", "/api/owner-notices"),
    ("GET", "/api/ownership-requests", "/api/ownership-requests"),
    ("GET", "/api/contacts", "/api/contacts?text=reservado"),
    ("GET", "/api/contacts/birthdays", "/api/contacts/birthdays"),
    (
        "GET",
        "/api/contacts/ownership-reviews",
        "/api/contacts/ownership-reviews",
    ),
    ("POST", "/api/contacts/matches", "/api/contacts/matches"),
    ("POST", "/api/contacts/searches", "/api/contacts/searches"),
    ("GET", "/api/deals", "/api/deals?customer=reservado"),
    ("GET", "/api/deals/board", "/api/deals/board"),
    ("GET", "/api/follow-ups", "/api/follow-ups"),
    ("GET", "/api/proposals/open", "/api/proposals/open"),
    ("GET", "/api/labels", "/api/labels"),
    ("GET", "/api/stages", "/api/stages"),
    ("GET", "/api/lead-forms", "/api/lead-forms"),
];

// Routes that carry nothing about one customer.
const ABOUT_NO_CUSTOMER: [&str; 17] = [
    "GET /api/contract-templates",
    "POST /api/contract-templates",
    "GET /api/contract-templates/{id}",
    "PUT /api/contract-templates/{id}",
    "DELETE /api/contract-templates/{id}",
    "POST /api/owner-notices/seen",
    "POST /api/contacts",
    "POST /api/labels",
    "PATCH /api/labels/{id}",
    "DELETE /api/labels/{id}",
    "POST /api/stages",
    "PUT /api/stages/order",
    "PATCH /api/stages/{id}",
    "DELETE /api/stages/{id}",
    "POST /api/lead-forms",
    "PATCH /api/lead-forms/{id}",
    "PUT /api/lead-forms/{id}/key",
];

// Proved in departures.rs: one side is the person who left, and the other owner and admin.
const OF_A_DEPARTURE: [&str; 18] = [
    // Proved in before_terms.rs: only what waits for the reader.
    "GET /api/me/requests-to-answer",
    "POST /api/departures/{id}/customers/search",
    "POST /api/departures/{id}/customers/{contact_id}/requests",
    "GET /api/broker-requests",
    "POST /api/broker-requests/{id}/answer",
    "POST /api/member-departures/search",
    "GET /api/member-departures/erasures-to-confirm",
    "POST /api/member-departures/{id}/customers/{contact_id}/requests",
    "GET /api/departures/{id}/requests",
    "POST /api/departures/{id}/requests/{request_id}/answer",
    "GET /api/departures",
    "GET /api/departures/{id}",
    "POST /api/departures/{id}/deals/{deal_id}/commission-answer",
    "POST /api/departures/{id}/deals/{deal_id}/contest",
    "GET /api/member-departures",
    "GET /api/member-departures/{id}",
    "POST /api/member-departures/{id}/deals/{deal_id}/commission",
    "POST /api/member-departures/{id}/deals/{deal_id}/contest-answer",
];

fn search_body(route: &str) -> Value {
    match route {
        "/api/contacts/matches" => {
            json!({ "name": "Cliente Reservado", "whatsapp": "62987654321" })
        }
        "/api/contacts/searches" => json!({ "document_or_whatsapp": "62987654321" }),
        _ => Value::Null,
    }
}

fn customer_routes() -> BTreeSet<String> {
    let doc = serde_json::to_value(customers::ApiDoc::openapi()).unwrap();
    doc["paths"]
        .as_object()
        .unwrap()
        .iter()
        .flat_map(|(path, operations)| {
            let methods = operations.as_object().unwrap().keys();
            methods.map(move |method| {
                let path = path.strip_prefix("/api").unwrap_or(path);
                format!("{} /api{path}", method.to_uppercase())
            })
        })
        .filter(|route| !route.contains("/public/"))
        .collect()
}

#[sqlx::test(migrations = false)]
async fn every_customer_route_hides_the_customer_of_another_broker(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    // Without properties in the agency, what a customer looks for would answer 404 to everybody.
    let config = AuthConfig {
        agency_properties_enabled: true,
        proposals_enabled: true,
        proposals_on_home_enabled: true,
        ..auth_config()
    };
    let router = properties::configured(&app, config);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let of_ana = ana.sign_in(&router).await;
    let own = register(&router, &of_caio, "Cliente do Caio", Some("me")).await;
    let (_, stages) = get_as(&router, &of_caio, "/api/stages").await;
    let own_deal = json!({ "contact_id": own });
    let (_, own_deal) = call(&router, &of_caio, "POST", "/api/deals", own_deal).await;
    let own_deal = id_of(&own_deal);
    let label = json!({ "name": "VIP", "color": "blue" });
    let (_, label) = call(&router, &of_ana, "POST", "/api/labels", label).await;
    let label = id_of(&label);
    let mut alone = std::collections::HashMap::new();
    for (method, route, uri) in SEARCHES {
        let (_, answer) = call(&router, &of_caio, method, uri, search_body(route)).await;
        alone.insert(uri, answer.to_string());
    }
    let mut hidden = customer_of(&pool, &router, &of_bia, &bia, Some("me")).await;
    let ask = format!("/api/contacts/{}/ownership-requests", hidden.contact);
    hidden.request = create(&router, &of_bia, &ask, json!({ "reason": "Reservado" })).await;
    let birthday = json!({ "version": 1, "birth_date": clock::business_date(clock::now()).to_string().replacen("20", "19", 1) });
    let contact = format!("/api/contacts/{}", hidden.contact);
    let (status, answer) = call(&router, &of_bia, "PATCH", &contact, birthday).await;
    assert_eq!(status, 200, "{answer}");
    let told = json!({ "profession": "Reservada" });
    let told = with_version(&router, &of_ana, &contact, told).await;
    let (status, answer) = call(&router, &of_ana, "PATCH", &contact, told).await;
    assert_eq!(status, 200, "{answer}");
    for uri in [contact, format!("/api/deals/{}", hidden.deal)] {
        let body = json!({ "add": [label], "remove": [] });
        let (status, answer) =
            call(&router, &of_bia, "PATCH", &format!("{uri}/labels"), body).await;
        assert_eq!(status, 200, "{answer}");
    }
    let fields = [
        ("reason", b"Reservado".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
        ("file", b"%PDF-1.7 pedido"),
    ];
    let asked = erasure_requests::ask_to_erase(&router, &of_ana, hidden.contact, &fields).await;
    hidden.erasure = id_of(&asked.1);
    let offer = json!({
        "deal_id": hidden.deal, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z",
        "text": "Condição reservada", "amount_cents": 40_000_000,
        "proposal": { "made_by": "buyer", "valid_until": null },
    });
    create(&router, &of_bia, "/api/activities", offer).await;
    for (method, route, uri) in SEARCHES {
        let (status, answer) = call(&router, &of_bia, method, uri, search_body(route)).await;
        let answer = answer.to_string();
        let is_same = answer == alone[uri];
        assert!(
            status != 200 || !is_same || ["/api/stages", "/api/lead-forms"].contains(&route),
            "{route} proves nothing"
        );
    }
    for path in ["property-search", "matching-properties"] {
        let uri = format!("/api/contacts/{}/{path}", hidden.contact);
        let (status, answer) = get_as(&router, &of_bia, &uri).await;
        assert_eq!(status, 200, "{path} proves nothing: {answer}");
    }
    let me = member_of(&pool, &caio).await;
    let stage = &stages["data"][0]["id"];
    let before: String = snapshot(&pool).await;

    let nothing = cases(Ids::of_nothing(), own, me, stage);
    let mut covered = BTreeSet::new();
    for (case, absent) in cases(hidden, own, me, stage).into_iter().zip(nothing) {
        let (method, route, uri, body) = case;
        let answer = attempt(&router, &of_caio, method, &uri, body).await;
        let expected = attempt(&router, &of_caio, method, &absent.2, absent.3).await;
        assert_eq!(answer, expected, "{method} {route}");
        let error = &answer.1["error"];
        let is_refused = match (answer.0, method) {
            (200, "GET") => answer.1["data"] == json!([]),
            (403, _) => {
                let ends = [
                    "/anonymize",
                    "/restoration",
                    "/exports",
                    "/assignee",
                    "/ownership-review",
                ];
                let manager_only = [
                    "/erasure-requests",
                    "/erasure-items",
                    "/attachment",
                    "/reveals",
                    "/previews",
                    "/closing-answer",
                    "/release",
                ];
                ends.iter()
                    .chain(&manager_only)
                    .any(|end| route.ends_with(end))
                    || route == "/api/erasure-requests/{id}/cancel"
            }
            (422, _) => ["contact_id", "deal_id"].contains(&error["field"].as_str().unwrap()),
            (status, _) => status == 404,
        };
        assert!(is_refused, "{method} {route} {} {error}", answer.0);
        assert!(
            !answer.1.to_string().contains("Reservad"),
            "{method} {route}"
        );
        covered.insert(format!("{method} {route}"));
    }
    let own_deal = format!("/api/deals/{own_deal}");
    for id in [Uuid::now_v7(), hidden.contact] {
        let parties =
            json!([{ "contact_id": own, "role": "buyer" }, { "contact_id": id, "role": "seller" }]);
        let body = json!({ "version": 1, "parties": parties });
        let answer = call(&router, &of_caio, "PATCH", &own_deal, body).await;
        assert_eq!(field_of(&answer), (422, Some("parties")), "{}", answer.1);
        let task = json!({
            "action": "x", "due_on": "2027-01-10", "assignee_id": me, "contact_id": id,
            "deal_id": own_deal.rsplit('/').next(),
        });
        let answer = call(&router, &of_caio, "POST", "/api/follow-ups", task).await;
        assert_eq!(field_of(&answer), (422, Some("contact_id")), "{}", answer.1);
    }
    let place = format!("{own_deal}/place");
    let mut refusals = Vec::new();
    for id in [Uuid::now_v7(), hidden.deal] {
        let body =
            json!({ "version": 1, "stage_id": stage, "place": "after", "after_deal_id": id });
        refusals.push(call(&router, &of_caio, "POST", &place, body).await);
    }
    assert_eq!(refusals[0].0, 409, "{}", refusals[0].1);
    assert_eq!(refusals[0], refusals[1]);
    for (method, route, uri) in SEARCHES {
        let (status, answer) = call(&router, &of_caio, method, uri, search_body(route)).await;
        assert!([200, 403].contains(&status), "{method} {route} {answer}");
        let answer = answer.to_string();
        for secret in [hidden.contact, hidden.other, hidden.deal, hidden.follow_up] {
            assert!(!answer.contains(&secret.to_string()), "{method} {route}");
        }
        assert_eq!(answer, alone[uri], "{method} {route}");
        assert!(!answer.contains("Reservad"), "{method} {route}");
        covered.insert(format!("{method} {route}"));
    }
    assert_eq!(snapshot(&pool).await, before);

    covered.extend(ABOUT_NO_CUSTOMER.map(String::from));
    covered.extend(OF_A_DEPARTURE.map(String::from));
    // Proved in property_match.rs and customer_visits.rs, where the agency has properties.
    covered.insert("GET /api/properties/{id}/matching-contacts".into());
    covered.insert("GET /api/properties/{id}/visits".into());
    let routes = customer_routes();
    assert!(routes.len() > 50, "{}", routes.len());
    assert_eq!(
        routes.difference(&covered).collect::<Vec<_>>(),
        Vec::<&String>::new()
    );

    for session in [&of_bia, &of_ana] {
        for (path, id) in [("contacts", hidden.contact), ("deals", hidden.deal)] {
            let (status, _) = get_as(&router, session, &format!("/api/{path}/{id}")).await;
            assert_eq!(status, StatusCode::OK);
        }
    }
}

async fn attempt(
    router: &Router,
    session: &str,
    method: &str,
    uri: &str,
    body: Value,
) -> (u16, Value) {
    if (method, uri.contains("?kind=")) != ("POST", true) {
        return call(router, session, method, uri, body).await;
    }
    let request = Request::post(uri)
        .header("x-file-name", "a.pdf")
        .header("sec-fetch-site", "same-origin")
        .header("cookie", session)
        .body(Body::from("%PDF-1.7 inventado"))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn snapshot(pool: &PgPool) -> String {
    sqlx::query_scalar(
        "SELECT concat_ws(' ', \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.contacts t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.deals t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.follow_ups t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.activities t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.deal_checklist_items t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.contact_documents t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.leads t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.ownership_requests t), \
         (SELECT string_agg(t::text, ' ' ORDER BY contact_id) FROM customers.property_searches t))",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn an_individual_account_keeps_everything_open_and_records_no_ownership(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let refused = json!({ "name": "Ana I.", "whatsapp": "62987654321", "ownership": "me" });
    let (status, answer) = call(&router, &session, "POST", "/api/contacts", refused).await;
    assert_eq!(
        (status, &answer["error"]["field"]),
        (422, &json!("ownership"))
    );
    let body = json!({ "name": "Ana I.", "whatsapp": "62987654321", "city": "Goiânia" });
    let (status, contact) = call(&router, &session, "POST", "/api/contacts", body).await;
    assert_eq!(status, 201, "{contact}");
    let contact = id_of(&contact);
    let (_, deal) = call(
        &router,
        &session,
        "POST",
        "/api/deals",
        json!({ "contact_id": contact }),
    )
    .await;
    let deal = id_of(&deal);
    let uri = format!("/api/contacts/{contact}");
    for body in [
        json!({ "version": 1, "rg": "1234567" }),
        json!({ "version": 2, "rg": null, "city": null }),
    ] {
        let (status, answer) = call(&router, &session, "PATCH", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
    }

    let ids = customer_of(&pool, &router, &session, &ana, None).await;
    let (_, stages) = get_as(&router, &session, "/api/stages").await;
    let me = member_of(&pool, &ana).await;
    let mut reads = cases(ids, contact, me, &stages["data"][0]["id"]);
    // This customer was not removed: there is nothing to restore.
    reads.retain(|case| case.0 == "GET" && !case.1.ends_with("/restoration"));
    assert!(reads.len() >= 10, "{}", reads.len());
    for role in ["owner", "admin", "assistant", "finance", "broker"] {
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(ana.user_id)
            .execute(&pool)
            .await
            .unwrap();
        let session = ana.sign_in(&router).await;
        for (_, route, uri, _) in &reads {
            let (status, shown) = get_as(&router, &session, uri).await;
            if role == "finance" || route.starts_with("/api/departure-preview") {
                assert_eq!(status, StatusCode::FORBIDDEN, "{role} {route}");
                continue;
            }
            let is_restricted = ["/anonymize", "/erasure-items", "/contact-documents"]
                .iter()
                .any(|end| route.ends_with(end));
            assert!(
                status == StatusCode::OK || (is_restricted && status == StatusCode::FORBIDDEN),
                "{role} {route} {status}"
            );
            if route.ends_with("/erasure-items") {
                assert_eq!(status, StatusCode::FORBIDDEN, "{role} {route}");
            }
            assert!(
                shown["data"] != json!([])
                    || route.ends_with("/consents")
                    || route.ends_with("/referrals-made")
                    || route.ends_with("/matching-properties")
                    || uri.contains("?deal_id="),
                "{role} {route} is empty"
            );
            let shown = shown.to_string();
            for field in [
                "\"origin\"",
                "\"access\"",
                "\"kept_values\"",
                "\"ownership_requests\"",
            ] {
                assert!(!shown.contains(field), "{role} {route} {field}");
            }
        }
        let items = format!("{uri}/erasure-items");
        let body = json!({ "current_password": PASSWORD });
        let (status, answer) = call(&router, &session, "POST", &items, body).await;
        assert_eq!(status, 403, "{role} {answer}");
        if role == "finance" {
            continue;
        }
        for path in [uri.clone(), format!("/api/deals/{deal}")] {
            let (status, shown) = get_as(&router, &session, &path).await;
            assert_eq!(status, StatusCode::OK, "{role} {path}");
            let shown = shown.to_string();
            for field in [
                "\"origin\"",
                "\"access\"",
                "\"kept_values\"",
                "\"ownership_requests\"",
            ] {
                assert!(!shown.contains(field), "{role} {path} {field}");
            }
        }
    }
    let session = ana.sign_in(&router).await;
    let as_broker = async |method: &str, uri: &str, body: Value, expected: u16| {
        let (status, answer) = call(&router, &session, method, uri, body).await;
        assert_eq!(status, expected, "{method} {uri} {answer}");
        answer
    };
    let new = json!({ "name": "Do corretor", "whatsapp": "62987654321" });
    let new = id_of(&as_broker("POST", "/api/contacts", new, 201).await);
    let foreign = json!({ "version": 3, "notes": "Conta inteira", "city": "Anápolis" });
    as_broker("PATCH", &uri, foreign, 200).await;
    let foreign = json!({ "version": 4, "city": null });
    as_broker("PATCH", &uri, foreign, 200).await;
    let own = id_of(&as_broker("POST", "/api/deals", json!({ "contact_id": new }), 201).await);
    let own = format!("/api/deals/{own}");
    let nobody = json!({ "version": 1, "assignee_ids": [] });
    as_broker("PATCH", &own, nobody, 200).await;
    let task =
        json!({ "action": "x", "due_on": "2027-01-10", "assignee_id": me, "contact_id": new });
    as_broker("POST", "/api/follow-ups", task, 201).await;
    let merge = format!("/api/contacts/{contact}/merge");
    let other = json!({ "version": 5, "other_id": new, "other_version": 1 });
    as_broker("POST", &merge, other.clone(), 403).await;
    let created = json!({ "name": "Pela ficha", "whatsapp": "62987654321" });
    as_broker("POST", "/api/deals", created, 201).await;
    sqlx::query("UPDATE auth.members SET role = 'owner' WHERE user_id = $1")
        .bind(ana.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let session = ana.sign_in(&router).await;
    let (status, answer) = call(&router, &session, "POST", &merge, other).await;
    assert_eq!(status, 200, "{answer}");
    let written: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM customers.contact_data_facts) \
         + (SELECT count(*) FROM customers.contacts WHERE num_nonnulls(ownership, owner_member_id, assignee_member_id) > 0)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(written, 0);
}

fn field_of(answer: &(u16, Value)) -> (u16, Option<&str>) {
    (answer.0, answer.1["error"]["field"].as_str())
}

#[sqlx::test(migrations = false)]
async fn a_correction_keeps_what_the_broker_brought_and_nobody_else_empties_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let body = json!({
        "name": "Cliente", "whatsapp": "62987654321", "ownership": "me", "city": "Goiânia",
        "document": { "type": "cpf", "value": "52998224725" }, "profession": "Arquiteta",
    });
    let (status, contact) = call(&router, &of_bia, "POST", "/api/contacts", body.clone()).await;
    assert_eq!(status, 201, "{contact}");
    let contact = id_of(&contact);
    let uri = format!("/api/contacts/{contact}");
    let patch =
        async |session: &str, body: Value| call(&router, session, "PATCH", &uri, body).await;

    let corrected = patch(&of_ana, json!({ "version": 1, "city": "Anápolis" })).await;
    assert_eq!(corrected.0, 200, "{}", corrected.1);
    let (_, shown) = get_as(&router, &of_bia, &uri).await;
    let origin = &shown["data"]["origin"];
    assert_eq!(origin["ownership"], "broker");
    assert_eq!(origin["owner_id"].as_str().unwrap().len(), 36);
    assert_eq!(origin["changed_by_others"][0]["block"], "address");
    assert!(!origin.to_string().contains("Goiânia"));
    let (_, shown) = get_as(&router, &of_ana, &uri).await;
    assert_eq!(shown["data"]["origin"]["changed_by_others"], json!([]));

    let (status, export) = call(
        &router,
        &of_ana,
        "POST",
        &format!("{uri}/exports"),
        json!({}),
    )
    .await;
    assert_eq!(status, 200, "{export}");
    assert_eq!(export["data"]["kept_values"][0]["value"]["city"], "Goiânia");

    for emptied in [
        json!({ "profession": null }),
        json!({ "document": null }),
        json!({ "city": null }),
    ] {
        let mut body = emptied.clone();
        body["version"] = json!(2);
        assert_eq!(patch(&of_ana, body).await.0, 409, "{emptied}");
    }
    let stored: Vec<(String, Option<Vec<u8>>)> = sqlx::query_as(
        "SELECT block, kept_value FROM customers.contact_data_facts WHERE contact_id = $1 ORDER BY block, recorded_at",
    )
    .bind(contact)
    .fetch_all(&pool)
    .await
    .unwrap();
    let blocks: Vec<&str> = stored.iter().map(|(block, _)| block.as_str()).collect();
    assert_eq!(
        blocks,
        [
            "address",
            "address",
            "document",
            "name",
            "profession",
            "whatsapp"
        ]
    );
    let kept = stored[0].1.as_ref().unwrap();
    assert!(!String::from_utf8_lossy(kept).contains("nia"));

    let emptied = patch(
        &of_bia,
        json!({ "version": 2, "profession": null, "city": null }),
    )
    .await;
    assert_eq!(emptied.0, 200, "{}", emptied.1);

    let taken = call(&router, &of_bia, "POST", "/api/contacts", body.clone()).await;
    assert_eq!(field_of(&taken), (422, Some("document")));
    let mut unknown = body.clone();
    unknown["document"]["value"] = json!("11144477735");
    let [mine, nobody] = [body, unknown].map(|body| {
        let (router, session) = (router.clone(), of_caio.clone());
        async move { call(&router, &session, "POST", "/api/contacts", body).await }
    });
    let ((mine, mut first), (nobody, mut second)) = (mine.await, nobody.await);
    assert_eq!((mine, nobody), (201, 201), "{first} {second}");
    for answer in [&mut first, &mut second] {
        let data = answer["data"].as_object_mut().unwrap();
        data.remove("id");
        data.remove("document");
    }
    assert_eq!(first, second);
}

#[sqlx::test(migrations = false)]
async fn who_only_attends_never_learns_that_a_colleague_has_a_document(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let cpf = |number: &str| json!({ "type": "cpf", "value": number });
    let [of_colleague, of_agency, of_nobody] = ["52998224725", "11144477735", "39053344705"];
    for (session, ownership, number) in [
        (&of_bia, "me", of_colleague),
        (&of_ana, "agency", of_agency),
    ] {
        let body = json!({
            "name": "Outro", "whatsapp": "62987654321", "ownership": ownership,
            "document": cpf(number),
        });
        create(&router, session, "/api/contacts", body).await;
    }
    let attended = async |session: &str, ownership: &str| {
        let contact = register(&router, session, "Cliente", Some(ownership)).await;
        let uri = format!("/api/contacts/{contact}");
        let assign = json!({ "assignee_id": member_of(&pool, &caio).await });
        let assign = with_version(&router, &of_ana, &uri, assign).await;
        let assignee = format!("{uri}/assignee");
        let (status, answer) = call(&router, &of_ana, "PUT", &assignee, assign).await;
        assert_eq!(status, 200, "{answer}");
        uri
    };
    let patch = async |session: &str, uri: &str, changes: Value| {
        let changes = with_version(&router, session, uri, changes).await;
        call(&router, session, "PATCH", uri, changes).await
    };

    let events = async |uri: &str| {
        let sql = "SELECT count(*) FROM kernel.outbox WHERE payload->>'entity_id' = $1";
        let id = uri.rsplit('/').next().unwrap();
        let events: i64 = sqlx::query_scalar(sql)
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        events
    };

    let uri = attended(&of_bia, "me").await;
    for filled in [
        None,
        Some((&of_bia, "15350946056")),
        Some((&of_ana, "12345678909")),
    ] {
        if let Some((session, number)) = filled {
            let (status, answer) = patch(session, &uri, json!({ "document": cpf(number) })).await;
            assert_eq!(status, 200, "{answer}");
        }
        let published = events(&uri).await;
        let mut answers = Vec::new();
        for number in [of_colleague, of_agency, of_nobody] {
            answers.push(patch(&of_caio, &uri, json!({ "document": cpf(number) })).await);
        }
        answers.push(
            patch(
                &of_caio,
                &uri,
                json!({ "document": cpf(of_colleague), "city": "Goiânia" }),
            )
            .await,
        );
        let company = json!({ "contact_type": "company", "document": null });
        answers.push(patch(&of_caio, &uri, company).await);
        if filled.is_some() {
            answers.push(patch(&of_caio, &uri, json!({ "document": null })).await);
        }
        assert_eq!(
            events(&uri).await,
            published,
            "a refusal leaves no record of the number"
        );
        let first = answers[0].clone();
        assert_eq!(
            (first.0, &first.1["error"]["code"]),
            (409, &json!("refused"))
        );
        assert!(answers.iter().all(|answer| *answer == first), "{answers:?}");
    }
    let same = json!({ "document": cpf("12345678909"), "city": "Goiânia" });
    let (status, answer) = patch(&of_caio, &uri, same).await;
    assert_eq!(
        status, 200,
        "saving the same number is not a change: {answer}"
    );

    let uri = attended(&of_bia, "me").await;
    let rest = json!({
        "rg": "1234567", "zip_code": "74000000", "street": "Rua das Flores", "number": "10",
        "district": "Centro", "city": "Goiânia", "state": "GO",
    });
    let (status, answer) = patch(&of_bia, &uri, rest).await;
    assert_eq!(status, 200, "{answer}");
    let contact = uri.rsplit('/').next().unwrap();
    let sale = json!({ "contact_id": contact, "property_title": "Casa Inventada" });
    let sale = create(&router, &of_bia, "/api/deals", sale).await;
    let sale_uri = format!("/api/deals/{sale}");
    let people = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let share = json!({ "assignee_ids": people });
    let (status, answer) = patch(&of_bia, &sale_uri, share).await;
    assert_eq!(status, 200, "{answer}");
    let close = json!({
        "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-12-20",
    });
    let body = with_version(&router, &of_caio, &sale_uri, close.clone()).await;
    let close_uri = format!("{sale_uri}/close");
    let (status, answer) = call(&router, &of_caio, "POST", &close_uri, body).await;
    let missing = &answer["error"]["missing"]["contacts"][0]["fields"];
    assert_eq!((status, missing), (422, &json!(["document"])), "{answer}");
    let document = json!({ "document": cpf(of_nobody) });
    let (status, answer) = patch(&of_caio, &uri, document.clone()).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    sqlx::query("UPDATE auth.members SET role = 'admin' WHERE user_id = $1")
        .bind(ana.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let of_admin = ana.sign_in(&router).await;
    let (status, answer) = patch(&of_admin, &uri, document).await;
    assert_eq!(status, 200, "{answer}");
    on_deal(&router, &of_caio, sale, "close", close).await;

    let of_house = attended(&of_ana, "agency").await;
    let (status, answer) = patch(
        &of_caio,
        &of_house,
        json!({ "document": cpf(of_colleague) }),
    )
    .await;
    assert_eq!(status, 200, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn the_same_broker_never_registers_one_cpf_twice_even_at_the_same_time(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [_, bia, _]) = agency(&pool).await;
    let session = bia.sign_in(&router).await;
    for ownership in ["me", "agency"] {
        let body = json!({
            "name": "Cliente", "whatsapp": "62987654321", "ownership": ownership,
            "document": { "type": "cpf", "value": "52998224725" },
        });
        let (one, two) = tokio::join!(
            call(&router, &session, "POST", "/api/contacts", body.clone()),
            call(&router, &session, "POST", "/api/contacts", body.clone()),
        );
        let mut answers = [field_of(&one), field_of(&two)];
        answers.sort();
        assert_eq!(
            answers,
            [(201, None), (422, Some("document"))],
            "{ownership}"
        );
        let other = register(&router, &session, "Outro", Some(ownership)).await;
        let uri = format!("/api/contacts/{other}");
        let mut body = body;
        body["document"]["value"] = json!("11144477735");
        let edit = json!({ "version": 1, "document": body["document"] });
        let (edited, registered) = tokio::join!(
            call(&router, &session, "PATCH", &uri, edit),
            call(&router, &session, "POST", "/api/contacts", body),
        );
        let mut answers = [field_of(&edited), field_of(&registered)];
        answers.sort();
        assert!([200, 201].contains(&answers[0].0), "{answers:?}");
        assert_eq!(answers[1], (422, Some("document")), "{ownership}");
    }
}

#[sqlx::test(migrations = false)]
async fn what_the_broker_brought_is_not_merged_emptied_or_left_by_others(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let ids = customer_of(&pool, &router, &of_bia, &bia, Some("me")).await;
    let of_agency = register(&router, &of_ana, "Cliente da casa", Some("agency")).await;
    let other = json!({ "version": 1, "other_id": of_agency, "other_version": 1 });
    let merge = format!("/api/contacts/{}/merge", ids.contact);
    let (status, answer) = call(&router, &of_ana, "POST", &merge, other).await;
    assert_eq!(status, 409, "{answer}");
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.ends_with("Mantenha os dois."), "{message}");
    let own = json!({ "version": 1, "other_id": ids.other, "other_version": 1 });
    let (status, answer) = call(&router, &of_bia, "POST", &merge, own).await;
    assert_eq!(status, 200, "{answer}");

    sqlx::query(
        "UPDATE customers.contact_documents SET sender_member_id = \
         (SELECT owner_member_id FROM customers.contacts WHERE id = $2) WHERE id = $1",
    )
    .bind(ids.file)
    .bind(ids.contact)
    .execute(&pool)
    .await
    .unwrap();
    let file = format!("/api/contact-documents/{}", ids.file);
    assert_eq!(
        call(&router, &of_ana, "DELETE", &file, Value::Null).await.0,
        409
    );
    assert_eq!(
        call(&router, &of_bia, "DELETE", &file, Value::Null).await.0,
        200
    );

    let nobody = "/api/follow-ups?assignee=nobody";
    let (_, before) = get_as(&router, &of_ana, nobody).await;
    assert_eq!(before["data"], json!([]));
    sqlx::query("UPDATE customers.follow_ups SET assignee_id = $1 WHERE id = $2")
        .bind(caio.user_id)
        .bind(ids.follow_up)
        .execute(&pool)
        .await
        .unwrap();
    let (_, after) = get_as(&router, &of_ana, nobody).await;
    assert_eq!(after["data"][0]["id"], json!(ids.follow_up));

    let deal = format!("/api/deals/{}", ids.deal);
    let leave = json!({ "version": 1, "assignee_ids": [] });
    assert_eq!(call(&router, &of_bia, "PATCH", &deal, leave).await.0, 409);

    let mut task = json!({
        "action": "Visitar", "due_on": "2027-01-10", "assignee_id": member_of(&pool, &caio).await, "contact_id": ids.contact,
    });
    let refused = call(&router, &of_bia, "POST", "/api/follow-ups", task.clone()).await;
    assert_eq!(field_of(&refused), (422, Some("assignee_id")));
    let message = "Esta pessoa não vê este cliente. Escolha outra.";
    assert_eq!(refused.1["error"]["message"], message);
    let mut of_deal = task.clone();
    of_deal["deal_id"] = json!(ids.deal);
    let refused = call(&router, &of_bia, "POST", "/api/follow-ups", of_deal).await;
    let message = "Esta pessoa não é responsável por este negócio. Escolha outra.";
    assert_eq!(refused.1["error"]["message"], message);
    task["assignee_id"] = json!(member_of(&pool, &ana).await);
    assert_eq!(
        call(&router, &of_bia, "POST", "/api/follow-ups", task)
            .await
            .0,
        201
    );

    let share = json!({ "version": 1, "assignee_ids": [member_of(&pool, &bia).await, member_of(&pool, &caio).await] });
    let (status, answer) = call(&router, &of_bia, "PATCH", &deal, share).await;
    assert_eq!(status, 200, "{answer}");
    let (status, shared) = get_as(&router, &of_caio, &deal).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shared["data"]["parties"][0]["access"], "deal");
    let contact = format!("/api/contacts/{}", ids.contact);
    let (status, _) = get_as(&router, &of_caio, &contact).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn finance_names_the_deal_only_to_who_sees_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let session = bia.sign_in(&router).await;
    let ids = customer_of(&pool, &router, &session, &bia, Some("me")).await;
    let agency_actor = |person: &Person, permissions: &[&str]| {
        let permissions = permissions.iter().map(|value| value.to_string()).collect();
        Actor::new(person.user_id, workspace_id, permissions, Channel::Web)
            .in_agency(Uuid::now_v7())
    };
    let of_broker = ["customer:read"];
    let of_owner = ["customer:read", "customer:read_all"];
    for (person, permissions, named) in [
        (&ana, &of_owner[..], true),
        (&bia, &of_broker[..], true),
        (&caio, &of_broker[..], false),
    ] {
        let actor = agency_actor(person, permissions);
        let names = customers::deal_names(&app, &actor, &[ids.deal])
            .await
            .unwrap();
        assert_eq!(names.len(), usize::from(named));
        if named {
            assert_eq!(names[0].buyer_name.as_deref(), Some("Cliente Reservado"));
        }
    }
    let individual = Actor::new(caio.user_id, workspace_id, Vec::new(), Channel::Web);
    let names = customers::deal_names(&app, &individual, &[ids.deal])
        .await
        .unwrap();
    assert_eq!(names[0].property_title.as_deref(), Some("Casa Reservada"));
    assert_eq!(names[0].buyer_name, None);
}

#[sqlx::test(migrations = false)]
async fn a_merge_never_names_a_hidden_deal_nor_loses_who_attends_the_customer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let one = register(&router, &of_bia, "Cliente A", Some("me")).await;
    let two = register(&router, &of_bia, "Cliente B", Some("me")).await;
    let deal = json!({ "contact_id": one, "property_title": "Casa Secreta" });
    let (_, deal) = call(&router, &of_ana, "POST", "/api/deals", deal).await;
    let deal = id_of(&deal);
    let parties =
        json!([{ "contact_id": one, "role": "buyer" }, { "contact_id": two, "role": "seller" }]);
    let (status, answer) = call(
        &router,
        &of_ana,
        "PATCH",
        &format!("/api/deals/{deal}"),
        json!({ "version": 1, "parties": parties }),
    )
    .await;
    assert_eq!(status, 200, "{answer}");
    let merge = format!("/api/contacts/{one}/merge");
    let body = json!({ "version": 1, "other_id": two, "other_version": 1 });
    let (status, answer) = call(&router, &of_bia, "POST", &merge, body.clone()).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    let answer = answer.to_string();
    assert!(
        !answer.contains("Secreta") && !answer.contains(&deal.to_string()),
        "{answer}"
    );
    let (status, answer) = call(&router, &of_ana, "POST", &merge, body).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (422, &json!("opposite_sides"))
    );

    let lead = register(&router, &of_ana, "Lead do site", Some("agency")).await;
    let attended = register(&router, &of_bia, "Lead do site", Some("agency")).await;
    sqlx::query("UPDATE customers.contacts SET assignee_member_id = NULL WHERE id = $1")
        .bind(lead)
        .execute(&pool)
        .await
        .unwrap();
    let body = json!({ "version": 1, "other_id": attended, "other_version": 1 });
    let merge = format!("/api/contacts/{lead}/merge");
    let (status, answer) = call(&router, &of_ana, "POST", &merge, body).await;
    assert_eq!(status, 200, "{answer}");
    let (status, _) = get_as(&router, &of_bia, &format!("/api/contacts/{lead}")).await;
    assert_eq!(status, StatusCode::OK);
    let audited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kernel.outbox WHERE payload->>'entity_id' = $1 \
         AND payload->'changes'->>'merged_contact_id' = $2 AND payload->'changes'->>'assignee_member_id' = $3",
    )
    .bind(lead.to_string())
    .bind(attended.to_string())
    .bind(member_of(&pool, &bia).await.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);

    let with_document = json!({
        "name": "Com CPF", "whatsapp": "62987654321", "ownership": "agency",
        "document": { "type": "cpf", "value": "52998224725" },
    });
    let mut ids = Vec::new();
    for session in [&of_bia, &of_ana] {
        let body = with_document.clone();
        let (status, answer) = call(&router, session, "POST", "/api/contacts", body).await;
        assert_eq!(status, 201, "{answer}");
        ids.push(id_of(&answer));
    }
    sqlx::query("UPDATE customers.contacts SET assignee_member_id = NULL WHERE id = $1")
        .bind(ids[1])
        .execute(&pool)
        .await
        .unwrap();
    let attended = register(&router, &of_bia, "Com CPF", Some("agency")).await;
    let body = json!({ "version": 1, "other_id": attended, "other_version": 1 });
    let merge = format!("/api/contacts/{}/merge", ids[1]);
    let refused = call(&router, &of_ana, "POST", &merge, body).await;
    assert_eq!(field_of(&refused), (422, Some("document")), "{}", refused.1);
}

#[sqlx::test(migrations = false)]
async fn a_comparison_is_refused_like_the_merge_and_tells_no_guess(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let with_document = async |ownership: &str, number: &str| {
        let body = json!({
            "name": "Com CPF", "whatsapp": "62987654321", "ownership": ownership,
            "document": { "type": "cpf", "value": number },
        });
        let (status, answer) = call(&router, &of_bia, "POST", "/api/contacts", body).await;
        assert_eq!(status, 201, "{answer}");
        id_of(&answer)
    };
    let attended = with_document("agency", "52998224725").await;
    let also_attended = register(&router, &of_bia, "Da casa", Some("agency")).await;
    let guess = with_document("me", "11144477735").await;
    let own = register(&router, &of_bia, "Trazido", Some("me")).await;
    let ask = async |session: &str, action: &str, one: Uuid, other: Uuid| {
        let uri = format!("/api/contacts/{one}/{action}");
        let body = json!({ "version": 1, "other_id": other, "other_version": 1 });
        call(&router, session, "POST", &uri, body).await
    };
    for (session, other, expected) in [
        (&of_bia, guess, 409),
        (&of_ana, guess, 409),
        (&of_bia, also_attended, 403),
    ] {
        let compared = ask(session, "merge-comparison", attended, other).await;
        assert_eq!(compared.0, expected, "{}", compared.1);
        assert!(compared.1["data"].is_null(), "{}", compared.1);
        assert_eq!(compared, ask(session, "merge", attended, other).await);
    }
    let (status, answer) = ask(&of_bia, "merge-comparison", guess, own).await;
    assert_eq!((status, &answer["data"]["different"]), (200, &json!([])));
}

#[sqlx::test(migrations = false)]
async fn a_deal_opens_only_itself_and_a_customer_only_the_deals_the_broker_sees(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let [of_ana_id, of_bia_id, of_caio_id] = [
        member_of(&pool, &ana).await,
        member_of(&pool, &bia).await,
        member_of(&pool, &caio).await,
    ];
    let api = async |session: &str, method: &str, uri: &str, body: Value, expected: u16| {
        let (status, answer) = attempt(&router, session, method, uri, body).await;
        assert_eq!(status, expected, "{method} {uri} {answer}");
        answer
    };
    let contact = json!({
        "name": "Cliente", "whatsapp": "62987654321", "ownership": "me", "email": "sigilo@example.com",
        "document": { "type": "cpf", "value": "52998224725" }, "birth_date": "1980-05-17",
        "city": "Cidade Sigilosa", "street": "Rua Sigilosa", "notes": "Nota sigilosa",
    });
    let contact = id_of(&api(&of_bia, "POST", "/api/contacts", contact, 201).await);
    let deal = json!({ "contact_id": contact, "property_title": "Casa" });
    let deal = id_of(&api(&of_bia, "POST", "/api/deals", deal, 201).await);
    let uri = format!("/api/deals/{deal}");
    let share =
        json!({ "version": 1, "assignee_ids": [of_bia_id, of_caio_id], "value_cents": 100 });
    api(&of_bia, "PATCH", &uri, share, 200).await;

    let shown = api(&of_caio, "GET", &uri, Value::Null, 200).await;
    let party = &shown["data"]["parties"][0];
    assert_eq!(
        (&party["access"], &party["name"]),
        (&json!("deal"), &json!("Cliente"))
    );
    let deals_of_contact = format!("/api/deals?contact_id={contact}");
    let listed = api(&of_caio, "GET", &deals_of_contact, Value::Null, 200).await;
    assert_eq!(listed["data"][0]["contact_role"], "buyer", "{listed}");
    assert_eq!(listed["data"][0]["contact_role"], party["role"]);
    let text = shown.to_string().to_lowercase();
    // Whole values: a few digits also turn up inside an id or a time.
    for secret in [
        "sigil",
        "52998224725",
        "529.982.247-25",
        "1980-05-17",
        "17/05/1980",
        "\"document\":",
        "\"birth_date\":",
        "\"ending\"",
    ] {
        assert!(!text.contains(secret), "{secret}: {shown}");
    }
    let close = json!({ "version": 2, "sale_value_cents": 100 });
    let close_uri = format!("{uri}/close");
    let refused = api(&of_caio, "POST", &close_uri, close.clone(), 422).await;
    let missing = &refused["error"]["missing"]["contacts"][0]["fields"];
    assert_eq!(missing, &json!(["restricted"]), "{refused}");
    let refused = api(&of_bia, "POST", &close_uri, close, 422).await;
    let missing = refused["error"]["missing"]["contacts"][0]["fields"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        !missing.is_empty() && !missing.contains(&json!("restricted")),
        "{refused}"
    );

    let task = |assignee: Uuid, deal: Option<Uuid>| json!({ "action": "Ligar", "due_on": "2027-01-10", "assignee_id": assignee, "contact_id": contact, "deal_id": deal });
    let own = id_of(
        &api(
            &of_caio,
            "POST",
            "/api/follow-ups",
            task(of_caio_id, Some(deal)),
            201,
        )
        .await,
    );
    let alone = api(
        &of_caio,
        "POST",
        "/api/follow-ups",
        task(of_caio_id, None),
        422,
    )
    .await;
    assert_eq!(alone["error"]["field"], "contact_id");
    let upload = format!("/api/contact-documents?kind=other&contact_id={contact}&deal_id={deal}");
    api(&of_caio, "POST", &upload, Value::Null, 201).await;

    let elsewhere = json!({ "name": "Do Caio", "whatsapp": "62987654322", "ownership": "me" });
    let elsewhere = id_of(&api(&of_caio, "POST", "/api/deals", elsewhere, 201).await);
    let elsewhere = format!("/api/deals/{elsewhere}");
    let refused = api(
        &of_caio,
        "POST",
        "/api/deals",
        json!({ "contact_id": contact }),
        422,
    )
    .await;
    assert_eq!(refused["error"]["field"], "contact_id");
    let shown = api(&of_caio, "GET", &elsewhere, Value::Null, 200).await;
    let buyer = &shown["data"]["parties"][0]["contact_id"];
    let parties = json!([{ "contact_id": buyer, "role": "buyer" }, { "contact_id": contact, "role": "seller" }]);
    let body = json!({ "version": 1, "parties": parties });
    let refused = api(&of_caio, "PATCH", &elsewhere, body, 422).await;
    assert_eq!(refused["error"]["field"], "parties", "{refused}");

    let nobody = "/api/follow-ups?assignee=nobody";
    assert_eq!(
        api(&of_ana, "GET", nobody, Value::Null, 200).await["data"],
        json!([])
    );
    let leave = json!({ "version": 2, "assignee_ids": [of_bia_id] });
    api(&of_bia, "PATCH", &uri, leave, 200).await;
    let left = api(&of_ana, "GET", nobody, Value::Null, 200).await;
    assert_eq!(left["data"][0]["id"], json!(own));
    api(&of_caio, "GET", &uri, Value::Null, 404).await;
    let listed = api(&of_caio, "GET", &deals_of_contact, Value::Null, 200).await;
    assert_eq!(listed["data"], json!([]), "{listed}");

    let secret = json!({ "contact_id": contact, "property_title": "Casa Secreta" });
    let secret = id_of(&api(&of_ana, "POST", "/api/deals", secret, 201).await);
    let hidden_task = id_of(
        &api(
            &of_ana,
            "POST",
            "/api/follow-ups",
            task(of_ana_id, Some(secret)),
            201,
        )
        .await,
    );
    let note = json!({ "deal_id": secret, "kind": "note", "occurred_at": "2026-12-20T12:00:00Z", "text": "Secreta" });
    let hidden_note = id_of(&api(&of_ana, "POST", "/api/activities", note, 201).await);
    let upload = format!("/api/contact-documents?kind=other&contact_id={contact}&deal_id={secret}");
    let hidden_file = id_of(&api(&of_ana, "POST", &upload, Value::Null, 201).await);
    for (route, hidden) in [
        (format!("/api/deals?contact_id={contact}"), secret),
        (format!("/api/contacts/{contact}/timeline"), hidden_note),
        (
            format!("/api/contact-documents?contact_id={contact}"),
            hidden_file,
        ),
        (format!("/api/follow-ups?contact_id={contact}"), hidden_task),
    ] {
        let all = api(&of_ana, "GET", &route, Value::Null, 200)
            .await
            .to_string();
        assert!(all.contains(&hidden.to_string()), "{route} proves nothing");
        let seen = api(&of_bia, "GET", &route, Value::Null, 200).await;
        assert_ne!(seen["data"], json!([]), "{route}");
        let seen = seen.to_string();
        for id in [hidden, secret] {
            assert!(!seen.contains(&id.to_string()), "{route}");
        }
        assert!(!seen.contains("Secreta"), "{route}");
    }

    let sale = json!({ "contact_id": contact, "property_title": "Casa vendida" });
    let sale = id_of(&api(&of_bia, "POST", "/api/deals", sale, 201).await);
    let sale = format!("/api/deals/{sale}");
    let share = json!({ "version": 1, "assignee_ids": [of_bia_id, of_caio_id] });
    api(&of_bia, "PATCH", &sale, share, 200).await;
    let close = json!({
        "version": 2, "sale_value_cents": 35_000_000, "fee": { "amount_cents": 910_000 }, "closed_on": "2026-12-20",
        "property_title": "Casa vendida",
    });
    let sale = format!("{sale}/close");
    let refused = api(&of_caio, "POST", &sale, close.clone(), 422).await;
    let missing = &refused["error"]["missing"]["contacts"][0]["fields"];
    assert_eq!(missing, &json!(["restricted"]), "{refused}");
    let complete = json!({
        "version": 1, "rg": "1234567", "zip_code": "74000000", "number": "10", "district": "Centro", "state": "GO",
    });
    let contact = format!("/api/contacts/{contact}");
    api(&of_bia, "PATCH", &contact, complete, 200).await;
    api(&of_caio, "POST", &sale, close, 200).await;
}

#[sqlx::test(migrations = false)]
async fn after_a_merge_a_block_has_only_the_facts_of_the_value_that_stayed(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let author = member_of(&pool, &ana).await;
    for keeps_the_partial_one in [true, false] {
        let partial = json!({ "name": "Cliente", "whatsapp": "62987654321", "ownership": "me", "city": "Goiânia" });
        let (_, partial) = call(&router, &of_bia, "POST", "/api/contacts", partial).await;
        let partial = (id_of(&partial), 1);
        let whole = register(&router, &of_bia, "Cliente", Some("me")).await;
        let address =
            json!({ "version": 1, "city": "Goiânia", "street": "Rua Inventada", "number": "10" });
        let uri = format!("/api/contacts/{whole}");
        let (status, answer) = call(&router, &of_ana, "PATCH", &uri, address).await;
        assert_eq!(status, 200, "{answer}");
        let (kept, removed) = match keeps_the_partial_one {
            true => (partial, (whole, 2)),
            false => ((whole, 2), partial),
        };
        let body = json!({ "version": kept.1, "other_id": removed.0, "other_version": removed.1 });
        let uri = format!("/api/contacts/{}/merge", kept.0);
        let (status, answer) = call(&router, &of_bia, "POST", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
        let facts: Vec<(String, Uuid, bool)> = sqlx::query_as(
            "SELECT block, member_id, kept_value IS NOT NULL FROM customers.contact_data_facts \
             WHERE contact_id = ANY ($1) AND block = 'address'",
        )
        .bind([kept.0, removed.0])
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            facts,
            [("address".into(), author, false)],
            "{keeps_the_partial_one}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn owner_reviews_hands_over_and_is_told_of_repeated_customers_and_the_broker_is_not(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let api = async |session: &str, method: &str, uri: &str, body: Value, expected: u16| {
        let (status, answer) = call(&router, session, method, uri, body).await;
        assert_eq!(status, expected, "{method} {uri} {answer}");
        answer
    };
    let cpf = json!({ "type": "cpf", "value": "52998224725" });
    let of_house = |name: &str| json!({ "name": name, "whatsapp": "62987654321", "ownership": "agency", "document": cpf });
    let older = id_of(&api(&of_ana, "POST", "/api/contacts", of_house("Da casa"), 201).await);
    let brought = json!({ "name": "Da Bia", "whatsapp": "62987654322", "ownership": "me" });
    let brought = id_of(&api(&of_bia, "POST", "/api/contacts", brought, 201).await);
    let uri = format!("/api/contacts/{brought}");
    let list = "/api/contacts/ownership-reviews";
    let review = format!("{uri}/ownership-review");

    let shown = api(&of_ana, "GET", list, Value::Null, 200).await;
    let [only] = shown["data"].as_array().unwrap().as_slice() else {
        panic!("{shown}");
    };
    assert_eq!(only["contact_id"], json!(brought));
    assert_eq!(
        (&only["owner_id"], &only["is_repeated"]),
        (&json!(bia_id), &json!(false))
    );
    let seen = json!({ "is_repeated": false });
    call(&router, &of_ana, "POST", &review, seen).await;
    assert_eq!(
        api(&of_ana, "GET", list, Value::Null, 200).await["data"],
        json!([])
    );

    let add = json!({ "version": 1, "document": { "type": "cpf", "value": "11144477735" } });
    let saved = api(&of_ana, "PATCH", &uri, add, 200).await;
    assert_eq!(saved["data"]["origin"]["repeated"], json!([]));
    let add = json!({ "version": 2, "document": cpf });
    let saved = api(&of_ana, "PATCH", &uri, add, 200).await;
    assert_eq!(saved["data"]["origin"]["repeated"][0]["id"], json!(older));
    let shown = api(&of_ana, "GET", list, Value::Null, 200).await;
    assert_eq!(shown["data"][0]["older_contact_id"], json!(older));
    let notice = api(&of_ana, "GET", &uri, Value::Null, 200).await;
    let repeated = json!([{ "id": older, "name": "Da casa", "owner_id": null, "assignee_id": member_of(&pool, &ana).await }]);
    assert_eq!(notice["data"]["origin"]["repeated"], repeated);
    let preview = format!("{uri}/anonymize");
    for is_removed in [true, false] {
        let sql =
            "UPDATE customers.contacts SET deleted_at = CASE WHEN $2 THEN now() END WHERE id = $1";
        let removing = sqlx::query(sql).bind(older).bind(is_removed);
        removing.execute(&pool).await.unwrap();
        let shown = api(&of_ana, "GET", &preview, Value::Null, 200).await;
        let same = json!([{ "id": older, "name": "Da casa", "is_removed": is_removed }]);
        assert_eq!(shown["data"]["same_person"], same);
    }
    for (left, shown) in [(true, 0), (false, 1)] {
        let sql = "UPDATE customers.contacts SET transferred_at = CASE WHEN $2 THEN now() END WHERE id = $1";
        let leaving = sqlx::query(sql).bind(older).bind(left);
        leaving.execute(&pool).await.unwrap();
        let answer = api(&of_ana, "GET", &preview, Value::Null, 200).await;
        let same = answer["data"]["same_person"].as_array().unwrap().len();
        assert_eq!(same, shown, "who left with a broker is not told of");
    }
    let hidden = api(&of_bia, "GET", &uri, Value::Null, 200).await;
    assert!(
        hidden["data"]["origin"].get("repeated").is_none(),
        "{hidden}"
    );
    api(&of_bia, "GET", list, Value::Null, 403).await;
    let seen = json!({ "is_repeated": true });
    call(&router, &of_ana, "POST", &review, seen).await;
    assert_eq!(
        api(&of_ana, "GET", list, Value::Null, 200).await["data"],
        json!([])
    );

    let house = format!("/api/contacts/{older}");
    let assignee = format!("{house}/assignee");
    api(&of_caio, "GET", &house, Value::Null, 404).await;
    let hand = |version: i64, id: Option<Uuid>| json!({ "version": version, "assignee_id": id });
    let missing = json!({ "version": 1 });
    api(&of_ana, "PUT", &assignee, missing, 422).await;
    let handed = api(&of_ana, "PUT", &assignee, hand(1, Some(caio_id)), 200).await;
    assert_eq!(handed["data"], json!({ "id": older, "version": 2 }));
    api(&of_caio, "GET", &house, Value::Null, 200).await;
    api(&of_ana, "PUT", &assignee, hand(1, Some(bia_id)), 409).await;
    let same = api(&of_ana, "PUT", &assignee, hand(2, Some(caio_id)), 200).await;
    assert_eq!(same["data"]["version"], 2);
    let task = json!({ "action": "Ligar", "due_on": "2027-01-10", "assignee_id": caio_id, "contact_id": older });
    let task = id_of(&api(&of_ana, "POST", "/api/follow-ups", task, 201).await);
    let nobody = "/api/follow-ups?assignee=nobody";
    assert_eq!(
        api(&of_ana, "GET", nobody, Value::Null, 200).await["data"],
        json!([])
    );
    let taken = id_of(
        &api(
            &of_ana,
            "POST",
            "/api/contacts",
            of_house("Outro da casa"),
            201,
        )
        .await,
    );
    let taken = format!("/api/contacts/{taken}/assignee");
    let refused = api(&of_ana, "PUT", &taken, hand(1, Some(caio_id)), 409).await;
    assert_eq!(refused["error"]["code"], "refused");
    api(&of_ana, "PUT", &assignee, hand(2, None), 200).await;
    api(&of_caio, "GET", &house, Value::Null, 404).await;
    let left = api(&of_ana, "GET", nobody, Value::Null, 200).await;
    assert_eq!(left["data"][0]["id"], json!(task));
    api(
        &of_ana,
        "PUT",
        &format!("{uri}/assignee"),
        hand(3, Some(caio_id)),
        200,
    )
    .await;
    for session in [&of_bia, &of_caio] {
        api(session, "GET", &uri, Value::Null, 200).await;
    }
    api(&of_ana, "PUT", &taken, hand(1, Some(caio_id)), 200).await;
    let audited: Vec<Value> = sqlx::query_scalar(
        "SELECT payload->'changes' FROM kernel.outbox WHERE payload->>'entity_id' = $1 \
         AND payload->'changes' ? 'previous_assignee_member_id' ORDER BY id",
    )
    .bind(older.to_string())
    .fetch_all(&pool)
    .await
    .unwrap();
    let ana_id = member_of(&pool, &ana).await;
    let change = |before: Uuid, after: Option<Uuid>| json!({ "previous_assignee_member_id": before, "assignee_member_id": after });
    assert_eq!(
        audited,
        [change(ana_id, Some(caio_id)), change(caio_id, None)]
    );
}

#[sqlx::test(migrations = false)]
async fn only_who_brought_the_customer_goes_back_to_the_value_they_had_filled(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let contact = json!({
        "name": "Cliente", "whatsapp": "62987654321", "ownership": "me", "profession": "Marceneira",
        "document": { "type": "cpf", "value": "52998224725" }, "city": "Goiânia",
    });
    let (_, contact) = call(&router, &of_bia, "POST", "/api/contacts", contact).await;
    let contact = id_of(&contact);
    let uri = format!("/api/contacts/{contact}");
    let restore = format!("{uri}/restore-data");
    let patch = async |version: i64, mut body: Value| {
        body["version"] = json!(version);
        let (status, answer) = call(&router, &of_ana, "PATCH", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
    };
    let back = async |session: &str, version: i64, block: &str| {
        let body = json!({ "version": version, "block": block });
        call(&router, session, "POST", &restore, body).await
    };
    patch(
        1,
        json!({ "profession": "Arquiteta", "document": { "type": "cpf", "value": "11144477735" } }),
    )
    .await;
    patch(2, json!({ "city": "Anápolis" })).await;
    let (_, shown) = get_as(&router, &of_bia, &uri).await;
    let changed = shown["data"]["origin"]["changed_by_others"]
        .as_array()
        .unwrap();
    assert_eq!(changed.len(), 3);
    patch(3, json!({ "city": "Goiânia" })).await;

    assert_eq!(back(&of_ana, 4, "profession").await.0, 409);
    assert_eq!(back(&of_bia, 4, "birth_date").await.0, 409);
    assert_eq!(back(&of_bia, 3, "profession").await.0, 409);
    for (version, block) in [(4, "profession"), (5, "document"), (6, "address")] {
        let (status, answer) = back(&of_bia, version, block).await;
        assert_eq!(status, 200, "{block} {answer}");
        assert_eq!(
            answer["data"],
            json!({ "id": contact, "version": version + 1 })
        );
    }
    assert_eq!(back(&of_bia, 7, "profession").await.0, 409);
    patch(7, json!({ "profession": "Arquiteta" })).await;
    let retyped = json!({ "version": 8, "profession": "Marceneira" });
    let (status, saved) = call(&router, &of_bia, "PATCH", &uri, retyped).await;
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["data"]["origin"]["changed_by_others"], json!([]));
    let (_, shown) = get_as(&router, &of_bia, &uri).await;
    assert_eq!(shown["data"]["profession"], "Marceneira");
    assert_eq!(shown["data"]["origin"]["changed_by_others"], json!([]));
    let stored: (String, i64) = sqlx::query_as(
        "SELECT document, (SELECT count(*) FROM customers.contact_data_facts \
         WHERE contact_id = contacts.id AND kept_value IS NOT NULL) FROM customers.contacts WHERE id = $1",
    )
    .bind(contact)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, ("52998224725".into(), 0));
}

#[sqlx::test(migrations = false)]
async fn a_follow_up_whose_person_lost_the_customer_is_shown_as_nobodys(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let api = async |session: &str, method: &str, uri: &str, body: Value, expected: u16| {
        let (status, answer) = call(&router, session, method, uri, body).await;
        assert_eq!(status, expected, "{method} {uri} {answer}");
        answer
    };
    let kept = register(&router, &of_bia, "Cliente", Some("agency")).await;
    let gone = register(&router, &of_caio, "Cliente", Some("agency")).await;
    let deal = json!({ "contact_id": gone });
    let deal = id_of(&api(&of_caio, "POST", "/api/deals", deal, 201).await);
    let mut tasks = Vec::new();
    for deal_id in [None, Some(deal)] {
        let task = json!({
            "action": "Ligar", "due_on": "2027-01-10", "assignee_id": caio_id, "contact_id": gone, "deal_id": deal_id,
        });
        let task = api(&of_caio, "POST", "/api/follow-ups", task, 201).await;
        assert_eq!(task["data"]["assignee"]["id"], json!(caio_id), "{task}");
        tasks.push(id_of(&task));
    }
    let merge = json!({ "version": 1, "other_id": gone, "other_version": 1 });
    api(
        &of_ana,
        "POST",
        &format!("/api/contacts/{kept}/merge"),
        merge,
        200,
    )
    .await;

    let kept = format!("/api/contacts/{kept}");
    let shown = api(&of_ana, "GET", &kept, Value::Null, 200).await;
    assert_eq!(shown["data"]["origin"]["assignee_id"], json!(bia_id));
    api(&of_caio, "GET", &kept, Value::Null, 404).await;
    let deal = format!("/api/deals/{deal}");
    api(&of_caio, "GET", &deal, Value::Null, 200).await;
    let nobody = "/api/follow-ups?assignee=nobody";
    let listed = api(&of_ana, "GET", nobody, Value::Null, 200).await;
    let [only] = listed["data"].as_array().unwrap().as_slice() else {
        panic!("{listed}");
    };
    assert_eq!(
        (&only["id"], &only["assignee"]),
        (&json!(tasks[0]), &Value::Null)
    );

    let orphan = format!("/api/follow-ups/{}", tasks[0]);
    let mut edit = json!({
        "action": "Ligar", "due_on": "2027-01-10", "assignee_id": caio_id, "contact_id": only["contact"]["id"],
    });
    for action in ["Ligar", "Ligar cedo"] {
        edit["action"] = json!(action);
        let refused = call(&router, &of_ana, "PUT", &orphan, edit.clone()).await;
        assert_eq!(field_of(&refused), (422, Some("assignee_id")), "{action}");
        let message = "Esta pessoa não vê este cliente. Escolha outra.";
        assert_eq!(refused.1["error"]["message"], message);
    }
    edit["assignee_id"] = Value::Null;
    let edited = api(&of_ana, "PUT", &orphan, edit.clone(), 200).await;
    assert_eq!(edited["data"]["action"], "Ligar cedo");
    assert_eq!(edited["data"]["assignee"], Value::Null);
    let refused = call(&router, &of_ana, "POST", "/api/follow-ups", edit).await;
    assert_eq!(field_of(&refused), (422, Some("assignee_id")));

    for (session, access) in [(&of_ana, "full"), (&of_caio, "deal")] {
        let shown = api(session, "GET", "/api/follow-ups", Value::Null, 200).await;
        let mut shown = shown["data"].as_array().unwrap().iter();
        let of_deal = shown.find(|task| task["id"] == json!(tasks[1])).unwrap();
        assert_eq!(of_deal["contact"]["access"], access);
    }
    let of_bias = format!(
        "/api/follow-ups?contact_id={}",
        only["contact"]["id"].as_str().unwrap()
    );
    let shown = api(&of_bia, "GET", &of_bias, Value::Null, 200).await;
    assert_eq!(shown["data"][0]["contact"]["access"], "full");
    let everything = api(&of_ana, "GET", "/api/follow-ups", Value::Null, 200).await;
    let of_deal = everything["data"].as_array().unwrap().iter();
    let of_deal = of_deal
        .clone()
        .find(|task| task["id"] == json!(tasks[1]))
        .unwrap();
    assert_eq!(of_deal["assignee"]["id"], json!(caio_id));
    let leave = json!({ "version": 2, "assignee_ids": [bia_id] });
    api(&of_ana, "PATCH", &deal, leave, 200).await;
    let of_deal = format!("/api/follow-ups/{}", tasks[1]);
    let mut edit = json!({
        "action": "Ligar", "due_on": "2027-01-10", "assignee_id": caio_id, "contact_id": only["contact"]["id"],
        "deal_id": deal.rsplit('/').next(),
    });
    let refused = call(&router, &of_ana, "PUT", &of_deal, edit.clone()).await;
    let message = "Esta pessoa não é responsável por este negócio. Escolha outra.";
    assert_eq!(field_of(&refused), (422, Some("assignee_id")));
    assert_eq!(refused.1["error"]["message"], message);
    edit["assignee_id"] = Value::Null;
    edit["due_on"] = json!("2027-01-11");
    let mut moved = edit.clone();
    moved["deal_id"] = Value::Null;
    let refused = call(&router, &of_ana, "PUT", &of_deal, moved).await;
    assert_eq!(field_of(&refused), (422, Some("assignee_id")));
    let edited = api(&of_ana, "PUT", &of_deal, edit.clone(), 200).await;
    assert_eq!(edited["data"]["due_on"], "2027-01-11");
    let listed = api(&of_ana, "GET", nobody, Value::Null, 200).await;
    let names: Vec<_> = listed["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|task| &task["assignee"])
        .collect();
    assert_eq!(names, [&Value::Null, &Value::Null]);

    let mut hand_over = pool.begin().await.unwrap();
    sqlx::query("UPDATE customers.follow_ups SET assignee_id = $1 WHERE id = $2")
        .bind(bia.user_id)
        .bind(tasks[1])
        .execute(&mut *hand_over)
        .await
        .unwrap();
    edit["action"] = json!("Ligar tarde");
    let commit = async {
        wait_for_a_lock(&pool).await;
        hand_over.commit().await.unwrap();
    };
    let ((status, answer), ()) =
        tokio::join!(call(&router, &of_ana, "PUT", &of_deal, edit), commit);
    assert_eq!(status, 409, "{answer}");
    let shown = api(&of_bia, "GET", &of_bias, Value::Null, 200).await;
    let mut shown = shown["data"].as_array().unwrap().iter();
    let kept = shown.find(|task| task["id"] == json!(tasks[1])).unwrap();
    assert_eq!(
        (&kept["assignee"]["id"], &kept["action"]),
        (&json!(bia_id), &json!("Ligar"))
    );
}

#[sqlx::test(migrations = false)]
async fn the_app_role_changes_the_deadline_and_records_who_accepts_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let (_, [ana, bia, _]) = agency(&pool).await;
    let router = router(app.clone());
    let owner = ana.sign_in(&router).await;
    let broker = bia.sign_in(&router).await;

    let body = json!({ "hold_days": 45 });
    let (status, answer) = call(&router, &owner, "PUT", "/api/agency-rule", body).await;
    assert_eq!(status, 200, "{answer}");
    let body = json!({ "accepted": true, "text_version": 1, "hold_days": 45 });
    let (status, answer) = call(
        &router,
        &broker,
        "POST",
        "/api/agency-rule/acceptances",
        body,
    )
    .await;

    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["data"]["accepted"]["hold_days"], 45);
    app.close().await;
}

async fn facts_of(pool: &PgPool, deal: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT reason || ' ' || CASE WHEN ended_at IS NULL THEN 'live' \
             WHEN ended_by_member_id IS NULL THEN 'erased' \
             WHEN ended_by_member_id = member_id THEN 'own' ELSE 'other' END \
         FROM customers.hold_facts WHERE deal_id = $1 ORDER BY id",
    )
    .bind(deal)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn with_version(router: &Router, session: &str, uri: &str, mut body: Value) -> Value {
    let (_, read) = get_as(router, session, uri).await;
    body["version"] = read["data"]["version"].clone();
    body
}

async fn on_deal(router: &Router, session: &str, deal: Uuid, action: &str, body: Value) {
    let uri = format!("/api/deals/{deal}");
    let body = with_version(router, session, &uri, body).await;
    let uri = format!("{uri}/{action}");
    let (status, answer) = call(router, session, "POST", &uri, body).await;
    assert_eq!(status, 200, "{uri} {answer}");
}

async fn create(router: &Router, session: &str, uri: &str, body: Value) -> Uuid {
    let (status, answer) = call(router, session, "POST", uri, body).await;
    assert_eq!(status, 201, "{uri} {answer}");
    id_of(&answer)
}

async fn stages_of(router: &Router, session: &str) -> [Uuid; 2] {
    let (_, stages) = get_as(router, session, "/api/stages").await;
    ["new", "documentation"].map(|kind| {
        let stages = stages["data"].as_array().unwrap();
        let stage = stages.iter().find(|stage| stage["kind"] == kind).unwrap();
        stage["id"].as_str().unwrap().parse().unwrap()
    })
}

#[sqlx::test(migrations = false)]
async fn documentation_holds_a_deal_until_it_ends_and_the_ending_of_another_person_prevails(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let [new, papers] = stages_of(&router, &of_ana).await;
    let contact = json!({
        "name": "Cliente da Bia", "whatsapp": "62987654321", "ownership": "me", "rg": "1234567",
        "document": { "type": "cpf", "value": "52998224725" },
        "zip_code": "74000000", "street": "Rua das Flores", "number": "10",
        "district": "Centro", "city": "Goiânia", "state": "GO",
    });
    let contact = create(&router, &of_bia, "/api/contacts", contact).await;
    let people = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let new_deal = async |stage: Uuid| {
        let body = json!({ "contact_id": contact, "stage_id": stage });
        let deal = create(&router, &of_bia, "/api/deals", body).await;
        let uri = format!("/api/deals/{deal}");
        let share = json!({ "assignee_ids": people });
        let share = with_version(&router, &of_bia, &uri, share).await;
        let (status, answer) = call(&router, &of_bia, "PATCH", &uri, share).await;
        assert_eq!(status, 200, "{answer}");
        deal
    };
    let place = async |session: &str, deal: Uuid, stage: Uuid| {
        let body = json!({ "stage_id": stage, "place": "first" });
        on_deal(&router, session, deal, "place", body).await;
    };
    let lose = async |session: &str, deal: Uuid| {
        on_deal(&router, session, deal, "lose", json!({ "reason": "price" })).await;
    };
    let close = async |deal: Uuid| {
        let body = json!({
            "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
            "fee": { "amount_cents": 910_000 }, "closed_on": "2026-12-20",
        });
        on_deal(&router, &of_bia, deal, "close", body).await;
    };
    let reopen = async |session: &str, deal: Uuid, stage: Uuid| {
        let body = json!({ "stage_id": stage, "reason": "Voltou" });
        on_deal(&router, session, deal, "reopen", body).await;
    };

    let deal = new_deal(papers).await;
    assert_eq!(facts_of(&pool, deal).await, ["documentation live"]);
    place(&of_ana, deal, papers).await;
    assert_eq!(facts_of(&pool, deal).await, ["documentation live"]);
    place(&of_bia, deal, new).await;
    assert_eq!(facts_of(&pool, deal).await, ["documentation own"]);
    lose(&of_caio, deal).await;
    assert_eq!(facts_of(&pool, deal).await, ["documentation other"]);

    let deal = new_deal(new).await;
    assert!(facts_of(&pool, deal).await.is_empty());
    place(&of_bia, deal, papers).await;
    place(&of_caio, deal, new).await;
    assert_eq!(facts_of(&pool, deal).await, ["documentation other"]);
    lose(&of_bia, deal).await;
    assert_eq!(facts_of(&pool, deal).await, ["documentation other"]);
    place(&of_bia, deal, papers).await;
    let both = ["documentation other", "documentation live"];
    assert_eq!(facts_of(&pool, deal).await, both);
    lose(&of_bia, deal).await;
    let both = ["documentation other", "documentation own"];
    assert_eq!(facts_of(&pool, deal).await, both);

    let deal = new_deal(papers).await;
    close(deal).await;
    assert_eq!(facts_of(&pool, deal).await, ["documentation live"]);
    reopen(&of_ana, deal, new).await;
    assert_eq!(facts_of(&pool, deal).await, ["documentation other"]);

    let deal = new_deal(papers).await;
    place(&of_bia, deal, new).await;
    close(deal).await;
    reopen(&of_ana, deal, new).await;
    assert_eq!(facts_of(&pool, deal).await, ["documentation own"]);
    close(deal).await;
    reopen(&of_bia, deal, papers).await;
    let both = ["documentation own", "documentation live"];
    assert_eq!(facts_of(&pool, deal).await, both);

    let deal = new_deal(papers).await;
    let uri = format!("/api/deals/{deal}");
    for session in [&of_ana, &of_caio] {
        let (status, answer) = call(&router, session, "DELETE", &uri, Value::Null).await;
        assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    }
    assert_eq!(facts_of(&pool, deal).await, ["documentation live"]);
    assert_eq!(
        call(&router, &of_bia, "DELETE", &uri, Value::Null).await.0,
        200
    );
    assert_eq!(facts_of(&pool, deal).await, ["documentation own"]);

    let kinds: Vec<Value> = sqlx::query_scalar(
        "SELECT DISTINCT details->'change'->'kinds' FROM customers.activities WHERE kind = 'stage_changed'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(
        kinds.contains(&json!(["documentation", "new"])),
        "{kinds:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn only_the_own_proposal_of_a_person_holds_a_deal(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let [new, papers] = stages_of(&router, &of_ana).await;
    let contact = register(&router, &of_bia, "Cliente da casa", Some("agency")).await;
    let new_deal = async || {
        create(
            &router,
            &of_bia,
            "/api/deals",
            json!({ "contact_id": contact }),
        )
        .await
    };
    let body = |kind: &str, text: &str| json!({ "kind": kind, "text": text, "occurred_at": "2026-12-01T12:00:00Z" });
    let write = async |deal: Uuid, kind: &str| {
        let mut body = body(kind, "x");
        body["deal_id"] = json!(deal);
        create(&router, &of_bia, "/api/activities", body).await
    };
    let edit = async |session: &str, id: Uuid, version: i64, kind: &str, text: &str| {
        let mut body = body(kind, text);
        body["version"] = json!(version);
        let uri = format!("/api/activities/{id}");
        let (status, answer) = call(&router, session, "PUT", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
    };
    let remove = async |session: &str, id: Uuid| {
        let uri = format!("/api/activities/{id}");
        let (status, _) = call(&router, session, "DELETE", &uri, Value::Null).await;
        assert_eq!(status, 200);
    };
    let recorded = async |deal: Uuid| -> Vec<time::OffsetDateTime> {
        sqlx::query_scalar(
            "SELECT recorded_at FROM customers.hold_facts WHERE deal_id = $1 ORDER BY id",
        )
        .bind(deal)
        .fetch_all(&pool)
        .await
        .unwrap()
    };

    let deal = new_deal().await;
    let proposal = write(deal, "proposal").await;
    let first = recorded(deal).await;
    assert!(clock::now() - first[0] < time::Duration::minutes(5));
    edit(&of_bia, proposal, 1, "proposal", "Outro texto").await;
    edit(&of_ana, proposal, 2, "call", "Outro tipo").await;
    assert_eq!(facts_of(&pool, deal).await, ["proposal live"]);
    assert_eq!(recorded(deal).await, first);
    edit(&of_bia, proposal, 3, "proposal", "De volta").await;
    assert_eq!(recorded(deal).await, first);
    edit(&of_ana, proposal, 4, "call", "Outro tipo").await;
    remove(&of_bia, proposal).await;
    assert_eq!(facts_of(&pool, deal).await, ["proposal own"]);

    let deal = new_deal().await;
    let proposal = write(deal, "proposal").await;
    edit(&of_ana, proposal, 1, "call", "x").await;
    edit(&of_bia, proposal, 2, "note", "x").await;
    assert_eq!(facts_of(&pool, deal).await, ["proposal own"]);

    let deal = new_deal().await;
    let call_made = write(deal, "call").await;
    edit(&of_ana, call_made, 1, "proposal", "x").await;
    assert!(facts_of(&pool, deal).await.is_empty());
    let note = write(deal, "note").await;
    edit(&of_bia, note, 1, "proposal", "x").await;
    assert_eq!(facts_of(&pool, deal).await, ["proposal live"]);
    edit(&of_bia, note, 2, "note", "x").await;
    assert_eq!(facts_of(&pool, deal).await, ["proposal own"]);
    on_deal(&router, &of_ana, deal, "lose", json!({ "reason": "price" })).await;
    assert_eq!(facts_of(&pool, deal).await, ["proposal other"]);

    let deal = new_deal().await;
    let proposal = write(deal, "proposal").await;
    on_deal(&router, &of_ana, deal, "lose", json!({ "reason": "price" })).await;
    remove(&of_bia, proposal).await;
    assert_eq!(facts_of(&pool, deal).await, ["proposal other"]);

    let deal = new_deal().await;
    for (session, state) in [(&of_ana, "proposal live"), (&of_bia, "proposal own")] {
        remove(session, write(deal, "proposal").await).await;
        assert_eq!(facts_of(&pool, deal).await.last().unwrap(), state);
    }
    let task = json!({
        "action": "Ligar", "due_on": "2027-01-10", "assignee_id": member_of(&pool, &bia).await, "contact_id": contact, "deal_id": deal,
    });
    let task = create(&router, &of_bia, "/api/follow-ups", task).await;
    let uri = format!("/api/follow-ups/{task}/complete");
    let (status, _) = call(
        &router,
        &of_bia,
        "POST",
        &uri,
        json!({ "kind": "proposal" }),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(facts_of(&pool, deal).await.last().unwrap(), "proposal live");

    let deal = json!({ "contact_id": contact, "stage_id": papers });
    let deal = create(&router, &of_bia, "/api/deals", deal).await;
    write(deal, "proposal").await;
    let out = json!({ "stage_id": new, "place": "first" });
    on_deal(&router, &of_ana, deal, "place", out).await;
    let both = ["documentation other", "proposal live"];
    assert_eq!(facts_of(&pool, deal).await, both);

    let gone = register(&router, &of_ana, "Cliente que pediu", Some("agency")).await;
    let gone_deal = json!({ "contact_id": gone, "stage_id": papers });
    let gone_deal = create(&router, &of_ana, "/api/deals", gone_deal).await;
    let uri = format!("/api/contacts/{gone}/anonymize");
    let name = json!({ "name": "Cliente que pediu" });
    let (status, answer) = call(&router, &of_ana, "POST", &uri, name).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(facts_of(&pool, gone_deal).await, ["documentation erased"]);
}

#[sqlx::test(migrations = false)]
async fn nobody_else_removes_the_customer_of_a_broker_nor_moves_a_deal_to_another_owner(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let of_house = register(&router, &of_ana, "Cliente da casa", Some("agency")).await;
    let brought = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let second = register(&router, &of_bia, "Outro da Bia", Some("me")).await;
    let assign = json!({ "version": 1, "assignee_id": member_of(&pool, &caio).await });
    let uri = format!("/api/contacts/{brought}");
    let (status, answer) = call(&router, &of_ana, "PUT", &format!("{uri}/assignee"), assign).await;
    assert_eq!(status, 200, "{answer}");
    for session in [&of_ana, &of_caio] {
        let (status, answer) = call(&router, session, "DELETE", &uri, Value::Null).await;
        assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    }
    let of_house_uri = format!("/api/contacts/{of_house}");
    assert_eq!(
        call(
            &router,
            &of_ana,
            "DELETE",
            &uri.replace(&brought.to_string(), &Uuid::now_v7().to_string()),
            Value::Null
        )
        .await
        .0,
        404
    );

    let party = |id: Uuid, role: &str| json!({ "contact_id": id, "role": role });
    let deal = json!({ "contact_id": brought });
    let deal = create(&router, &of_bia, "/api/deals", deal).await;
    let deal_uri = format!("/api/deals/{deal}");
    let (status, answer) = call(&router, &of_ana, "DELETE", &deal_uri, Value::Null).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    let change = async |session: &str, parties: Value| {
        let body = json!({ "parties": parties });
        let body = with_version(&router, &of_ana, &deal_uri, body).await;
        let (status, answer) = call(&router, session, "PATCH", &deal_uri, body).await;
        (status, answer["error"]["code"].clone())
    };
    let refused = (409, json!("refused"));
    let only_seller = json!([party(brought, "seller")]);
    assert_eq!(change(&of_bia, only_seller).await.0, 200);
    let first_buyer = json!([party(brought, "seller"), party(of_house, "buyer")]);
    assert_eq!(change(&of_ana, first_buyer).await, refused);
    let same_owner = json!([party(brought, "seller"), party(second, "buyer")]);
    assert_eq!(change(&of_bia, same_owner).await.0, 200);
    let co_buyer = json!([
        party(brought, "co_buyer"),
        party(of_house, "co_buyer"),
        party(second, "buyer")
    ]);
    assert_eq!(change(&of_ana, co_buyer).await.0, 200);
    let without_the_main = json!([party(of_house, "co_buyer"), party(brought, "co_buyer")]);
    assert_eq!(change(&of_ana, without_the_main).await, refused);
    let order = json!([
        party(brought, "co_buyer"),
        party(of_house, "buyer"),
        party(second, "buyer")
    ]);
    assert_eq!(change(&of_ana, order).await, refused);

    let house_deal = json!({ "contact_id": of_house });
    let house_deal = create(&router, &of_ana, "/api/deals", house_deal).await;
    let uri = format!("/api/deals/{house_deal}");
    let parties = json!({ "parties": [party(of_house, "buyer"), party(brought, "co_buyer")] });
    let body = with_version(&router, &of_ana, &uri, parties).await;
    assert_eq!(call(&router, &of_ana, "PATCH", &uri, body).await.0, 200);
    let remove =
        async |session: &str, uri: &str| call(&router, session, "DELETE", uri, Value::Null).await.0;
    assert_eq!(remove(&of_ana, &uri).await, 200);
    assert_eq!(remove(&of_ana, &of_house_uri).await, 409);
    assert_eq!(remove(&of_bia, &deal_uri).await, 200);
    assert_eq!(remove(&of_ana, &of_house_uri).await, 200);
    assert_eq!(
        remove(&of_bia, &format!("/api/contacts/{brought}")).await,
        200
    );
}

#[sqlx::test(migrations = false)]
async fn who_sees_only_the_deal_has_the_number_while_the_customer_is_in_it(pool: PgPool) {
    const NUMBER: &str = "+5562987654321";
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let customer = register(&router, &of_bia, "Cliente", Some("agency")).await;
    let other = register(&router, &of_ana, "Outro cliente", Some("agency")).await;
    let deal = json!({ "contact_id": customer });
    let deal = create(&router, &of_bia, "/api/deals", deal).await;
    let uri = format!("/api/deals/{deal}");
    let change = async |parties: &[Uuid]| {
        let party = |id: &Uuid| json!({ "contact_id": id, "role": "buyer" });
        let parties: Vec<_> = parties.iter().map(party).collect();
        let body = json!({ "assignee_ids": [bia_id, caio_id], "parties": parties });
        let body = with_version(&router, &of_ana, &uri, body).await;
        let (status, answer) = call(&router, &of_ana, "PATCH", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
    };
    change(&[customer, other]).await;
    let task = json!({
        "action": "Ligar", "due_on": "2027-01-10", "assignee_id": caio_id, "contact_id": customer, "deal_id": deal,
    });
    create(&router, &of_caio, "/api/follow-ups", task).await;
    let numbers = async || {
        let mut numbers = Vec::new();
        for session in [&of_ana, &of_bia, &of_caio] {
            let (_, listed) = get_as(&router, session, "/api/follow-ups").await;
            assert_eq!(listed["meta"]["total"], 1, "{listed}");
            let contact = &listed["data"][0]["contact"];
            assert_eq!(contact["id"], json!(customer));
            numbers.push(contact["whatsapp"].clone());
        }
        numbers
    };
    assert_eq!(numbers().await, [NUMBER, NUMBER, NUMBER]);

    change(&[other]).await;
    assert_eq!(numbers().await, [json!(NUMBER), json!(NUMBER), Value::Null]);
    // The follow-up of the deal outlives the customer who left it and was then removed.
    let customer = format!("/api/contacts/{customer}");
    let removed = call(&router, &of_ana, "DELETE", &customer, Value::Null).await;
    assert_eq!(removed.0, 200, "{}", removed.1);
    assert_eq!(numbers().await, [Value::Null, Value::Null, Value::Null]);

    let recorded: Vec<String> = sqlx::query_scalar(
        "SELECT payload::text FROM kernel.outbox WHERE payload->>'entity' = 'follow_up'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(!recorded.is_empty());
    assert!(!recorded.iter().any(|event| event.contains(&NUMBER[3..])));
}

#[sqlx::test(migrations = false)]
async fn a_merge_never_makes_the_deal_follow_a_customer_of_another_owner(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_house = register(&router, &of_ana, "Cliente da casa", Some("agency")).await;
    let kept = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let gone = register(&router, &of_bia, "Repetido da Bia", Some("me")).await;
    let deal = json!({ "contact_id": of_house });
    let deal = create(&router, &of_ana, "/api/deals", deal).await;
    let uri = format!("/api/deals/{deal}");
    let party = |id: Uuid, role: &str| json!({ "contact_id": id, "role": role });
    let parties = [
        party(kept, "co_buyer"),
        party(of_house, "buyer"),
        party(gone, "buyer"),
    ];
    let body = with_version(&router, &of_ana, &uri, json!({ "parties": parties })).await;
    let (status, answer) = call(&router, &of_ana, "PATCH", &uri, body).await;
    assert_eq!(status, 200, "{answer}");

    let merge_uri = format!("/api/contacts/{kept}/merge");
    let refusal = async || {
        let merge = json!({ "version": 1, "other_id": gone, "other_version": 1 });
        let (status, answer) = call(&router, &of_bia, "POST", &merge_uri, merge).await;
        assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
        answer["error"]["message"].as_str().unwrap().to_string()
    };

    let hidden = refusal().await;
    let share =
        json!({ "assignee_ids": [member_of(&pool, &ana).await, member_of(&pool, &bia).await] });
    let share = with_version(&router, &of_ana, &uri, share).await;
    assert_eq!(call(&router, &of_ana, "PATCH", &uri, share).await.0, 200);
    let seen = refusal().await;

    assert!(!hidden.contains("negócio"), "{hidden}");
    assert!(seen.contains("outra origem"), "{seen}");
    let mut busy = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
        .bind(of_house)
        .execute(&mut *busy)
        .await
        .unwrap();
    let merge = json!({ "version": 1, "other_id": gone, "other_version": 1 });
    let (status, answer) = call(&router, &of_bia, "POST", &merge_uri, merge).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (409, &json!("conflict"))
    );
    busy.rollback().await.unwrap();
    let (_, read) = get_as(&router, &of_ana, &uri).await;
    assert_eq!(read["data"]["parties"].as_array().unwrap().len(), 3);
    let (status, _) = get_as(&router, &of_bia, &format!("/api/contacts/{gone}")).await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn an_individual_account_records_no_hold_fact_and_removes_as_before(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let [_, papers] = stages_of(&router, &session).await;
    let contact = register(&router, &session, "Cliente da Ana", None).await;
    let other = register(&router, &session, "Outro da Ana", None).await;
    let deal = json!({ "contact_id": contact, "stage_id": papers });
    let deal = create(&router, &session, "/api/deals", deal).await;
    let proposal = json!({ "deal_id": deal, "kind": "proposal", "occurred_at": "2026-12-01T12:00:00Z", "text": "x" });
    create(&router, &session, "/api/activities", proposal).await;
    assert!(facts_of(&pool, deal).await.is_empty());

    let uri = format!("/api/deals/{deal}");
    let parties = json!({ "parties": [{ "contact_id": other, "role": "buyer" }] });
    let body = with_version(&router, &session, &uri, parties).await;
    assert_eq!(call(&router, &session, "PATCH", &uri, body).await.0, 200);
    for uri in [uri, format!("/api/contacts/{contact}")] {
        assert_eq!(
            call(&router, &session, "DELETE", &uri, Value::Null).await.0,
            200
        );
    }
}
