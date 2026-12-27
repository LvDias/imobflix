use std::time::{Duration, Instant};

use async_trait::async_trait;
use shared_kernel::{Storage, UseCaseError};

use super::uploads::{JPG, upload};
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

fn flat_of_the_owner(unit: &str) -> Value {
    json!({
        "title": "Título reservado", "zip_code": "74000001", "street": "Rua Reservada",
        "number": "987", "unit": unit, "condominium_name": "Condomínio Reservado",
        "district": "Bairro Reservado", "description": "Descrição reservada",
        "private_notes": "Nota reservada", "reference_points": ["Ponto reservado"],
        "bedrooms": 3, "private_area": "82.5",
    })
}

#[sqlx::test(migrations = false)]
async fn an_owner_is_exported_merged_and_anonymized_with_what_they_own(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let api =
        async |method: &str, uri: &str, body| call(&router, &session, method, uri, body).await;
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let rui = contact(&router, &session, person("Rui Inventado")).await;
    let twin = contact(&router, &session, person("Rui Repetido")).await;
    let lia = json!({ "name": "Lia Vizinha", "whatsapp": "62911112222" });
    let lia = contact(&router, &session, lia).await;
    let mut ids = Vec::new();
    for (unit, owners) in [
        ("1", vec![rui.as_str()]),
        ("2", vec![&rui, &lia]),
        ("3", vec![&twin]),
        ("4", vec![&rui, &twin]),
    ] {
        let id = property(&router, &session, flat_of_the_owner(unit)).await;
        let number = json!({ "version": 1, "registry_number": format!("55.443.{unit}") });
        let uri = format!("/api/properties/{id}/registry-number");
        assert_eq!(api("PUT", &uri, number).await.0, 200);
        let set = set_owners(&router, &session, &id, (2, &owners)).await;
        assert_eq!(set.0, 200, "{}", set.1);
        ids.push(id);
    }
    let [alone, shared, removed, both] = ids.try_into().unwrap();
    let uri = |id: &str| format!("/api/properties/{id}");
    let removal = format!("{}?version=3", uri(&removed));
    assert_eq!(api("DELETE", &removal, Value::Null).await.0, 204);

    let refused = api("DELETE", &format!("/api/contacts/{rui}"), Value::Null).await;
    assert_eq!(refused.0, 409);
    let message = refused.1["error"]["message"].as_str().unwrap().to_string();
    assert!(message.contains("proprietário de um imóvel"), "{message}");

    let body = json!({ "version": 1, "other_id": twin, "other_version": 1 });
    let merged = api("POST", &format!("/api/contacts/{rui}/merge"), body).await;
    assert_eq!(merged.0, 200, "{}", merged.1);
    let (_, owners) = get_as(&router, &session, &format!("{}/owners", uri(&both))).await;
    assert_eq!(owners["data"]["property_version"], 4);
    assert_eq!(owners["data"]["owners"].as_array().unwrap().len(), 1);

    let (status, export) = api("POST", &format!("/api/contacts/{rui}/exports"), json!({})).await;
    assert_eq!(status, 200, "{export}");
    let exported = export["data"]["properties"].as_array().unwrap();
    let got: Vec<_> = exported
        .iter()
        .map(|one| (&one["code"], &one["is_removed"], &one["registry_number"]))
        .collect();
    assert_eq!(
        got,
        [
            (&json!("IM-0001"), &json!(false), &json!("55.443.1")),
            (&json!("IM-0002"), &json!(false), &json!("55.443.2")),
            (&json!("IM-0003"), &json!(true), &json!("55.443.3")),
            (&json!("IM-0004"), &json!(false), &json!("55.443.4")),
        ]
    );
    assert_eq!(exported[0]["private_notes"], "Nota reservada");
    for of_lia in ["Vizinha", "911112222", &lia] {
        assert!(!export.to_string().contains(of_lia), "{of_lia}");
    }

    let anonymization = format!("/api/contacts/{rui}/anonymize");
    let (status, preview) = get_as(&router, &session, &anonymization).await;
    assert_eq!(status, 200, "{preview}");
    let previewed = preview["data"]["properties"].as_array().unwrap();
    let others: Vec<_> = previewed
        .iter()
        .map(|one| &one["has_other_owners"])
        .collect();
    assert_eq!(others, [false, true, false, false]);
    let old_form = get_as(&router, &session, &uri(&alone)).await.1["data"]["version"].clone();
    let done = anonymize(&router, &session, &rui, "Rui Inventado").await;
    assert_eq!(done, 204);

    let (_, shown) = get_as(&router, &session, &uri(&alone)).await;
    assert_eq!(shown["data"]["title"], "Apartamento, Goiânia");
    assert_eq!(shown["data"]["status"], "off_market");
    assert_eq!(shown["data"]["sale_price_cents"], 100);
    assert!(shown["data"]["anonymized_at"].is_string());
    for (query, expected) in [
        ("status=all", vec![&both, &alone, &shared]),
        (
            "status=all&without_anonymized=false",
            vec![&both, &alone, &shared],
        ),
        ("status=all&without_anonymized=true", vec![&shared]),
        ("status=off_market&without_anonymized=true", vec![]),
    ] {
        let (_, page) = get_as(&router, &session, &format!("/api/properties?{query}")).await;
        let mut found: Vec<_> = page["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| &one["id"])
            .collect();
        let mut expected: Vec<_> = expected.into_iter().map(|id| json!(id)).collect();
        found.sort_by_key(|id| id.to_string());
        expected.sort_by_key(|id| id.to_string());
        assert_eq!(found, expected.iter().collect::<Vec<_>>(), "{query}");
        assert_eq!(page["meta"]["total"], expected.len(), "{query}");
    }
    let (_, history) = get_as(&router, &session, &format!("{}/history", uri(&alone))).await;
    let last = &history["data"][0];
    let change = [&last["kind"], &last["to_status"], &last["changed_by"]];
    let expected = [json!("status_changed"), json!("off_market"), Value::Null];
    assert_eq!(change, expected.each_ref(), "{history}");
    let version = shown["data"]["version"].as_i64().unwrap();
    for version in [old_form.as_i64().unwrap(), version] {
        let edit = json!({ "version": version, "street": "Rua Reservada" });
        assert_eq!(api("PATCH", &uri(&alone), edit).await.0, 409);
        let status = json!({ "version": version, "status": "available" });
        assert_eq!(
            api("PUT", &format!("{}/status", uri(&alone)), status)
                .await
                .0,
            409
        );
        let set = set_owners(&router, &session, &alone, (version, &[&lia])).await;
        assert_eq!(set.0, 409);
        let number = json!({ "version": version, "registry_number": "1" });
        let of_number = format!("{}/registry-number", uri(&alone));
        assert_eq!(api("PUT", &of_number, number).await.0, 409);
    }
    let removal = format!("{}?version={version}", uri(&alone));
    assert_eq!(api("DELETE", &removal, Value::Null).await.0, 204);
    let (_, listed) = get_as(&router, &session, "/api/properties/removed").await;
    assert!(listed["data"].as_array().unwrap().is_empty());
    for id in [&alone, &removed] {
        let restored = api("POST", &format!("{}/restoration", uri(id)), Value::Null).await;
        assert_eq!(restored.0, 404);
    }
    let set = set_owners(&router, &session, &shared, (4, &[&rui])).await;
    assert_eq!(
        (set.0, &set.1["error"]["field"]),
        (422, &json!("contact_ids"))
    );
    let (_, kept) = get_as(&router, &session, &uri(&shared)).await;
    assert_eq!(kept["data"]["street"], "Rua Reservada");
    let revealed = format!("{}/registry-number/reveals", uri(&shared));
    let (_, revealed) = api("POST", &revealed, Value::Null).await;
    assert_eq!(revealed["data"]["value"], "55.443.2");

    dispatch_all(&pool).await;
    let stored: String = sqlx::query_scalar(
        "SELECT concat((SELECT string_agg(t::text, ' ') FROM properties.properties t WHERE id <> $1::uuid), \
         (SELECT string_agg(t::text, ' ') FROM properties.owners t), \
         (SELECT string_agg(t::text, ' ') FROM properties.history t), \
         (SELECT string_agg(payload::text, ' ') FROM kernel.outbox), \
         (SELECT string_agg(changes::text, ' ') FROM audit.records))",
    )
    .bind(&shared)
    .fetch_one(&pool)
    .await
    .unwrap();
    let ids_and_times =
        "[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}|\\d{4}-\\d\\d-\\d\\d[ T][\\d:.+Z-]+";
    let stored: String = sqlx::query_scalar("SELECT regexp_replace($1, $2, '', 'g')")
        .bind(stored)
        .bind(ids_and_times)
        .fetch_one(&pool)
        .await
        .unwrap();
    for original in [
        "eservad",
        "74000001",
        "987",
        "Inventado",
        "900000008",
        "443",
    ] {
        assert!(!stored.contains(original), "{original}: {stored}");
    }
    let audited: Value = sqlx::query_scalar(
        "SELECT changes -> 'property_ids' FROM audit.records WHERE changes ? 'anonymized'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audited.as_array().unwrap().len(), 3);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn nobody_becomes_an_owner_while_being_removed_merged_or_anonymized(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let kept = json!({ "name": "Fica Inventada", "whatsapp": "62900000003" });
    let kept = contact(&router, &session, kept).await;
    let mut version = 1;
    for round in 0..12 {
        let body = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
        let rui = contact(&router, &session, body).await;
        let id = property(&router, &session, flat_of_the_owner("1")).await;
        let of_rui = format!("/api/contacts/{rui}");
        let (method, uri, body) = match round % 3 {
            0 => ("DELETE", of_rui, Value::Null),
            1 => (
                "POST",
                format!("/api/contacts/{kept}/merge"),
                json!({ "version": version, "other_id": rui, "other_version": 1 }),
            ),
            _ => (
                "POST",
                format!("{of_rui}/anonymize"),
                json!({ "name": "Rui Inventado", "erased_property_ids": [id] }),
            ),
        };
        let owners = [rui.as_str()];
        let (linked, left) = tokio::join!(
            set_owners(&router, &session, &id, (1, &owners)),
            call(&router, &session, method, &uri, body)
        );
        assert!([200, 422].contains(&linked.0), "{round} {linked:?}");
        let has_left = [200, 204].contains(&left.0);
        version += i64::from(round % 3 == 1 && has_left);
        assert!(
            has_left || (method == "DELETE" && left.0 == 409),
            "{round} {left:?}"
        );
        let wrong: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.owners o JOIN customers.contacts c ON c.id = o.contact_id \
             WHERE c.deleted_at IS NOT NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(wrong, 0, "{round} {linked:?} {left:?}");
    }
    app.close().await;
}

/// Gray, 640 pixels wide, so it has two versions.
const WIDE_PNG: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x02\x80\x00\x00\x00\x02\x08\x00\x00\x00\x00\xed\x41\x32\x05\x00\x00\x00\x16\x49\x44\x41\x54\x78\xda\x63\x68\x18\x05\xa3\x60\x00\x01\xc3\x68\x10\x8c\x82\x81\x04\x00\xe2\xe0\x80\x1f\x5b\x07\x4d\x2a\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

#[sqlx::test(migrations = false)]
async fn the_photos_leave_with_the_owner_and_an_emptied_property_takes_no_more(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let (auth, customers) = assistant_locks::contexts(&app);
    let storage = customers.storage.clone();
    let context =
        crate::property_members::properties_context(app.clone(), &auth, &customers, roomy());
    let router = showing_the_active_account(http::router(
        app.clone(),
        auth,
        customers,
        assistant_on(),
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    ));
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let rui = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
    let rui = contact(&router, &session, rui).await;
    let lia = json!({ "name": "Lia Vizinha", "whatsapp": "62911112222" });
    let lia = contact(&router, &session, lia).await;
    let mut ids = Vec::new();
    for owners in [vec![rui.as_str()], vec![&rui, &lia]] {
        let id = property(&router, &session, json!({})).await;
        let set = set_owners(&router, &session, &id, (1, &owners)).await;
        assert_eq!(set.0, 200, "{}", set.1);
        ids.push(id);
    }
    let send = async |id: &str| {
        let key = Uuid::now_v7();
        let uri = format!("/api/properties/{id}/photos?action_id={key}&batch_id={key}&place=1");
        let bytes = [WIDE_PNG, key.as_bytes()].concat();
        upload(&router, &session, ("POST", &uri), bytes).await
    };
    for id in &ids {
        assert_eq!(send(id).await.0, 201);
    }
    let files = async || {
        let listed = storage.list(ana.workspace_id, "property-photos").await;
        listed.unwrap()
    };
    let preparing = tokio::spawn(::properties::prepare_photos(context));
    let mut waited = 0;
    while files().await.len() < 6 || still_preparing(&pool).await {
        waited += 1;
        assert!(waited < 200, "{:?}", files().await);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    preparing.abort();

    let done = anonymize(&router, &session, &rui, "Rui Inventado").await;
    assert_eq!(done, 204);

    let left: Vec<(String, String)> =
        sqlx::query_as("SELECT property_id::text, file_id::text FROM properties.photos")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].0, ids[1]);
    let mut kept = files().await;
    kept.sort_unstable();
    let folder = format!("property-photos/{}", left[0].1);
    let expected = ["320.webp", "640.webp", "original"].map(|name| format!("{folder}/{name}"));
    assert_eq!(kept, expected);
    assert_eq!(send(&ids[0]).await, (409, json!("refused"), false));
    assert_eq!(send(&ids[1]).await.0, 201);
    assert_eq!(files().await.len(), 4);
    app.close().await;
}

async fn still_preparing(pool: &PgPool) -> bool {
    sqlx::query_scalar("SELECT bool_or(status = 'preparing') FROM properties.photos")
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Anonymizes the owner when the file of a photo arrives: after the first check and before the photo is recorded.
pub(super) enum Act {
    /// Rui, by the id.
    Anonymize(String),
    Delete(String),
}

/// Does it when the file is in the storage and is not recorded yet.
pub(super) struct ActsMeanwhile {
    pub storage: Arc<dyn Storage>,
    pub router: Router,
    pub session: String,
    pub act: Act,
}

/// The body of anonymizing, with what the preview says now that goes.
pub(super) async fn shown_to_go(router: &Router, session: &str, id: &str, name: &str) -> Value {
    let uri = format!("/api/contacts/{id}/anonymize");
    let (status, preview) = get_as(router, session, &uri).await;
    assert_eq!(status, 200, "{preview}");
    let of = |list: &str| preview["data"][list].as_array().unwrap().iter();
    let properties: Vec<&Value> = of("properties")
        .filter(|property| property["has_other_owners"] == false)
        .map(|property| &property["id"])
        .collect();
    let authorizations: Vec<&Value> = of("erased_property_authorizations")
        .flat_map(|line| line["ids"].as_array().unwrap())
        .collect();
    let rental_files: Vec<&Value> = of("erased_rental_files").map(|file| &file["id"]).collect();
    let units: Vec<&Value> = of("leaving_units").map(|unit| &unit["id"]).collect();
    let reservations: Vec<&Value> = of("leaving_units")
        .flat_map(|unit| unit["reservation_ids"].as_array().unwrap())
        .collect();
    json!({ "name": name, "erased_property_ids": properties,
        "erased_authorization_ids": authorizations, "erased_rental_file_ids": rental_files,
        "leaving_unit_ids": units, "leaving_reservation_ids": reservations })
}

/// As the screen does: what the preview says now is what may go.
pub(super) async fn anonymize(router: &Router, session: &str, id: &str, name: &str) -> u16 {
    let body = shown_to_go(router, session, id, name).await;
    let uri = format!("/api/contacts/{id}/anonymize");
    call(router, session, "POST", &uri, body).await.0
}

#[async_trait]
impl Storage for ActsMeanwhile {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        let stored = self.storage.put(workspace_id, key, bytes, content_type);
        stored.await?;
        let (router, session) = (&self.router, self.session.as_str());
        let done = match &self.act {
            Act::Anonymize(id) => anonymize(router, session, id, "Rui Inventado").await,
            Act::Delete(uri) => call(router, session, "DELETE", uri, Value::Null).await.0,
        };
        assert_eq!(done, 204);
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
        self.storage
            .presigned_get(workspace_id, key, expires_in)
            .await
    }
    async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.storage.delete(workspace_id, key).await
    }
    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        self.storage.list(workspace_id, folder).await
    }
}

