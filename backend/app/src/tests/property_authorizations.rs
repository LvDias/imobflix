use super::customer_ownership::erasure_requests::send_bytes;
use super::property_files::PDF;
use super::property_owners::{contact, property, set_owners, takes_the_role};
use super::uploads::upload;
use super::*;
use shared_kernel::Storage;

const FOLDER: &str = "property-authorizations";

async fn give(router: &Router, session: &str, property_id: &str, signers: &[&str]) -> Value {
    let (status, given) = try_to_give(router, session, property_id, signers).await;
    assert_eq!(status, 201, "{given}");
    given["data"].clone()
}

async fn try_to_give(
    router: &Router,
    session: &str,
    property_id: &str,
    signers: &[&str],
) -> (u16, Value) {
    let terms = json!({ "purpose": "sale", "signer_ids": signers, "given_to": "Corretora Inventada",
        "is_exclusive": false, "starts_on": "2026-01-01", "has_no_end": true });
    let mut form = format!(
        "--limit\r\ncontent-disposition: form-data; name=\"terms\"\r\n\r\n{terms}\r\n--limit\r\n\
         content-disposition: form-data; name=\"file\"; filename=\"a.pdf\"\r\n\r\n"
    )
    .into_bytes();
    form.extend(PDF);
    form.extend(b"\r\n--limit--\r\n");
    let key = Uuid::now_v7();
    let uri = format!("/api/properties/{property_id}/authorizations?action_id={key}");
    let kind = "multipart/form-data; boundary=limit";
    send_bytes(router, session, &uri, kind, form).await
}

fn with_storage(pool: &PgPool) -> (Router, Arc<dyn Storage>) {
    let (auth, customers) = assistant_locks::contexts(pool);
    let storage = customers.storage.clone();
    let limits = UploadLimits::default();
    let router = http::router(
        pool.clone(),
        auth,
        customers,
        assistant_on(),
        roomy(),
        limits,
    );
    (showing_the_active_account(router), storage)
}

async fn anonymize(router: &Router, session: &str, id: &str, name: &str) -> u16 {
    let uri = format!("/api/contacts/{id}/anonymize");
    let body = json!({ "name": name });
    call(router, session, "POST", &uri, body).await.0
}

async fn people(router: &Router, session: &str) -> [String; 2] {
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let rui = contact(router, session, person("Rui Inventado")).await;
    [rui, contact(router, session, person("Lia Inventada")).await]
}

async fn authorizations(router: &Router, session: &str, property_id: &str) -> Vec<Value> {
    let uri = format!("/api/properties/{property_id}/authorizations");
    let (status, listed) = get_as(router, session, &uri).await;
    assert_eq!(status, 200, "{listed}");
    listed["data"].as_array().unwrap().clone()
}

async fn rows(pool: &PgPool) -> [i64; 3] {
    let mut counts = [0; 3];
    for (count, table) in counts.iter_mut().zip([
        "authorizations",
        "authorization_signers",
        "authorization_events",
    ]) {
        let sql = format!("SELECT count(*) FROM properties.{table}");
        let query = sqlx::query_scalar(sqlx::AssertSqlSafe(sql));
        *count = query.fetch_one(pool).await.unwrap();
    }
    counts
}

