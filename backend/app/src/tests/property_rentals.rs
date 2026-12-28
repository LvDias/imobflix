use super::customer_ownership::{agency, wait_for_locks};
use super::deal_properties::{read, spawn};
use super::property_owners::{
    Act, ActsMeanwhile, contact, property, set_owners, shown_to_go, takes_the_role,
};
use super::uploads::{JPG, upload};
use super::*;

/// A property of Rui, and the body that rents it to Lia.
pub(super) struct Ready {
    pub rui: String,
    pub lia: String,
    pub rentals: String,
    pub registration: Value,
}

pub(super) async fn ready(router: &Router, session: &str) -> Ready {
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let rui = contact(router, session, person("Rui Inventado")).await;
    let lia = contact(router, session, person("Lia Inventada")).await;
    let id = property(router, session, json!({ "purpose": "sale_and_rent" })).await;
    let owned = set_owners(router, session, &id, (1, &[&rui])).await;
    assert_eq!(owned.0, 200, "{}", owned.1);
    let terms = json!({ "kind": "residential", "landlord_ids": [&rui], "tenant_ids": [&lia],
        "starts_on": "2026-01-01", "has_no_end": true, "rent_cents": 250_000, "due_day": 5 });
    Ready {
        rui,
        lia,
        rentals: format!("/api/properties/{id}/rentals"),
        registration: json!({ "property_version": 2, "terms": terms }),
    }
}