#[sqlx::test(migrations = false)]
async fn a_photo_on_its_way_while_the_owner_is_anonymized_leaves_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let rui = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
    let rui = contact(&router, &session, rui).await;
    let id = property(&router, &session, json!({})).await;
    let set = set_owners(&router, &session, &id, (1, &[&rui])).await;
    assert_eq!(set.0, 200, "{}", set.1);

    let (auth, mut customers) = assistant_locks::contexts(&app);
    let storage = customers.storage.clone();
    customers.storage = Arc::new(ActsMeanwhile {
        storage: storage.clone(),
        router,
        session: session.clone(),
        act: Act::Anonymize(rui),
    });
    let sending = showing_the_active_account(http::router(
        app.clone(),
        auth,
        customers,
        assistant_on(),
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    ));
    let key = Uuid::now_v7();
    let uri = format!("/api/properties/{id}/photos?action_id={key}&batch_id={key}&place=1");
    let refused = upload(&sending, &session, ("POST", &uri), JPG.to_vec()).await;
    assert_eq!(refused, (409, json!("refused"), false));

    let photos: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(photos, 0);
    let files = storage.list(ana.workspace_id, "property-photos").await;
    assert!(files.unwrap().is_empty());
    app.close().await;
}

/// The rows and the total of a search of the properties.
async fn searched(router: &Router, session: &str, body: Value) -> (Vec<Value>, Value) {
    let uri = "/api/properties/searches";
    let (status, mut answer) = call(router, session, "POST", uri, body).await;
    assert_eq!(status, 200, "{answer}");
    let mut rows = answer["data"].take();
    let ids = rows.as_array_mut().unwrap().iter_mut();
    (
        ids.map(|row| row["id"].take()).collect(),
        answer["meta"]["total"].take(),
    )
}

