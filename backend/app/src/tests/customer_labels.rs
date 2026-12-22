use super::*;

struct Office {
    session: String,
    contact: String,
    deal: String,
}

async fn office(pool: &PgPool, router: &Router, person: &Person) -> Office {
    let session = person.sign_in(router).await;
    let body = json!({ "name": "Caio Inventado", "whatsapp": "62900000003" });
    let (status, contact) = call(router, &session, "POST", "/api/contacts", body).await;
    assert_eq!(status, 201);
    let (_, stages) = call(router, &session, "GET", "/api/stages", json!({})).await;
    let closed = &stages["data"][5];
    assert_eq!(closed["kind"], "closed");
    let deal: Uuid = sqlx::query_scalar(
        "INSERT INTO customers.deals (id, workspace_id, version, stage_id, position, created_at, updated_at) \
         VALUES ($1, $2, 1, $3::uuid, 1, now(), now()) RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(person.workspace_id)
    .bind(closed["id"].as_str().unwrap().parse::<Uuid>().unwrap())
    .fetch_one(pool)
    .await
    .unwrap();
    Office {
        session,
        contact: format!("/api/contacts/{}", contact["data"]["id"].as_str().unwrap()),
        deal: format!("/api/deals/{deal}"),
    }
}

#[sqlx::test(migrations = false)]
async fn labels_and_checklist_work_on_a_closed_deal_and_leave_no_text_in_the_audit(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let Office {
        session,
        contact,
        deal,
    } = office(&pool, &router, &Person::ana(&pool).await).await;
    let send =
        async |method: &str, uri: &str, body| call(&router, &session, method, uri, body).await;

    let vip = json!({ "name": " Família Reservada ", "color": "mustard" });
    let (status, saved) = send("POST", "/api/labels", vip).await;
    assert_eq!(status, 201, "{saved}");
    let id = saved["data"]["id"].as_str().unwrap();
    let label = format!("/api/labels/{id}");
    assert_eq!(
        saved["data"],
        json!({ "id": id, "name": "Família Reservada", "color": "mustard" })
    );
    let (status, painted) = send("PATCH", &label, json!({ "color": "pink" })).await;
    assert_eq!(status, 200);
    let expected = json!([{ "id": id, "name": "Família Reservada", "color": "pink" }]);
    assert_eq!(painted["data"], expected[0]);
    for target in [&contact, &deal] {
        let uri = format!("{target}/labels");
        let assigned = send("PATCH", &uri, json!({ "add": [id] })).await;
        assert_eq!(assigned, (200, json!({ "data": expected })));
    }
    let (_, record) = send("GET", &contact, json!({})).await;
    assert_eq!(record["data"]["labels"], expected);
    assert_eq!(record["data"]["version"], 1);
    let (_, labels) = send("GET", "/api/labels", json!({})).await;
    assert_eq!(
        (&labels["data"][0]["contacts"], &labels["data"][0]["deals"]),
        (&json!(1), &json!(1))
    );

    let checklist = format!("{deal}/checklist");
    let (status, first) = send("POST", &checklist, json!({ "text": "Item reservado" })).await;
    assert_eq!(status, 201, "{first}");
    let second = json!({ "text": "Outro reservado", "done": true, "position": 1 });
    assert_eq!(send("POST", &checklist, second).await.0, 201);
    let item = format!("{checklist}/{}", first["data"]["id"].as_str().unwrap());
    let change = json!({ "version": 1, "text": "Trocado reservado", "done": true, "position": 1 });
    let (status, changed) = send("PATCH", &item, change.clone()).await;
    assert_eq!((status, &changed["data"]["version"]), (200, &json!(2)));
    let (status, stale) = send("PATCH", &item, change).await;
    assert_eq!((status, &stale["error"]["code"]), (409, &json!("conflict")));
    let (_, items) = send("GET", &checklist, json!({})).await;
    assert_eq!(items["data"][0], changed["data"]);
    assert_eq!(items["data"][1]["text"], "Outro reservado");
    assert_eq!(send("DELETE", &item, json!({})).await.0, 200);

    for (method, uri, body, field) in [
        (
            "POST",
            "/api/labels",
            json!({ "name": "família  reservada", "color": "red" }),
            "name",
        ),
        ("POST", "/api/labels", json!({ "color": "red" }), "name"),
        (
            "POST",
            "/api/labels",
            json!({ "name": "Vip", "color": "#ff0000" }),
            "color",
        ),
        ("PATCH", &label, json!({ "name": null }), "name"),
        ("PATCH", &label, json!({ "color": null }), "color"),
        ("POST", &checklist, json!({}), "text"),
        (
            "POST",
            &checklist,
            json!({ "text": "a", "position": 0 }),
            "position",
        ),
        (
            "PATCH",
            &format!("{contact}/labels"),
            json!({ "add": [Uuid::now_v7()] }),
            "add",
        ),
    ] {
        let (status, answer) = send(method, uri, body).await;
        assert_eq!(status, 422, "{method} {uri} {field}");
        assert_eq!(answer["error"]["field"], field, "{method} {uri}");
    }
    assert_eq!(send("DELETE", &label, json!({})).await.0, 200);
    let (_, record) = send("GET", &contact, json!({})).await;
    assert_eq!(record["data"]["labels"], json!([]));

    let consumers = dispatcher::Consumers::new(&pool);
    while dispatcher::dispatch_once(&pool, &consumers).await.unwrap() > 0 {}
    let records: Vec<(String, String)> = sqlx::query_as(
        "SELECT entity, action FROM audit.records \
         WHERE entity IN ('label', 'contact', 'deal', 'deal_checklist_item') ORDER BY entity, action",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let records: Vec<String> = records
        .iter()
        .map(|(entity, action)| format!("{entity} {action}"))
        .collect();
    assert_eq!(
        records,
        [
            "contact created",
            "contact updated",
            "deal updated",
            "deal_checklist_item created",
            "deal_checklist_item created",
            "deal_checklist_item deleted",
            "deal_checklist_item updated",
            "label created",
            "label deleted",
            "label updated",
        ]
    );
    let stored: String = sqlx::query_scalar(
        "SELECT (SELECT string_agg(payload::text, ' ') FROM kernel.outbox) \
         || (SELECT string_agg(changes::text, ' ') FROM audit.records)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!stored.to_lowercase().contains("reservad"), "{stored}");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn labels_and_checklist_stay_in_their_workspace_and_follow_the_role(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = office(&pool, &router, &Person::ana(&pool).await).await;
    let bia_person = Person::bia(&pool, "owner").await;
    let bia = office(&pool, &router, &bia_person).await;
    let new_label = json!({ "name": "Vip", "color": "blue" });
    let new_item = json!({ "text": "Matrícula" });
    let mut created = Vec::new();
    for office in [&ana, &bia] {
        let checklist = format!("{}/checklist", office.deal);
        for (uri, body) in [("/api/labels", &new_label), (checklist.as_str(), &new_item)] {
            let (status, saved) = call(&router, &office.session, "POST", uri, body.clone()).await;
            assert_eq!(status, 201);
            created.push(saved["data"]["id"].as_str().unwrap().to_string());
        }
    }
    let (ana_label, ana_item, bia_label) = (&created[0], &created[1], &created[2]);
    let assign = json!({ "add": [ana_label] });
    let label = format!("/api/labels/{ana_label}");
    let item = format!("{}/checklist/{ana_item}", ana.deal);

    for (method, uri, body, expected) in [
        ("PATCH", label.clone(), json!({ "name": "Minha" }), 404),
        ("DELETE", label, json!({}), 404),
        ("PATCH", "/api/labels/nope".into(), json!({}), 404),
        (
            "PATCH",
            format!("{}/labels", ana.contact),
            json!({ "add": [bia_label] }),
            404,
        ),
        (
            "PATCH",
            format!("{}/labels", ana.deal),
            json!({ "add": [bia_label] }),
            404,
        ),
        (
            "PATCH",
            format!("{}/labels", bia.contact),
            assign.clone(),
            422,
        ),
        ("PATCH", format!("{}/labels", bia.deal), assign.clone(), 422),
        (
            "PATCH",
            format!("{}/labels", bia.deal),
            json!({ "remove": [ana_label] }),
            422,
        ),
        ("GET", format!("{}/checklist", ana.deal), json!({}), 404),
        (
            "POST",
            format!("{}/checklist", ana.deal),
            new_item.clone(),
            404,
        ),
        (
            "PATCH",
            item.clone(),
            json!({ "version": 1, "done": true }),
            404,
        ),
        ("DELETE", item, json!({}), 404),
        (
            "PATCH",
            format!("{}/checklist/{ana_item}", bia.deal),
            json!({ "version": 1, "done": true }),
            404,
        ),
        (
            "DELETE",
            format!("{}/checklist/{ana_item}", bia.deal),
            json!({}),
            404,
        ),
    ] {
        let (status, answer) = call(&router, &bia.session, method, &uri, body).await;
        assert_eq!(status, expected, "{method} {uri}: {answer}");
    }
    let (_, labels) = call(&router, &ana.session, "GET", "/api/labels", json!({})).await;
    assert_eq!(
        labels["data"],
        json!([{ "id": ana_label, "name": "Vip", "color": "blue", "contacts": 0, "deals": 0 }])
    );
    let checklist = format!("{}/checklist", ana.deal);
    let (_, items) = call(&router, &ana.session, "GET", &checklist, json!({})).await;
    assert_eq!(
        items["data"],
        json!([{ "id": ana_item, "version": 1, "text": "Matrícula", "done": false }])
    );

    for (role, reads, writes) in [
        ("owner", 200, true),
        ("admin", 200, true),
        ("broker", 200, true),
        ("assistant", 200, true),
        ("finance", 403, false),
    ] {
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(bia_person.user_id)
            .execute(&pool)
            .await
            .unwrap();
        let checklist = format!("{}/checklist", bia.deal);
        for uri in ["/api/labels", checklist.as_str()] {
            let (status, _) = call(&router, &bia.session, "GET", uri, json!({})).await;
            assert_eq!(status, reads, "{role} {uri}");
        }
        let named = json!({ "name": format!("Etiqueta {role}"), "color": "red" });
        for (method, uri, body, allowed) in [
            ("POST", "/api/labels".to_string(), named, 201),
            ("PATCH", format!("/api/labels/{bia_label}"), json!({}), 200),
            ("PATCH", format!("{}/labels", bia.contact), json!({}), 200),
            ("PATCH", format!("{}/labels", bia.deal), json!({}), 200),
            ("POST", checklist, new_item.clone(), 201),
        ] {
            let (status, _) = call(&router, &bia.session, method, &uri, body).await;
            let expected = if writes { allowed } else { 403 };
            assert_eq!(status, expected, "{role} {method} {uri}");
        }
    }
    for (method, uri) in [
        ("GET", "/api/labels".to_string()),
        ("DELETE", format!("/api/labels/{bia_label}")),
        ("GET", format!("{}/checklist", bia.deal)),
    ] {
        let (status, _) = call(&router, "", method, &uri, json!({})).await;
        assert_eq!(status, 401, "{method} {uri}");
    }
    app.close().await;
}