/// With the role that the API has in production, and the permissions that each role really has.
#[sqlx::test(migrations = false)]
async fn each_role_reaches_a_rental_as_the_files_of_customers(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let session = owner.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let (all, registration) = (&ready.rentals, &ready.registration);
    let key = Uuid::now_v7();
    let register = async |session: &str| {
        let uri = format!("{all}?action_id={key}");
        call(&router, session, "POST", &uri, registration.clone()).await
    };
    let saved = register(&session).await;
    assert_eq!(saved.0, 201, "{}", saved.1);

    let situation = format!("{all}/situation");
    let of_lia = format!("/api/properties/rentals-of/{}", ready.lia);
    let answers = async |session: &str| {
        let mut statuses = Vec::new();
        for uri in [
            situation.as_str(),
            "/api/properties/rental-notices",
            all.as_str(),
            of_lia.as_str(),
        ] {
            statuses.push(get_as(&router, session, uri).await.0.as_u16());
        }
        statuses.push(register(session).await.0);
        statuses
    };
    let session = bia.sign_in(&router).await;
    assert_eq!(answers(&session).await, [404, 200, 404, 404, 404]);
    takes_the_role(&pool, &bia, &owner, "assistant").await;
    let session = bia.sign_in(&router).await;
    for (role, expected) in [
        ("assistant", [200, 200, 403, 403, 403]),
        ("finance", [403; 5]),
        // The key of somebody else finds nothing.
        ("broker", [200, 200, 200, 200, 404]),
        ("admin", [200, 200, 200, 200, 404]),
    ] {
        takes_the_role(&pool, &bia, &owner, role).await;
        assert_eq!(answers(&session).await, expected, "{role}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn an_ending_is_not_undone_after_somebody_left_the_list_of_customers(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let uri = format!("{}?action_id={}", ready.rentals, Uuid::now_v7());
    let body = ready.registration.clone();
    let (status, saved) = call(&router, &session, "POST", &uri, body).await;
    assert_eq!(status, 201, "{saved}");
    let rental = saved["data"]["id"].as_str().unwrap();
    let one = format!("{}/{rental}", ready.rentals);
    // Each statement of a change, with the role that the API has.
    let adjustment = json!({ "version": 1, "agreed_rent_cents": 300_000,
        "starts_on": "2026-02-01", "from_rent_cents": 250_000 });
    let uri = format!("{one}/adjustments");
    let (status, adjusted) = call(&router, &session, "POST", &uri, adjustment).await;
    assert_eq!(status, 200, "{adjusted}");
    let adjustment = adjusted["data"]["last_adjustment"]["id"].as_str().unwrap();
    let uri = format!("{one}/adjustments/{adjustment}?version=2");
    let undone = call(&router, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(undone.0, 200, "{}", undone.1);
    let ending = json!({ "version": 3, "ended_on": "2026-03-01" });
    let ended = call(&router, &session, "POST", &format!("{one}/ending"), ending).await;
    assert_eq!(ended.0, 200, "{}", ended.1);

    let gone = format!("/api/contacts/{}", ready.lia);
    let removed = call(&router, &session, "DELETE", &gone, Value::Null).await;
    assert_eq!(removed.0, 200, "{}", removed.1);
    let uri = format!("{one}/ending?version=4");
    let refused = call(&router, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(refused.0, 409, "{}", refused.1);
    assert_eq!(refused.1["error"]["code"], "refused");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_same_key_twice_at_the_same_instant_is_one_rental(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let uri = format!("{}?action_id={}", ready.rentals, Uuid::now_v7());
    let register = || {
        let body = ready.registration.clone();
        spawn(&router, &session, "POST", uri.clone(), body)
    };
    // Both already looked for the key, and found nothing.
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM properties.properties FOR UPDATE")
        .execute(&mut *held)
        .await
        .unwrap();
    let (one, other) = (register(), register());
    wait_for_locks(&pool, 2).await;
    held.commit().await.unwrap();
    let (one, other) = (one.await.unwrap(), other.await.unwrap());
    assert_eq!((one.0, other.0), (201, 201), "{} {}", one.1, other.1);
    assert_eq!(one.1["data"]["id"], other.1["data"]["id"]);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_customer_removed_while_the_rental_is_saved_does_not_enter_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    // Already removed, but not yet for who reads.
    let mut removal = pool.begin().await.unwrap();
    sqlx::query("UPDATE customers.contacts SET deleted_at = now() WHERE id = $1::uuid")
        .bind(&ready.lia)
        .execute(&mut *removal)
        .await
        .unwrap();
    let uri = format!("{}?action_id={}", ready.rentals, Uuid::now_v7());
    let body = ready.registration.clone();
    let registering = spawn(&router, &session, "POST", uri, body);
    wait_for_locks(&pool, 1).await;
    removal.commit().await.unwrap();
    let refused = registering.await.unwrap();
    assert_eq!(refused.0, 422, "{}", refused.1);
    let saved: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.rentals")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(saved, 0);
    app.close().await;
}

/// The answer is its address and its body, in version 1.
pub(super) async fn registered(
    router: &Router,
    session: &str,
    ready: &Ready,
    changes: Value,
) -> (String, Value) {
    let mut body = ready.registration.clone();
    for (field, value) in changes.as_object().unwrap() {
        body["terms"][field] = value.clone();
    }
    let uri = format!("{}?action_id={}", ready.rentals, Uuid::now_v7());
    let (status, saved) = call(router, session, "POST", &uri, body.clone()).await;
    assert_eq!(status, 201, "{saved}");
    let id = saved["data"]["id"].as_str().unwrap();
    (format!("{}/{id}", ready.rentals), body["terms"].clone())
}

/// It started and ended on these days. The answer is its address and its body, in version 2.
pub(super) async fn ended_rental(
    router: &Router,
    session: &str,
    ready: &Ready,
    changes: Value,
    ended_on: &str,
) -> (String, Value) {
    let (one, terms) = registered(router, session, ready, changes).await;
    let ending = json!({ "version": 1, "ended_on": ended_on, "reason": "Lia mudou de cidade" });
    let ended = call(router, session, "POST", &format!("{one}/ending"), ending).await;
    assert_eq!(ended.0, 200, "{}", ended.1);
    (one, terms)
}

pub(super) async fn anonymize(
    router: &Router,
    session: &str,
    id: &str,
    name: &str,
) -> (u16, Value) {
    let body = shown_to_go(router, session, id, name).await;
    let uri = format!("/api/contacts/{id}/anonymize");
    call(router, session, "POST", &uri, body).await
}

pub(super) fn long_ago() -> Value {
    json!({ "starts_on": "2018-01-01", "adjustment_index": "IGP-M, como a Lia pediu" })
}

#[sqlx::test(migrations = false)]
async fn a_rental_keeps_its_people_until_five_years_after_its_end(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (
        Person::ana(&pool).await,
        Person::bia(&pool, "assistant").await,
    );
    let session = owner.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let uri = format!("{}?action_id={}", ready.rentals, Uuid::now_v7());
    let body = ready.registration.clone();
    let (status, saved) = call(&router, &session, "POST", &uri, body).await;
    assert_eq!(status, 201, "{saved}");
    takes_the_role(&pool, &bia, &owner, "assistant").await;
    let assistant = bia.sign_in(&router).await;

    let in_force = "Esta pessoa está na locação em vigor do imóvel IM-0001. Os dados dela só podem ser apagados depois que a locação acabar.";
    let off = super::properties::turned_off(&app);
    for (id, name) in [(&ready.lia, "Lia Inventada"), (&ready.rui, "Rui Inventado")] {
        let preview = format!("/api/contacts/{id}/anonymize");
        let rentals = read(&router, &session, &preview).await["data"]["rentals"].clone();
        assert_eq!(
            (&rentals[0]["code"], &rentals[0]["allowed_on"]),
            (&json!("IM-0001"), &Value::Null)
        );
        // Also with the properties turned off, when nobody could end it.
        for router in [&router, &off] {
            let refused = anonymize(router, &session, id, name).await;
            assert_eq!(refused.0, 409, "{}", refused.1);
            assert_eq!(refused.1["error"]["message"], in_force);
        }
        let one = format!("/api/contacts/{id}");
        for (session, message) in [
            (&session, in_force),
            // It may not know that there is a rental.
            (
                &assistant,
                "Este cliente não pode ser removido agora. Peça a quem pode ver os documentos.",
            ),
        ] {
            let refused = call(&router, session, "DELETE", &one, Value::Null).await;
            assert_eq!(refused.0, 409, "{}", refused.1);
            assert_eq!(refused.1["error"]["message"], message);
        }
    }

    let rental = saved["data"]["id"].as_str().unwrap();
    let ending = json!({ "version": 1, "ended_on": "2026-03-01" });
    let uri = format!("{}/{rental}/ending", ready.rentals);
    let ended = call(&router, &session, "POST", &uri, ending).await;
    assert_eq!(ended.0, 200, "{}", ended.1);
    let one = format!("/api/contacts/{}", ready.lia);
    let removed = call(&router, &session, "DELETE", &one, Value::Null).await;
    assert_eq!(removed.0, 200, "{}", removed.1);
    // Removed from the list or not, what proves the contract stays.
    for (id, name) in [(&ready.lia, "Lia Inventada"), (&ready.rui, "Rui Inventado")] {
        let (status, answer) = anonymize(&router, &session, id, name).await;
        let error = &answer["error"];
        assert_eq!(
            (status, &error["code"]),
            (409, &json!("retention_period")),
            "{answer}"
        );
        assert_eq!(error["closed_on"], "2026-03-01");
        assert_eq!(error["allowed_on"], "2031-03-01");
        assert_eq!(
            (&error["of_rental"], &error["as_owner"]),
            (&json!(true), &json!(false))
        );
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_first_person_erased_takes_what_may_speak_of_them_and_the_rental_stays(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let mut changes = long_ago();
    changes["brokerage_cents"] = json!(250_000);
    let (one, terms) = ended_rental(&router, &session, &ready, changes, "2020-06-01").await;
    let files = format!("{one}/files");
    let contract = format!("{files}?kind=contract");
    let sent = upload(&router, &session, ("POST", &contract), JPG.to_vec()).await;
    assert_eq!(sent.0, 201);
    let file = read(&router, &session, &files).await["data"][0]["id"].clone();

    let export = async |id: &str| {
        let uri = format!("/api/contacts/{id}/exports");
        let (status, export) = call(&router, &session, "POST", &uri, Value::Null).await;
        assert_eq!(status, 200, "{export}");
        export["data"]["rentals"].clone()
    };
    let of_lia = export(&ready.lia).await;
    assert_eq!(of_lia[0]["roles"], json!(["tenant"]));
    assert_eq!(of_lia[0]["ended_on"], "2020-06-01");
    assert_eq!(of_lia[0]["has_ending_reason"], true);
    assert_eq!(of_lia[0]["has_adjustment_index"], true);
    for hidden in ["landlord", "Rui", "cidade", "IGP-M", "a.pdf", &ready.rui] {
        assert!(!of_lia.to_string().contains(hidden), "{hidden}: {of_lia}");
    }
    let of_rui = export(&ready.rui).await;
    assert_eq!(of_rui[0]["roles"], json!(["landlord"]));
    assert_eq!(of_rui[0]["landlord"]["brokerage_cents"], 250_000);
    assert!(!of_rui.to_string().contains("Lia"), "{of_rui}");

    let uri = format!("/api/contacts/{}/anonymize", ready.lia);
    let preview = read(&router, &session, &uri).await["data"].clone();
    assert_eq!(preview["rentals"], json!([]));
    assert_eq!(preview["erased_rental_files"][0]["id"], json!(file));
    assert!(!preview.to_string().contains("a.pdf"));
    let unseen = json!({ "name": "Lia Inventada" });
    let refused = call(&router, &session, "POST", &uri, unseen).await;
    assert_eq!(
        (refused.0, &refused.1["error"]["code"]),
        (409, &json!("conflict"))
    );
    let erased = anonymize(&router, &session, &ready.lia, "Lia Inventada").await;
    assert_eq!(erased.0, 204, "{}", erased.1);

    let listed = read(&router, &session, &ready.rentals).await;
    let rental = &listed["data"][0];
    assert_eq!(rental["landlords"][0]["name"], "Rui Inventado");
    assert_eq!(
        (&rental["tenants"], &rental["removed_parties"]),
        (&json!([]), &json!(1))
    );
    assert_eq!(
        (&rental["ending"]["reason"], &rental["adjustment_index"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        (&rental["rent_cents"], &rental["starts_on"]),
        (&json!(250_000), &json!("2018-01-01"))
    );
    assert_eq!(
        (&rental["can_correct"], &rental["can_undo_ending"]),
        (&json!(false), &json!(false))
    );
    let version = &rental["version"];
    let correction = json!({ "version": version, "terms": terms });
    for (method, uri, body) in [
        ("PUT", one.clone(), correction),
        (
            "DELETE",
            format!("{one}/ending?version={version}"),
            Value::Null,
        ),
    ] {
        let refused = call(&router, &session, method, &uri, body).await;
        assert_eq!(
            (refused.0, &refused.1["error"]["code"]),
            (409, &json!("refused")),
            "{method}"
        );
    }
    let files: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.rental_files")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(files, 0);
    let refused = upload(&router, &session, ("POST", &contract), JPG.to_vec()).await;
    assert_eq!(refused, (409, json!("refused"), false));
    let audit: Value = sqlx::query_scalar(
        "SELECT payload->'changes' FROM kernel.outbox WHERE payload->>'entity_id' = $1 \
         AND payload->'changes' ? 'anonymized'",
    )
    .bind(&ready.lia)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit["rental_file_ids"], json!([file]));

    // The same person in another account is nobody.
    let mut conn = pool.acquire().await.unwrap();
    let rui = Uuid::parse_str(&ready.rui).unwrap();
    for (account, expected) in [(ana.workspace_id, 1), (Uuid::now_v7(), 0)] {
        let rentals = ::properties::list_party_rentals(&mut conn, account, rui).await;
        assert_eq!(rentals.unwrap().len(), expected);
        let exported = ::properties::export_party_rentals(&mut conn, account, rui).await;
        assert_eq!(exported.unwrap().len(), expected);
    }
    drop(conn);
    app.close().await;
}

/// Nobody knows whose each file is, and its name is free: a contract is often named after the other party.
#[sqlx::test(migrations = false)]
async fn each_party_exports_the_kind_and_the_day_of_the_files_and_never_their_names(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000006" });
    let bia = contact(&router, &session, person("Bia Inventada")).await;
    let caio = contact(&router, &session, person("Caio Inventado")).await;
    let changes = json!({ "guarantee": "guarantor", "guarantor_ids": [&bia] });
    let (one, _) = registered(&router, &session, &ready, changes).await;
    for kind in ["contract", "inspection"] {
        let uri = format!("{one}/files?kind={kind}");
        let sent = upload(&router, &session, ("POST", &uri), JPG.to_vec()).await;
        assert_eq!(sent.0, 201);
    }
    let named = "UPDATE properties.rental_files SET file_name = 'Contrato Rui Lia Bia.pdf'";
    let named = sqlx::query(named).execute(&pool).await.unwrap();
    assert_eq!(named.rows_affected(), 2);
    let sent = read(&router, &session, &format!("{one}/files")).await;
    assert_eq!(sent["data"][0]["file_name"], "Contrato Rui Lia Bia.pdf");

    let export = async |id: &str| {
        let uri = format!("/api/contacts/{id}/exports");
        let (status, export) = call(&router, &session, "POST", &uri, Value::Null).await;
        assert_eq!(status, 200, "{export}");
        export["data"].clone()
    };
    for (id, role, others) in [
        (&ready.rui, "landlord", ["Lia", "Bia"]),
        (&ready.lia, "tenant", ["Rui", "Bia"]),
        (&bia, "guarantor", ["Rui", "Lia"]),
    ] {
        let export = export(id).await;
        let rental = &export["rentals"][0];
        assert_eq!(rental["roles"], json!([role]));
        let files = rental["files"].as_array().unwrap();
        let mut kinds: Vec<_> = files.iter().map(|file| file["kind"].clone()).collect();
        kinds.sort_by_key(Value::to_string);
        assert_eq!(kinds, [json!("contract"), json!("inspection")], "{role}");
        for file in files {
            assert_eq!(file.as_object().unwrap().len(), 2, "{file}");
            assert!(file["sent_at"].is_string(), "{file}");
        }
        for hidden in ["Contrato", ".pdf", "file_name", others[0], others[1]] {
            assert!(
                !export.to_string().contains(hidden),
                "{role}, {hidden}: {export}"
            );
        }
    }
    let of_caio = export(&caio).await;
    assert_eq!(of_caio.get("rentals"), None);
    assert!(!of_caio.to_string().contains("inspection"), "{of_caio}");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_rental_registered_by_mistake_does_not_hold_its_people(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let uri = format!("{}?action_id={}", ready.rentals, Uuid::now_v7());
    let body = ready.registration.clone();
    let (status, saved) = call(&router, &session, "POST", &uri, body).await;
    assert_eq!(status, 201, "{saved}");
    let one = format!(
        "{}/{}",
        ready.rentals,
        saved["data"]["id"].as_str().unwrap()
    );
    let file = format!("{one}/files?kind=contract");
    let sent = upload(&router, &session, ("POST", &file), JPG.to_vec()).await;
    assert_eq!(sent.0, 201);
    let adjustment = json!({ "version": 1, "agreed_rent_cents": 300_000,
        "starts_on": "2026-02-01", "from_rent_cents": 250_000 });
    let uri = format!("{one}/adjustments");
    let adjusted = call(&router, &session, "POST", &uri, adjustment).await;
    assert_eq!(adjusted.0, 200, "{}", adjusted.1);

    // The history only goes with the rental: the API may not erase nor change a line of it.
    for sql in [
        "DELETE FROM properties.rental_events",
        "UPDATE properties.rental_events SET kind = 'corrected'",
        "DELETE FROM properties.rental_adjustments",
    ] {
        let refused = sqlx::query(sql).execute(&app).await.unwrap_err();
        assert!(refused.to_string().contains("permission denied"), "{sql}");
    }
    let refused = anonymize(&router, &session, &ready.lia, "Lia Inventada").await;
    assert_eq!(refused.0, 409, "{}", refused.1);
    let uri = format!("{one}?version=2");
    let removed = call(&router, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(removed.0, 204, "{}", removed.1);
    for table in [
        "rentals",
        "rental_parties",
        "rental_adjustments",
        "rental_events",
        "rental_files",
    ] {
        let sql = format!("SELECT count(*) FROM properties.{table}");
        let left: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0, "{table}");
    }
    let erased = anonymize(&router, &session, &ready.lia, "Lia Inventada").await;
    assert_eq!(erased.0, 204, "{}", erased.1);
    app.close().await;
}

/// It is sent to a rental that ended, and `act` happens before it is recorded.
async fn nothing_is_left_of_a_file_when(
    pool: PgPool,
    act: fn(String, String) -> Act,
    (status, code): (u16, &str),
) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let (auth, mut customers) = assistant_locks::contexts(&app);
    let storage = customers.storage.clone();
    let router_with = |customers| {
        showing_the_active_account(http::router(
            app.clone(),
            auth.clone(),
            customers,
            assistant_on(),
            roomy(),
            UploadLimits::default(),
            BodyLimits::default(),
        ))
    };
    let router = router_with(customers.clone());
    let session = ana.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    // Not the owner, so the property stays open.
    let tenant = json!({ "name": "Rui Inventado", "whatsapp": "62900000005" });
    let tenant = contact(&router, &session, tenant).await;
    let mut changes = long_ago();
    changes["tenant_ids"] = json!([tenant]);
    let (one, _) = ended_rental(&router, &session, &ready, changes, "2020-06-01").await;
    let uri = format!("{one}/files?kind=inspection");
    let earlier = upload(&router, &session, ("POST", &uri), JPG.to_vec()).await;
    assert_eq!(earlier.0, 201);

    customers.storage = Arc::new(ActsMeanwhile {
        storage: storage.clone(),
        router,
        session: session.clone(),
        act: act(tenant, one),
    });
    let sending = router_with(customers);
    let refused = upload(&sending, &session, ("POST", &uri), JPG.to_vec()).await;
    assert_eq!(refused, (status, json!(code), false));
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.rental_files")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 0);
    let files = storage.list(ana.workspace_id, "property-rentals").await;
    assert_eq!(files.unwrap(), Vec::<String>::new());
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_file_on_its_way_while_the_tenant_is_anonymized_leaves_nothing(pool: PgPool) {
    let anonymized = |tenant: String, _: String| Act::Anonymize(tenant);
    nothing_is_left_of_a_file_when(pool, anonymized, (409, "refused")).await;
}

#[sqlx::test(migrations = false)]
async fn a_file_on_its_way_while_the_rental_is_removed_leaves_nothing(pool: PgPool) {
    let removed = |_: String, rental: String| Act::Delete(format!("{rental}?version=2"));
    nothing_is_left_of_a_file_when(pool, removed, (404, "not_found")).await;
}

#[sqlx::test(migrations = false)]
async fn erasing_the_next_owner_leaves_the_rental_of_the_others_whole(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let (one, _) = ended_rental(&router, &session, &ready, long_ago(), "2026-01-15").await;
    let caio = json!({ "name": "Caio Inventado", "whatsapp": "62900000007" });
    let caio = contact(&router, &session, caio).await;
    let id = ready.rentals.split('/').nth(3).unwrap();
    let set = async |owner: &str| {
        let version = read(&router, &session, &format!("/api/properties/{id}")).await;
        let version = version["data"]["version"].as_i64().unwrap();
        let set = set_owners(&router, &session, id, (version, &[owner])).await;
        assert_eq!(set.0, 200, "{}", set.1);
    };
    set(&caio).await;

    // No screen leaves a property like this: rented by who does not own it any more.
    let in_force = async |is_in_force: bool| {
        let ended_on = (!is_in_force).then_some("2026-01-15");
        let reason = (!is_in_force).then_some("Lia mudou de cidade");
        sqlx::query("UPDATE properties.rentals SET ended_on = $1::date, ending_reason = $2")
            .bind(ended_on)
            .bind(reason)
            .execute(&pool)
            .await
            .unwrap();
    };
    in_force(true).await;
    let refused = anonymize(&router, &session, &caio, "Caio Inventado").await;
    assert_eq!(refused.0, 409, "{}", refused.1);
    assert_eq!(
        refused.1["error"]["message"],
        "O imóvel IM-0001 está alugado e esta pessoa é a única proprietária. Os dados dela só podem ser apagados depois que a locação acabar."
    );
    in_force(false).await;

    let history = format!("{one}/changes");
    let before = [ready.rentals.as_str(), &history].map(|uri| read(&router, &session, uri));
    let [rentals, changes] = before;
    let (rentals, changes) = (rentals.await, changes.await);
    let erased = anonymize(&router, &session, &caio, "Caio Inventado").await;
    assert_eq!(erased.0, 204, "{}", erased.1);
    let mut after = read(&router, &session, &ready.rentals).await;
    // The property lost its data: nobody registers another one there, nor undoes an ending.
    let mut expected = rentals.clone();
    assert_eq!(
        (&rentals["can_register"], &after["can_register"]),
        (&json!(true), &json!(false))
    );
    for list in [&mut after, &mut expected] {
        for (field, value) in list["data"][0].as_object_mut().unwrap() {
            if field.starts_with("can_") {
                *value = Value::Null;
            }
        }
    }
    assert_eq!(after["data"], expected["data"]);
    assert_eq!(read(&router, &session, &history).await, changes);

    // A mistake holds nobody, also in a property that takes no other change.
    let uri = format!("{one}?version={}", after["data"][0]["version"]);
    let removed = call(&router, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(removed.0, 204, "{}", removed.1);
    let left = read(&router, &session, &ready.rentals).await;
    assert_eq!(left["data"], json!([]));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_landlord_and_the_tenant_are_merged_only_after_the_rental_ends(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let (one, _) = registered(&router, &session, &ready, json!({})).await;
    let twin = json!({ "name": "Rui Repetido", "whatsapp": "62900000006" });
    let twin = contact(&router, &session, twin).await;
    let property = ready.rentals.trim_end_matches("/rentals");
    let version = async || read(&router, &session, property).await["data"]["version"].as_i64();
    let state = async || {
        let rentals = read(&router, &session, &ready.rentals).await;
        (rentals, version().await)
    };
    let merge = async |[kept, other]: [&str; 2], [version, other_version]: [i64; 2]| {
        let body = json!({ "version": version, "other_id": other, "other_version": other_version });
        let uri = format!("/api/contacts/{kept}/merge");
        call(&router, &session, "POST", &uri, body).await
    };
    let ending = format!("{one}/ending");
    let end = async |version: i64| {
        let body = json!({ "version": version, "ended_on": "2026-03-01" });
        call(&router, &session, "POST", &ending, body).await
    };
    let undo = async |version: i64| {
        let uri = format!("{ending}?version={version}");
        call(&router, &session, "DELETE", &uri, json!({})).await
    };
    let refused = "Unir deixaria a mesma pessoa como proprietário e inquilino do imóvel IM-0001. \
                   Corrija a locação antes.";

    let before = state().await;
    for pair in [[&ready.lia, &ready.rui], [&ready.rui, &ready.lia]] {
        let (status, answer) = merge(pair.map(String::as_str), [1, 1]).await;
        assert_eq!(status, 409, "{answer}");
        assert_eq!(answer["error"]["code"], "refused");
        assert_eq!(answer["error"]["message"], refused);
        assert_eq!(state().await, before);
    }

    // The landlord moves in the rental and in the property, so an ending can still be undone.
    assert_eq!(end(1).await.0, 200);
    let merged = merge([&twin, &ready.rui], [1, 1]).await;
    assert_eq!(merged.0, 200, "{}", merged.1);
    let twin_version = merged.1["data"]["version"].as_i64().unwrap();
    let undone = undo(3).await;
    assert_eq!(undone.0, 200, "{}", undone.1);
    assert_eq!(undone.1["data"]["state"], "in_force");
    let again = merge([&ready.lia, &twin], [1, twin_version]).await;
    assert_eq!(again.1["error"]["message"], refused, "{}", again.1);

    assert_eq!(end(4).await.0, 200);
    let before = version().await;
    let merged = merge([&ready.lia, &twin], [1, twin_version]).await;
    assert_eq!(merged.0, 200, "{}", merged.1);
    assert!(version().await > before);
    let listed = read(&router, &session, &ready.rentals).await;
    let rental = &listed["data"][0];
    for role in ["landlords", "tenants"] {
        assert_eq!(rental[role][0]["contact_id"], *ready.lia, "{role}");
    }
    assert_eq!(
        (&rental["version"], &rental["can_undo_ending"]),
        (&json!(6), &json!(false))
    );
    for (version, code) in [(5, "conflict"), (6, "refused")] {
        let (status, answer) = undo(version).await;
        assert_eq!((status, &answer["error"]["code"]), (409, &json!(code)));
    }
    app.close().await;
}

/// Agencies cannot register a rental yet, so here one is stored by SQL, from the first to the second.
async fn rented_in_an_agency(pool: &PgPool, workspace_id: Uuid, pair: &[String]) {
    sqlx::query(
        "WITH home AS (INSERT INTO properties.properties (id, workspace_id, action_id, code_number, \
         registered_by_member_id, purpose, category, status, title, title_is_manual, guarantees, state, city, \
         district, reference_points, version, created_at, updated_at) \
         VALUES ($2, $1, $2, 7, $2, 'rent', 'house', 'rented', 'Casa Secreta', false, '{}', 'GO', 'Goiânia', \
         'Centro', '{}', 1, now(), now()) RETURNING id), \
         rental AS (INSERT INTO properties.rentals (id, workspace_id, property_id, action_id, kind, starts_on, \
         term_started_on, rent_cents, due_day, registered_by_member_id, created_at) \
         SELECT id, $1, id, id, 'residential', '2026-01-01', '2026-01-01', 250000, 5, id, now() FROM home \
         RETURNING id) \
         INSERT INTO properties.rental_parties (workspace_id, rental_id, contact_id, role) \
         SELECT $1, id, $3::uuid, 'landlord' FROM rental UNION ALL SELECT $1, id, $4::uuid, 'tenant' FROM rental",
    )
    .bind(workspace_id)
    .bind(Uuid::now_v7())
    .bind(&pair[0])
    .bind(&pair[1])
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_rental_that_left_with_its_broker_does_not_stop_a_merge(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, ..]) = agency(&pool).await;
    let session = ana.sign_in(&router).await;
    let mut pair = Vec::new();
    for name in ["Rui Inventado", "Lia Inventada"] {
        let body = json!({ "name": name, "whatsapp": "62900000008", "ownership": "agency" });
        pair.push(contact(&router, &session, body).await);
    }
    rented_in_an_agency(&pool, workspace_id, &pair).await;
    let uri = format!("/api/contacts/{}/merge", pair[0]);
    let body = json!({ "version": 1, "other_id": pair[1], "other_version": 1 });
    for (has_left, expected) in [(false, 409), (true, 200)] {
        let left = "UPDATE properties.properties SET belongs_to = 'captor', captor_member_id = id, \
                    leaving_since = now(), transferred_at = CASE WHEN $1 THEN now() END";
        let left = sqlx::query(left).bind(has_left);
        left.execute(&pool).await.unwrap();
        let (status, answer) = call(&router, &session, "POST", &uri, body.clone()).await;
        assert_eq!(status, expected, "{answer}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_broker_who_cannot_merge_is_not_told_of_the_rental(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let mut pair = Vec::new();
    for name in ["Rui Inventado", "Lia Inventada"] {
        let body = json!({ "name": name, "whatsapp": "62900000008", "ownership": "me" });
        let (status, saved) = call(&router, &of_bia, "POST", "/api/contacts", body).await;
        assert_eq!(status, 201, "{saved}");
        pair.push(saved["data"]["id"].as_str().unwrap().to_owned());
    }
    rented_in_an_agency(&pool, workspace_id, &pair).await;
    let merge = async |session: &str| {
        let body = json!({ "version": 1, "other_id": pair[1], "other_version": 1 });
        let uri = format!("/api/contacts/{}/merge", pair[0]);
        call(&router, session, "POST", &uri, body).await
    };
    let (status, answer) = merge(&of_ana).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    let expected = "Unir deixaria a mesma pessoa como proprietário e inquilino do imóvel IM-0007. \
                    Corrija a locação antes.";
    assert_eq!(answer["error"]["message"], expected);
    let of_the_rental = merge(&of_bia).await;
    assert_eq!(of_the_rental.0, 409, "{}", of_the_rental.1);

    // Now a deal that the broker does not see stops it first, and the whole answer is the same.
    let deal = json!({ "contact_id": pair[0], "property_title": "Casa Secreta" });
    let (status, deal) = call(&router, &of_ana, "POST", "/api/deals", deal).await;
    assert_eq!(status, 201, "{deal}");
    let uri = format!("/api/deals/{}", deal["data"]["id"].as_str().unwrap());
    let parties = json!({ "version": 1, "parties": [{ "contact_id": pair[0], "role": "buyer" },
        { "contact_id": pair[1], "role": "seller" }] });
    let (status, answer) = call(&router, &of_ana, "PATCH", &uri, parties).await;
    assert_eq!(status, 200, "{answer}");
    let (_, answer) = merge(&of_ana).await;
    assert_eq!(answer["error"]["code"], "opposite_sides");
    assert_eq!(merge(&of_bia).await, of_the_rental);
    app.close().await;
}

/// They stop at the properties, and go on in the order they are sent.
pub(super) async fn one_after_the_other(
    pool: &PgPool,
    who: (&Router, &str),
    requests: [(&'static str, String, Value); 2],
) -> Vec<(u16, Value)> {
    let at = "SELECT 1 FROM properties.properties ORDER BY id FOR UPDATE";
    one_after_the_other_at(pool, at, who, requests).await
}

/// The same, where `at` holds.
pub(super) async fn one_after_the_other_at(
    pool: &PgPool,
    at: &'static str,
    (router, session): (&Router, &str),
    requests: [(&'static str, String, Value); 2],
) -> Vec<(u16, Value)> {
    let mut held = pool.begin().await.unwrap();
    sqlx::query(at).execute(&mut *held).await.unwrap();
    let mut sent = Vec::new();
    for (method, uri, body) in requests {
        sent.push(spawn(router, session, method, uri, body));
        wait_for_locks(pool, sent.len() as i64).await;
    }
    held.commit().await.unwrap();
    let mut answers = Vec::new();
    for one in sent {
        answers.push(one.await.unwrap());
    }
    answers
}

#[sqlx::test(migrations = false)]
async fn a_removal_and_an_ending_of_the_same_version_are_never_both_saved(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for (removal_is_first, expected) in [(true, [204, 409]), (false, [200, 409])] {
        let ready = ready(&router, &session).await;
        let uri = format!("{}?action_id={}", ready.rentals, Uuid::now_v7());
        let saved = call(&router, &session, "POST", &uri, ready.registration.clone()).await;
        assert_eq!(saved.0, 201, "{}", saved.1);
        let id = saved.1["data"]["id"].as_str().unwrap();
        let one = format!("{}/{id}", ready.rentals);
        let ending = json!({ "version": 1, "ended_on": "2026-01-15" });
        let mut requests = [
            ("DELETE", format!("{one}?version=1"), Value::Null),
            ("POST", format!("{one}/ending"), ending),
        ];
        if !removal_is_first {
            requests.reverse();
        }
        let answers = one_after_the_other(&pool, (&router, &session), requests).await;
        assert_eq!([answers[0].0, answers[1].0], expected, "{answers:?}");
        let left = read(&router, &session, &ready.rentals).await;
        let left = left["data"].as_array().unwrap().len();
        assert_eq!(left, usize::from(!removal_is_first));
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_new_date_of_the_ending_and_an_erasure_wait_for_each_other(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for (correction_is_first, expected) in [(true, (200, 409)), (false, (409, 204))] {
        let ready = ready(&router, &session).await;
        let (one, terms) = ended_rental(&router, &session, &ready, long_ago(), "2020-06-01").await;
        let correction = json!({ "version": 2, "terms": terms, "ended_on": "2026-03-01",
            "confirms_new_ended_on": true });
        let shown = shown_to_go(&router, &session, &ready.lia, "Lia Inventada").await;
        let uri = format!("/api/contacts/{}/anonymize", ready.lia);
        let mut requests = [("PUT", one, correction), ("POST", uri, shown)];
        if !correction_is_first {
            requests.reverse();
        }
        let mut answers = one_after_the_other(&pool, (&router, &session), requests).await;
        if !correction_is_first {
            answers.reverse();
        }
        let (correction, erasure) = (&answers[0], &answers[1]);
        assert_eq!(
            (correction.0, erasure.0),
            expected,
            "{correction:?} {erasure:?}"
        );
        if correction_is_first {
            assert_eq!(erasure.1["error"]["closed_on"], "2026-03-01");
        }
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn an_erasure_and_a_merge_in_the_same_two_properties_never_stop_each_other(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for erasure_is_first in [true, false] {
        // Each one owns a property and rented the one of the other: locking what is owned and then
        // what is rented would take the two properties in opposite orders.
        let one = ready(&router, &session).await;
        let two = ready(&router, &session).await;
        let twin = json!({ "name": "Rui Repetido", "whatsapp": "62900000006" });
        let twin = contact(&router, &session, twin).await;
        for (ready, tenant) in [(&one, &two.rui), (&two, &one.rui)] {
            let mut changes = long_ago();
            changes["tenant_ids"] = json!([tenant]);
            ended_rental(&router, &session, ready, changes, "2020-06-01").await;
        }

        let shown = shown_to_go(&router, &session, &two.rui, "Rui Inventado").await;
        let erase = format!("/api/contacts/{}/anonymize", two.rui);
        let merge = format!("/api/contacts/{twin}/merge");
        let body = json!({ "version": 1, "other_id": one.rui, "other_version": 1 });
        let (mut requests, mut expected) =
            ([("POST", erase, shown), ("POST", merge, body)], [204, 200]);
        if !erasure_is_first {
            requests.reverse();
            expected.reverse();
        }
        let answers = one_after_the_other(&pool, (&router, &session), requests).await;
        assert_eq!([answers[0].0, answers[1].0], expected, "{answers:?}");
        for (rentals, still, left) in [
            (&one.rentals, "landlords", "tenants"),
            (&two.rentals, "tenants", "landlords"),
        ] {
            let listed = read(&router, &session, rentals).await;
            let rental = &listed["data"][0];
            assert_eq!(rental[still][0]["contact_id"], *twin, "{rental}");
            assert_eq!(rental[left], json!([]), "{rental}");
            assert_eq!(rental["removed_parties"], 1);
        }
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_merge_of_two_tenants_of_the_same_rental_leaves_one(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let twin = json!({ "name": "Lia Repetida", "whatsapp": "62900000006" });
    let twin = contact(&router, &session, twin).await;
    let mut body = ready.registration.clone();
    body["terms"]["tenant_ids"] = json!([ready.lia, twin]);
    let uri = format!("{}?action_id={}", ready.rentals, Uuid::now_v7());
    let (status, saved) = call(&router, &session, "POST", &uri, body).await;
    assert_eq!(status, 201, "{saved}");

    let merge = json!({ "version": 1, "other_id": twin, "other_version": 1 });
    let uri = format!("/api/contacts/{}/merge", ready.lia);
    let merged = call(&router, &session, "POST", &uri, merge).await;
    assert_eq!(merged.0, 200, "{}", merged.1);
    let listed = read(&router, &session, &ready.rentals).await;
    let rental = &listed["data"][0];
    let tenants = rental["tenants"].as_array().unwrap();
    assert_eq!(tenants.len(), 1, "{rental}");
    assert_eq!(tenants[0]["contact_id"], *ready.lia);
    assert_eq!(rental["version"], 2);
    app.close().await;
}

/// Only agencies have these requests, so here one is stored by SQL: nobody in this account may decide it.
#[sqlx::test(migrations = false)]
async fn who_asked_to_be_erased_enters_no_rental_and_stays_in_the_one_they_were(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let caio = json!({ "name": "Caio Inventado", "whatsapp": "62900000007" });
    let caio = contact(&router, &session, caio).await;
    let ask = async |contact: &str| {
        sqlx::query(
            "INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, broker_member_id, \
             requested_by_member_id, requested_by_user_id, reason, created_at, contest_until) \
             SELECT id, workspace_id, id, 'contact', id, workspace_id, id, 'A pessoa pediu', now(), '2100-01-01' \
             FROM customers.contacts WHERE id = $1::uuid",
        )
        .bind(contact)
        .execute(&pool)
        .await
        .unwrap();
    };
    let is_refused = |(status, answer): (u16, Value)| {
        let message = answer["error"]["message"].as_str().unwrap_or_default();
        assert_eq!(status, 422, "{answer}");
        assert_eq!(answer["error"]["field"], "tenant_ids", "{answer}");
        assert!(message.starts_with("Há um pedido aberto"), "{message}");
    };
    ask(&caio).await;
    let mut registration = ready.registration.clone();
    registration["terms"]["tenant_ids"] = json!([caio]);
    let uri = format!("{}?action_id={}", ready.rentals, Uuid::now_v7());
    is_refused(call(&router, &session, "POST", &uri, registration).await);
    let listed = read(&router, &session, &ready.rentals).await;
    assert_eq!(listed["data"], json!([]));

    let ended = ended_rental(&router, &session, &ready, json!({}), "2026-01-15").await;
    let (one, mut terms) = ended;
    ask(&ready.lia).await;
    let uri = format!("{one}/ending?version=2");
    let undone = call(&router, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(undone.0, 200, "{}", undone.1);
    terms["due_day"] = json!(6);
    let correct = async |version: i64, terms: &Value| {
        let body = json!({ "version": version, "terms": terms });
        call(&router, &session, "PUT", &one, body).await
    };
    let corrected = correct(3, &terms).await;
    assert_eq!(corrected.0, 200, "{}", corrected.1);
    terms["tenant_ids"] = json!([ready.lia, caio]);
    is_refused(correct(4, &terms).await);
    let listed = read(&router, &session, &ready.rentals).await;
    let rental = &listed["data"][0];
    assert_eq!(rental["tenants"].as_array().unwrap().len(), 1);
    assert_eq!(rental["version"], 4);
    app.close().await;
}