#[sqlx::test(migrations = false)]
async fn a_property_is_found_by_the_name_of_its_owner(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let on = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let session = owner.sign_in(&on).await;
    let body = json!({ "name": "José  Conceição", "whatsapp": "62900000008" });
    let jose = contact(&on, &session, body).await;
    let body = json!({ "name": "Rui Inventado", "whatsapp": "62900000007" });
    let rui = contact(&on, &session, body).await;
    let mut of_jose = Vec::new();
    for owners in [&[&*jose][..], &[&*rui, &*jose], &[&*rui]] {
        let id = property(&on, &session, json!({})).await;
        let set = set_owners(&on, &session, &id, (1, owners)).await;
        assert_eq!(set.0, 200, "{}", set.1);
        if owners.contains(&&*jose) {
            of_jose.push(json!(id));
        }
    }
    let titled = property(&on, &session, json!({ "title": "Casa do JOSÉ" })).await;

    for text in ["conceicao", "SÉ CONC", " josé   conceição "] {
        let (mut ids, total) = searched(&on, &session, json!({ "text": text })).await;
        ids.sort_by_key(Value::to_string);
        assert_eq!((&ids, total), (&of_jose, json!(2)), "{text}");
    }
    let mut pages = Vec::new();
    for page in 1..=2 {
        let body = json!({ "text": "jose", "page": page, "per_page": 2 });
        let (ids, total) = searched(&on, &session, body).await;
        assert_eq!(total, 3);
        pages.extend(ids);
    }
    pages.sort_by_key(Value::to_string);
    assert_eq!(pages, [&of_jose[..], &[json!(titled)]].concat());
    let filtered = json!({ "text": "conceicao", "status": "sold" });
    assert_eq!(searched(&on, &session, filtered).await, (vec![], json!(0)));
    let nothing = (vec![], json!(0));
    for text in ["62900000008", "Ninguém"] {
        let found = searched(&on, &session, json!({ "text": text })).await;
        assert_eq!(found, nothing, "{text}");
    }
    let listed = get_as(&on, &session, "/api/properties?text=conceicao").await;
    assert_eq!(
        listed.1["meta"]["total"], 0,
        "only the search has the owners"
    );
    let other = bia.sign_in(&on).await;
    let found = searched(&on, &other, json!({ "text": "conceicao" })).await;
    assert_eq!(found, nothing, "another account");

    let removal = "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1::uuid";
    sqlx::query(removal)
        .bind(&jose)
        .execute(&pool)
        .await
        .unwrap();
    let found = searched(&on, &session, json!({ "text": "conceicao" })).await;
    assert_eq!(found, nothing, "a removed customer");

    let off = properties::configured(
        &app,
        AuthConfig {
            owner_search_enabled: false,
            ..auth_config()
        },
    );
    let is_on = async |router: &Router| {
        let (_, me) = get_as(router, &session, "/api/me").await;
        me["data"].get("owner_search_enabled").cloned()
    };
    assert_eq!(is_on(&on).await, Some(json!(true)));
    assert_eq!(is_on(&off).await, None);
    let uri = "/api/properties/searches";
    for body in [json!({ "text": "rui" }), json!([])] {
        assert_eq!(call(&off, &session, "POST", uri, body).await.0, 404);
    }
}