#[sqlx::test(migrations = false)]
async fn each_role_reaches_an_authorization_as_the_files_of_customers(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (owner, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let session = owner.sign_in(&router).await;
    let [rui, _] = people(&router, &session).await;
    let id = property(&router, &session, json!({})).await;
    assert_eq!(
        set_owners(&router, &session, &id, (1, &[&rui])).await.0,
        200
    );
    let given = give(&router, &session, &id, &[&rui]).await;
    let all = format!("/api/properties/{id}/authorizations");
    let one = format!("{all}/{}", given["id"].as_str().unwrap());
    let ending = json!({ "version": 1, "last_day": "2026-01-02" });
    let terms = json!({ "purpose": "sale", "signer_ids": [rui], "given_to": "Outra",
        "is_exclusive": false, "starts_on": "2026-01-01", "has_no_end": true });
    let correction = json!({ "version": 1, "terms": terms });

    let answers = async |session: &str| {
        let sending = format!("{one}/file?version=1");
        [
            get_as(&router, session, &format!("{all}/situation"))
                .await
                .0
                .as_u16(),
            get_as(&router, session, &all).await.0.as_u16(),
            get_as(&router, session, &format!("{one}/changes"))
                .await
                .0
                .as_u16(),
            call(
                &router,
                session,
                "POST",
                &format!("{one}/file/reveals"),
                Value::Null,
            )
            .await
            .0,
            try_to_give(&router, session, &id, &[&rui]).await.0,
            call(&router, session, "PUT", &one, correction.clone())
                .await
                .0,
            call(
                &router,
                session,
                "POST",
                &format!("{one}/ending"),
                ending.clone(),
            )
            .await
            .0,
            upload(&router, session, ("POST", &sending), PDF.to_vec())
                .await
                .0,
        ]
    };
    let session = bia.sign_in(&router).await;
    assert_eq!(answers(&session).await, [404; 8]);
    takes_the_role(&pool, &bia, &owner, "assistant").await;
    let session = bia.sign_in(&router).await;
    for (role, expected) in [
        ("assistant", [200, 403, 403, 403, 403, 403, 403, 403]),
        ("finance", [403; 8]),
    ] {
        takes_the_role(&pool, &bia, &owner, role).await;
        assert_eq!(answers(&session).await, expected, "{role}");
    }
    assert_eq!(rows(&pool).await, [1, 1, 1]);
    // The new one, of the same day, takes the place of the first, which is then refused.
    for role in ["broker", "admin"] {
        takes_the_role(&pool, &bia, &owner, role).await;
        let expected = [200, 200, 200, 200, 201, 409, 409, 409];
        assert_eq!(answers(&session).await, expected, "{role}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn an_authorization_goes_with_the_last_person_who_gave_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let (router, storage) = with_storage(&app);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let files = async || storage.list(ana.workspace_id, FOLDER).await.unwrap().len();
    let names = ["Rui Inventado", "Lia Inventada"];
    for order in [[0, 1], [1, 0]] {
        let people = people(&router, &session).await;
        let bia = json!({ "name": "Bia Compradora", "whatsapp": "62900000008" });
        let bia = contact(&router, &session, bia).await;
        let id = property(&router, &session, json!({})).await;
        let both = [people[0].as_str(), people[1].as_str()];
        assert_eq!(set_owners(&router, &session, &id, (1, &both)).await.0, 200);
        give(&router, &session, &id, &both).await;
        give(&router, &session, &id, &both[..1]).await;
        // Neither owns it any more, and who does gave no authorization.
        assert_eq!(
            set_owners(&router, &session, &id, (2, &[&bia])).await.0,
            200
        );
        assert_eq!(files().await, 2);

        let [first, last] = order;
        let done = anonymize(&router, &session, both[first], names[first]).await;
        assert_eq!(done, 204);
        let left = authorizations(&router, &session, &id).await;
        assert_eq!(left.len(), 1 + first);
        let shared = left.last().unwrap();
        assert_eq!(shared["removed_signers"], 1);
        let signers = shared["signers"].as_array().unwrap();
        assert_eq!(
            (signers.len(), &signers[0]["contact_id"]),
            (1, &json!(both[last]))
        );
        assert!(shared["file"].is_object());
        assert_eq!(files().await, left.len());

        let done = anonymize(&router, &session, both[last], names[last]).await;
        assert_eq!(done, 204);
        assert!(authorizations(&router, &session, &id).await.is_empty());
        assert_eq!((rows(&pool).await, files().await), ([0; 3], 0));
        let kept = get_as(&router, &session, &format!("/api/properties/{id}")).await;
        assert!(kept.1["data"]["anonymized_at"].is_null());
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn both_who_gave_it_anonymized_at_the_same_time_leave_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let (router, storage) = with_storage(&app);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    for _ in 0..5 {
        let [rui, lia] = people(&router, &session).await;
        let id = property(&router, &session, json!({})).await;
        let set = set_owners(&router, &session, &id, (1, &[&rui, &lia])).await;
        assert_eq!(set.0, 200);
        give(&router, &session, &id, &[&rui, &lia]).await;
        let done = tokio::join!(
            anonymize(&router, &session, &rui, "Rui Inventado"),
            anonymize(&router, &session, &lia, "Lia Inventada"),
        );
        assert_eq!(done, (204, 204));
        assert_eq!(rows(&pool).await, [0; 3]);
    }
    let files = storage.list(ana.workspace_id, FOLDER).await.unwrap();
    assert_eq!(files, Vec::<String>::new());
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_signed_file_of_the_others_stays_when_the_property_loses_its_last_owner(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let [rui, lia] = people(&router, &session).await;
    let id = property(&router, &session, json!({})).await;
    let set = set_owners(&router, &session, &id, (1, &[&rui, &lia])).await;
    assert_eq!(set.0, 200);
    give(&router, &session, &id, &[&rui, &lia]).await;
    assert_eq!(
        set_owners(&router, &session, &id, (2, &[&rui])).await.0,
        200
    );
    let done = anonymize(&router, &session, &rui, "Rui Inventado").await;
    assert_eq!(done, 204);

    let shown = get_as(&router, &session, &format!("/api/properties/{id}")).await;
    assert!(shown.1["data"]["anonymized_at"].is_string());
    let left = authorizations(&router, &session, &id).await;
    assert_eq!(left[0]["signers"][0]["contact_id"], json!(lia));
    let one = format!(
        "/api/properties/{id}/authorizations/{}",
        left[0]["id"].as_str().unwrap()
    );
    let reveals = format!("{one}/file/reveals");
    let opened = call(&router, &session, "POST", &reveals, Value::Null).await;
    assert_eq!(opened.0, 200);
    let ending = json!({ "version": left[0]["version"], "last_day": "2026-01-02" });
    let closed = call(&router, &session, "POST", &format!("{one}/ending"), ending).await;
    assert_eq!(closed.0, 409);
    let done = anonymize(&router, &session, &lia, "Lia Inventada").await;
    assert_eq!((done, rows(&pool).await), (204, [0; 3]));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn merging_moves_what_was_authorized_and_counts_the_same_person_once(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let [rui, twin] = people(&router, &session).await;
    let id = property(&router, &session, json!({})).await;
    let set = set_owners(&router, &session, &id, (1, &[&rui, &twin])).await;
    assert_eq!(set.0, 200);
    give(&router, &session, &id, &[&rui, &twin]).await;
    give(&router, &session, &id, &[&twin]).await;
    assert_eq!(set_owners(&router, &session, &id, (2, &[])).await.0, 200);
    let body = json!({ "version": 1, "other_id": twin, "other_version": 1 });
    let uri = format!("/api/contacts/{rui}/merge");
    let merged = call(&router, &session, "POST", &uri, body).await;
    assert_eq!(merged.0, 200, "{}", merged.1);
    for one in authorizations(&router, &session, &id).await {
        let signers = one["signers"].as_array().unwrap();
        assert_eq!((signers.len(), &signers[0]["contact_id"]), (1, &json!(rui)));
        assert_eq!(
            (&one["version"], &one["removed_signers"]),
            (&json!(2), &json!(0))
        );
    }
    let done = anonymize(&router, &session, &rui, "Rui Inventado").await;
    assert_eq!((done, rows(&pool).await), (204, [0; 3]));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_export_has_what_the_person_authorized_and_the_preview_the_files_that_stay(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let [rui, lia] = people(&router, &session).await;
    let post = async |uri: &str, name: &str| {
        let sent = upload(&router, &session, ("POST", uri), PDF.to_vec()).await;
        assert_eq!(sent.0, 201, "{name}");
    };
    let mut ids = Vec::new();
    for owners in [vec![rui.as_str()], vec![&rui, &lia], vec![&rui]] {
        let id = property(&router, &session, json!({})).await;
        let set = set_owners(&router, &session, &id, (1, &owners)).await;
        assert_eq!(set.0, 200);
        for kind in ["registry_record", "property_tax", "floor_plan"] {
            post(&format!("/api/properties/{id}/documents?kind={kind}"), kind).await;
        }
        ids.push(id);
    }
    let [alone, shared, left] = ids.try_into().unwrap();
    let given_alone = give(&router, &session, &alone, &[&rui]).await;
    let together = give(&router, &session, &shared, &[&rui, &lia]).await;
    give(&router, &session, &left, &[&rui]).await;
    assert_eq!(
        set_owners(&router, &session, &left, (2, &[&lia])).await.0,
        200
    );
    let key = Uuid::now_v7();
    let photo = format!("/api/properties/{alone}/photos?action_id={key}&batch_id={key}&place=1");
    let sent = upload(
        &router,
        &session,
        ("POST", &photo),
        super::uploads::JPG.to_vec(),
    )
    .await;
    assert_eq!(sent.0, 201);

    let uri = format!("/api/contacts/{rui}/exports");
    let (status, export) = call(&router, &session, "POST", &uri, json!({})).await;
    assert_eq!(status, 200, "{export}");
    let given = export["data"]["property_authorizations"]
        .as_array()
        .unwrap();
    let codes: Vec<_> = given.iter().map(|one| &one["property_code"]).collect();
    assert_eq!(codes, ["IM-0001", "IM-0002", "IM-0003"]);
    let mut expected = json!({ "property_code": "IM-0001", "purpose": "sale",
        "given_to": "Corretora Inventada", "is_exclusive": false, "exclusive_until": null,
        "starts_on": "2026-01-01", "ends_on": null, "ended_on": null, "fee_cents": null,
        "fee_percentage": null, "file_name": "a.pdf", "is_removed": false });
    expected["file_sent_at"] = given[0]["file_sent_at"].clone();
    assert!(expected["file_sent_at"].is_string());
    assert_eq!(given[0], expected);
    let photos = |index: usize| &export["data"]["properties"][index]["photos"];
    assert_eq!(photos(0).as_array().unwrap().len(), 1);
    assert_eq!(photos(1), &json!([]));
    for out in ["Lia", lia.as_str(), "signers", "storage", "property-"] {
        assert!(!export.to_string().contains(out), "{out}");
    }

    let uri = format!("/api/contacts/{rui}/anonymize");
    let (_, preview) = get_as(&router, &session, &uri).await;
    let kept = preview["data"]["kept_property_files"].as_array().unwrap();
    let shown: Vec<_> = kept
        .iter()
        .map(|file| {
            (
                file["code"].as_str().unwrap(),
                file["kind"].as_str().unwrap(),
            )
        })
        .collect();
    let expected = [
        ("IM-0002", "authorization"),
        ("IM-0002", "property_tax"),
        ("IM-0002", "registry_record"),
    ];
    assert_eq!(shown, expected);
    assert_eq!(kept[0]["id"], together["id"]);
    assert_eq!(
        (&kept[0]["property_id"], &kept[0]["file_name"]),
        (&json!(shared), &json!("a.pdf"))
    );
    assert_eq!(
        anonymize(&router, &session, &rui, "Rui Inventado").await,
        204
    );
    let remaining: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM properties.authorizations UNION ALL SELECT id FROM properties.documents \
         WHERE kind <> 'floor_plan' AND property_id = $1::uuid",
    )
    .bind(&shared)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(remaining.len(), kept.len());
    for file in kept {
        let id: Uuid = file["id"].as_str().unwrap().parse().unwrap();
        assert!(remaining.contains(&id));
    }
    assert!(!format!("{remaining:?}").contains(given_alone["id"].as_str().unwrap()));
    app.close().await;
}
