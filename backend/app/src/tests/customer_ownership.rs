use std::collections::BTreeSet;

use super::*;

const PEOPLE: [(&str, &str, &str); 3] = [
    ("ana@example.com", "+5562900000001", "owner"),
    ("bia@example.com", "+5562900000002", "broker"),
    ("caio@example.com", "+5562900000003", "broker"),
];

async fn agency(pool: &PgPool) -> (Uuid, [Person; 3]) {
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
    (workspace_id, people)
}

async fn member_of(pool: &PgPool, person: &Person) -> Uuid {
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

async fn register(router: &Router, session: &str, name: &str, ownership: Option<&str>) -> Uuid {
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
            "/api/contacts/{id}/consents",
            at("/api/contacts/{id}/consents", contact),
            none.clone(),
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
            "PATCH",
            "/api/leads/{id}",
            at("/api/leads/{id}", lead),
            versioned(json!({ "message": "x" })),
        ),
    ]
}

const SEARCHES: [(&str, &str, &str); 10] = [
    ("GET", "/api/contacts", "/api/contacts?text=reservado"),
    ("GET", "/api/contacts/birthdays", "/api/contacts/birthdays"),
    ("POST", "/api/contacts/matches", "/api/contacts/matches"),
    ("POST", "/api/contacts/searches", "/api/contacts/searches"),
    ("GET", "/api/deals", "/api/deals?customer=reservado"),
    ("GET", "/api/deals/board", "/api/deals/board"),
    ("GET", "/api/follow-ups", "/api/follow-ups"),
    ("GET", "/api/labels", "/api/labels"),
    ("GET", "/api/stages", "/api/stages"),
    ("GET", "/api/lead-forms", "/api/lead-forms"),
];

// Routes that carry nothing about one customer.
const ABOUT_NO_CUSTOMER: [&str; 11] = [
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
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let of_ana = ana.sign_in(&router).await;
    let hidden = customer_of(&pool, &router, &of_bia, &bia, Some("me")).await;
    let own = register(&router, &of_caio, "Cliente do Caio", Some("me")).await;
    let (_, stages) = get_as(&router, &of_caio, "/api/stages").await;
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
            (403, _) => route.ends_with("/anonymize") || route.ends_with("/exports"),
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
    for (method, route, uri) in SEARCHES {
        let body = match route {
            "/api/contacts/matches" => {
                json!({ "name": "Cliente Reservado", "whatsapp": "62987654321" })
            }
            "/api/contacts/searches" => json!({ "document_or_whatsapp": "62987654321" }),
            _ => Value::Null,
        };
        let (status, answer) = call(&router, &of_caio, method, uri, body).await;
        assert!([200, 403].contains(&status), "{method} {route} {answer}");
        let answer = answer.to_string();
        for secret in [hidden.contact, hidden.other, hidden.deal, hidden.follow_up] {
            assert!(!answer.contains(&secret.to_string()), "{method} {route}");
        }
        assert!(!answer.contains("Reservad"), "{method} {route}");
        covered.insert(format!("{method} {route}"));
    }
    assert_eq!(snapshot(&pool).await, before);

    covered.extend(ABOUT_NO_CUSTOMER.map(String::from));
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
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.contacts t WHERE name <> 'Cliente do Caio'), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.deals t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.follow_ups t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.activities t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.deal_checklist_items t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.contact_documents t), \
         (SELECT string_agg(t::text, ' ' ORDER BY id) FROM customers.leads t))",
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
    reads.retain(|case| case.0 == "GET");
    assert!(reads.len() >= 10, "{}", reads.len());
    for role in ["owner", "admin", "broker", "assistant"] {
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(ana.user_id)
            .execute(&pool)
            .await
            .unwrap();
        let session = ana.sign_in(&router).await;
        for (_, route, uri, _) in &reads {
            let (status, shown) = get_as(&router, &session, uri).await;
            let is_restricted = route.ends_with("/anonymize") || *route == "/api/contact-documents";
            assert!(
                status == StatusCode::OK || (is_restricted && status == StatusCode::FORBIDDEN),
                "{role} {route} {status}"
            );
            assert!(
                shown["data"] != json!([])
                    || route.ends_with("/consents")
                    || uri.contains("?deal_id="),
                "{role} {route} is empty"
            );
        }
        for path in [uri.clone(), format!("/api/deals/{deal}")] {
            let (status, shown) = get_as(&router, &session, &path).await;
            assert_eq!(status, StatusCode::OK, "{role} {path}");
            let shown = shown.to_string();
            for field in ["\"origin\"", "\"access\"", "\"kept_values\""] {
                assert!(!shown.contains(field), "{role} {path} {field}");
            }
        }
    }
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
    assert_eq!(blocks, ["address", "address", "document", "profession"]);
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