/// One account with 20,000 customers, each the owner of one property.
#[ignore = "a measure, to read: cargo test -p app --release measure_the_search_by_owner -- --ignored --nocapture"]
#[sqlx::test(migrations = false)]
async fn measure_the_search_by_owner_with_20_000_properties(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    for sql in [
        "INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, \
         first_contact_on, legal_basis, version, created_at, updated_at) \
         SELECT gen_random_uuid(), $1, 'person', 'Cliente ' || n, '', '{}', current_date, 'consent', 1, now(), now() \
         FROM generate_series(1, 20000) n",
        "INSERT INTO properties.properties (id, workspace_id, action_id, code_number, \
         registered_by_member_id, purpose, category, status, title, title_is_manual, \
         sale_price_cents, guarantees, state, city, district, reference_points, version, created_at, updated_at) \
         SELECT c.id, $1, c.id, split_part(c.name, ' ', 2)::int, c.id, 'sale', 'house', 'available', \
         'Casa', true, 100, '{}', 'GO', 'Goiânia', 'Centro', '{}', 1, now(), now() \
         FROM customers.contacts c WHERE c.workspace_id = $1",
        "INSERT INTO properties.owners (workspace_id, property_id, contact_id, linked_by_member_id, linked_at) \
         SELECT $1, c.id, c.id, c.id, now() FROM customers.contacts c WHERE c.workspace_id = $1",
    ] {
        let filled = sqlx::query(sql).bind(ana.workspace_id).execute(&pool);
        assert_eq!(filled.await.unwrap().rows_affected(), 20_000);
    }
    sqlx::raw_sql(
        "ANALYZE customers.contacts; ANALYZE properties.properties; ANALYZE properties.owners",
    )
    .execute(&pool)
    .await
    .unwrap();
    for (text, expected) in [("cliente", 20_000), ("cliente 1999", 11), ("ninguem", 0)] {
        let mut times = Vec::new();
        for _ in 0..5 {
            let started = Instant::now();
            let (_, total) = searched(&router, &session, json!({ "text": text })).await;
            times.push(started.elapsed());
            assert_eq!(total, expected, "{text}");
        }
        println!("{text}: {expected} properties, {times:?}");
    }
    app.close().await;
}
