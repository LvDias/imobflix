use super::*;

pub(super) async fn contact(router: &Router, session: &str, body: Value) -> String {
    let (status, answer) = call(router, session, "POST", "/api/contacts", body).await;
    assert_eq!(status, 201, "{answer}");
    answer["data"]["id"].as_str().unwrap().into()
}

pub(super) async fn property(router: &Router, session: &str, changes: Value) -> String {
    let mut body = properties::body();
    for (field, value) in changes.as_object().into_iter().flatten() {
        body[field] = value.clone();
    }
    let (status, answer) = call(router, session, "POST", "/api/properties", body).await;
    assert_eq!(status, 201, "{answer}");
    answer["data"]["id"].as_str().unwrap().into()
}

pub(super) async fn set_owners(
    router: &Router,
    session: &str,
    id: &str,
    (version, contact_ids): (i64, &[&str]),
) -> (u16, Value) {
    let body = json!({ "version": version, "contact_ids": contact_ids });
    let uri = format!("/api/properties/{id}/owners");
    call(router, session, "PUT", &uri, body).await
}

pub(super) async fn takes_the_role(pool: &PgPool, person: &Person, of: &Person, role: &str) {
    sqlx::query("UPDATE auth.members SET workspace_id = $1, role = $2 WHERE user_id = $3")
        .bind(of.workspace_id)
        .bind(role)
        .bind(person.user_id)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn an_owner_is_a_customer_and_each_role_reaches_only_its_part(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let session = owner.sign_in(&router).await;
    let captured =
        json!({ "name": "Rui Inventado", "whatsapp": "62900000008", "source": "capture" });
    let rui = contact(&router, &session, captured).await;
    let id = property(&router, &session, json!({})).await;
    let owners = format!("/api/properties/{id}/owners");
    let owned = format!("/api/properties/of-owner/{rui}");
    let (status, set) = set_owners(&router, &session, &id, (1, &[&rui])).await;
    assert_eq!(status, 200, "{set}");
    let expected = json!({ "property_version": 2, "owners": [{ "contact_id": rui,
        "name": "Rui Inventado", "whatsapp": "+5562900000008", "is_removed": false }] });
    assert_eq!(set["data"], expected);

    let other = bia.sign_in(&router).await;
    let other_contact = json!({ "name": "Outra Inventada", "whatsapp": "62900000007" });
    let other_contact = contact(&router, &other, other_contact).await;
    let other_property = property(&router, &other, json!({})).await;
    assert_eq!(get_as(&router, &other, &owners).await.0, 404);
    assert_eq!(get_as(&router, &other, &owned).await.0, 404);
    let crossed = set_owners(&router, &other, &id, (2, &[])).await;
    assert_eq!(crossed.0, 404);
    let crossed = set_owners(&router, &other, &other_property, (1, &[&rui])).await;
    let unknown = Uuid::now_v7().to_string();
    let missing = set_owners(&router, &other, &other_property, (1, &[&unknown])).await;
    assert_eq!((crossed.0, &crossed.1), (422, &missing.1));
    assert_eq!(crossed.1["error"]["field"], "contact_ids");
    let of_theirs = format!("/api/properties/of-owner/{other_contact}");
    assert_eq!(get_as(&router, &session, &of_theirs).await.0, 404);

    let session = bia.sign_in(&router).await;
    for (role, read, write) in [
        ("broker", 200, 200),
        ("assistant", 200, 200),
        ("admin", 200, 200),
        ("finance", 403, 403),
    ] {
        takes_the_role(&pool, &bia, &owner, role).await;
        let listed = get_as(&router, &session, &owners).await;
        let of_rui = get_as(&router, &session, &owned).await;
        let same = set_owners(&router, &session, &id, (2, &[&rui])).await;
        let got = [listed.0.as_u16(), of_rui.0.as_u16(), same.0];
        assert_eq!(got, [read, read, write], "{role}");
        if read == 200 {
            assert_eq!(listed.1["data"], expected);
            assert_eq!(of_rui.1["data"][0]["id"], *id);
        }
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_name_of_an_owner_reaches_neither_the_property_nor_its_history_nor_the_audit(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let body = json!({ "name": "Nome Reservado", "whatsapp": "62987654321" });
    let reserved = contact(&router, &session, body).await;
    let id = property(&router, &session, json!({})).await;
    let set = set_owners(&router, &session, &id, (1, &[&reserved])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    dispatch_all(&pool).await;
    let stored: String = sqlx::query_scalar(
        "SELECT concat((SELECT string_agg(t::text, ' ') FROM properties.properties t), \
         (SELECT string_agg(t::text, ' ') FROM properties.owners t), \
         (SELECT string_agg(t::text, ' ') FROM properties.history t), \
         (SELECT string_agg(payload::text, ' ') FROM kernel.outbox), \
         (SELECT string_agg(changes::text, ' ') FROM audit.records))",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(stored.contains(&reserved) && stored.contains("{owners}"));
    assert!(!stored.contains("Reservado") && !stored.contains("987654321"));
    let history = format!("/api/properties/{id}/history");
    let (status, history) = get_as(&router, &session, &history).await;
    assert_eq!(status, 200);
    assert!(!history.to_string().contains("Reservado"));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_registry_number_follows_the_permission_of_documents_and_is_stored_encrypted(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let session = owner.sign_in(&router).await;
    let id = property(&router, &session, json!({})).await;
    let twin = property(&router, &session, json!({})).await;
    let of = |id: &str| format!("/api/properties/{id}/registry-number");
    let number =
        |version: i64, value: &str| json!({ "version": version, "registry_number": value });
    let api =
        async |method: &str, uri: &str, body| call(&router, &session, method, uri, body).await;
    let (status, saved) = api("PUT", &of(&id), number(1, "98.765.432")).await;
    let masked = json!({ "property_version": 2, "masked": "••.•••.•32" });
    assert_eq!((status, &saved["data"]), (200, &masked));
    let same = "/api/properties/matches/registry-number";
    let search = json!({ "registry_number": "98765432", "except_id": twin });
    let (_, found) = api("POST", same, search.clone()).await;
    assert_eq!(found["data"][0]["id"], *id);
    assert_eq!(found["data"].as_array().unwrap().len(), 1);
    assert!(!found.to_string().contains("432"));
    let reveals = format!("{}/reveals", of(&id));
    let (_, revealed) = api("POST", &reveals, Value::Null).await;
    assert_eq!(revealed["data"]["value"], "98.765.432");

    let other = bia.sign_in(&router).await;
    let theirs = property(&router, &other, json!({})).await;
    let copied = call(
        &router,
        &other,
        "PUT",
        &of(&theirs),
        number(1, "98.765.432"),
    )
    .await;
    assert_eq!(copied.0, 200);
    let hashes: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT registry_number_hash) FROM properties.properties",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(hashes, 2);
    let found = call(&router, &other, "POST", same, search.clone()).await.1;
    assert_eq!(found["data"][0]["id"], *theirs);
    assert_eq!(get_as(&router, &other, &of(&id)).await.0, 404);
    assert_eq!(
        call(&router, &other, "POST", &reveals, Value::Null).await.0,
        404
    );
    let crossed = call(&router, &other, "PUT", &of(&id), number(2, "1")).await;
    assert_eq!(crossed.0, 404);

    let session = bia.sign_in(&router).await;
    for (role, expected) in [
        ("broker", 200),
        ("assistant", 403),
        ("finance", 403),
        ("admin", 200),
    ] {
        takes_the_role(&pool, &bia, &owner, role).await;
        let got = [
            get_as(&router, &session, &of(&id)).await.0.as_u16(),
            call(&router, &session, "POST", &reveals, Value::Null)
                .await
                .0,
            call(&router, &session, "POST", same, search.clone())
                .await
                .0,
            call(&router, &session, "PUT", &of(&id), number(2, "98.765.432"))
                .await
                .0,
        ];
        assert_eq!(got, [expected; 4], "{role}");
        let shown = get_as(&router, &session, &format!("/api/properties/{id}"))
            .await
            .1;
        assert!(!shown.to_string().contains("registry"));
    }

    dispatch_all(&pool).await;
    let stored: String = sqlx::query_scalar(
        "SELECT concat((SELECT string_agg(t::text || encode(registry_number, 'escape'), ' ') \
          FROM properties.properties t), \
         (SELECT string_agg(t::text, ' ') FROM properties.history t), \
         (SELECT string_agg(payload::text, ' ') FROM kernel.outbox), \
         (SELECT string_agg(changes::text, ' ') FROM audit.records))",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(stored.contains("{registry_number}"));
    for clear in ["98.765.432", "98765432", "765.432"] {
        assert!(!stored.contains(clear), "{clear}");
    }
    let revealed: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit.records WHERE action = 'revealed'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(revealed, 3);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn revealing_customers_and_registry_numbers_counts_together(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let owner = Person::ana(&pool).await;
    let session = owner.sign_in(&router).await;
    let body = json!({ "name": "Rui Inventado", "whatsapp": "62900000008", "rg": "1234567" });
    let rui = contact(&router, &session, body).await;
    let id = property(&router, &session, json!({})).await;
    let number = json!({ "version": 1, "registry_number": "12345" });
    let uri = format!("/api/properties/{id}/registry-number");
    assert_eq!(call(&router, &session, "PUT", &uri, number).await.0, 200);
    let of_customer = format!("/api/contacts/{rui}/reveals");
    let field = json!({ "field": "rg" });
    for _ in 0..30 {
        let revealed = call(&router, &session, "POST", &of_customer, field.clone()).await;
        assert_eq!(revealed.0, 200);
    }
    let refused = call(
        &router,
        &session,
        "POST",
        &format!("{uri}/reveals"),
        Value::Null,
    )
    .await;
    assert_eq!(refused.0, 429, "{}", refused.1);
}
