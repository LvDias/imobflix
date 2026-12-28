use super::customer_ownership::erasure_requests::send_bytes;
use super::property_files::PDF;
use super::property_owners::{
    Act, ActsMeanwhile, anonymize, contact, property, set_owners, shown_to_go, takes_the_role,
};
use super::uploads::{JPG, upload};
use super::*;
use shared_kernel::Storage;

const FOLDER: &str = "property-authorizations";
const SIGNED: &str = "autorizacao-lia-inventada.pdf";
const NEUTRAL: &str = "Autorização assinada.pdf";

pub(super) async fn give(
    router: &Router,
    session: &str,
    property_id: &str,
    signers: &[&str],
) -> Value {
    let (status, given) = try_to_give(router, session, property_id, signers).await;
    assert_eq!(status, 201, "{given}");
    given["data"].clone()
}

/// Every property: it left with its broker, it waits to leave, or None, of nobody who left.
pub(in crate::tests) async fn leave(pool: &PgPool, has_left: Option<bool>) {
    let sql = "UPDATE properties.properties SET \
               belongs_to = CASE WHEN $1::boolean IS NOT NULL THEN 'captor' END, \
               captor_member_id = CASE WHEN $1::boolean IS NOT NULL THEN id END, \
               leaving_since = CASE WHEN $1::boolean IS NOT NULL THEN now() END, \
               transferred_at = CASE WHEN $1::boolean THEN now() END";
    let changed = sqlx::query(sql).bind(has_left).execute(pool).await;
    assert!(changed.unwrap().rows_affected() > 0);
}

/// In every line of the lists, and none of them is empty.
pub(in crate::tests) fn assert_left(data: &Value, lists: &[&str], has_left: bool) {
    for list in lists {
        let lines = data[list].as_array().unwrap();
        assert!(!lines.is_empty(), "{list}");
        for line in lines {
            assert_eq!(line["has_left"], has_left, "{list}: {line}");
        }
    }
}

pub(in crate::tests) async fn try_to_give(
    router: &Router,
    session: &str,
    property_id: &str,
    signers: &[&str],
) -> (u16, Value) {
    let terms = json!({ "purpose": "sale", "signer_ids": signers, "given_to": "Corretora Inventada",
        "is_exclusive": false, "starts_on": "2026-01-01", "has_no_end": true });
    let mut form = format!(
        "--limit\r\ncontent-disposition: form-data; name=\"terms\"\r\n\r\n{terms}\r\n--limit\r\n\
         content-disposition: form-data; name=\"file\"; filename=\"{SIGNED}\"\r\n\r\n"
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
        BodyLimits::default(),
    );
    (showing_the_active_account(router), storage)
}

async fn anonymize_as_shown(
    router: &Router,
    session: &str,
    id: &str,
    shown: &Value,
) -> (u16, Value) {
    let uri = format!("/api/contacts/{id}/anonymize");
    call(router, session, "POST", &uri, shown.clone()).await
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
    // The new one, of the same day, takes the place of the first, which then only takes a signed file, once it is
    // confirmed that the current one is erased.
    for role in ["broker", "admin"] {
        takes_the_role(&pool, &bia, &owner, role).await;
        let expected = [200, 200, 200, 200, 201, 409, 409, 422];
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
        assert_eq!(shared["file"]["file_name"], NEUTRAL);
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
        let people = [(rui.as_str(), "Rui Inventado"), (&lia, "Lia Inventada")];
        let as_seen_before = |name: &str| json!({ "name": name, "erased_property_ids": [id] });
        let [of_rui, of_lia] = people.map(|(_, name)| as_seen_before(name));
        let (of_rui, of_lia) = tokio::join!(
            anonymize_as_shown(&router, &session, &rui, &of_rui),
            anonymize_as_shown(&router, &session, &lia, &of_lia),
        );
        let mut done = [of_rui.0, of_lia.0];
        let (last, name) = people[usize::from(done[0] == 204)];
        done.sort_unstable();
        assert_eq!(done, [204, 409]);
        assert_eq!(rows(&pool).await[..2], [1, 1]);
        assert_eq!(anonymize(&router, &session, last, name).await, 204);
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
    assert_eq!(left[0]["file"]["file_name"], NEUTRAL);
    let names: Vec<String> = sqlx::query_scalar("SELECT file_name FROM properties.authorizations")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(names, [NEUTRAL]);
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
        for kind in ["registry_record", "property_tax", "floor_plan", "other"] {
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
    // Given only by somebody else, in a property that stays and in one that is emptied.
    let by_lia = give(&router, &session, &shared, &[&lia]).await;
    let emptied = property(&router, &session, json!({})).await;
    let set = set_owners(&router, &session, &emptied, (1, &[&rui, &lia])).await;
    assert_eq!(set.0, 200);
    give(&router, &session, &emptied, &[&lia]).await;
    let set = set_owners(&router, &session, &emptied, (2, &[&rui])).await;
    assert_eq!(set.0, 200);
    // One photo cannot be sent twice to the same property, and the ones of the first are erased.
    for (property_id, count) in [(&alone, 1), (&shared, 2), (&left, 1), (&emptied, 1)] {
        for index in 0..count {
            let key = Uuid::now_v7();
            let uri = format!(
                "/api/properties/{property_id}/photos?action_id={key}&batch_id={key}&place=1"
            );
            let mut photo = super::uploads::JPG.to_vec();
            photo.push(index);
            let sent = upload(&router, &session, ("POST", &uri), photo).await;
            assert_eq!(sent.0, 201);
        }
    }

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
        "fee_percentage": null, "is_removed": false });
    expected["file_sent_at"] = given[0]["file_sent_at"].clone();
    assert!(expected["file_sent_at"].is_string());
    assert_eq!(given[0], expected);
    let photos = |index: usize| &export["data"]["properties"][index]["photos"];
    assert_eq!(photos(0).as_array().unwrap().len(), 1);
    assert_eq!(photos(1).as_array().unwrap().len(), 2);
    let documents = export["data"]["properties"][1]["documents"]
        .as_array()
        .unwrap();
    let kinds: Vec<_> = documents.iter().map(|one| &one["kind"]).collect();
    assert_eq!(
        kinds,
        ["registry_record", "property_tax", "floor_plan", "other"]
    );
    assert!(documents[0]["sent_at"].is_string() && documents[0].as_object().unwrap().len() == 2);
    for out in [
        "Lia",
        SIGNED,
        lia.as_str(),
        "file_name",
        "signers",
        "storage",
        "property-",
    ] {
        assert!(!export.to_string().contains(out), "{out}");
    }

    sqlx::query(
        "UPDATE properties.properties SET deleted_at = now(), \
         removed_by_member_id = registered_by_member_id WHERE id = $1::uuid",
    )
    .bind(&left)
    .execute(&pool)
    .await
    .unwrap();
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
        ("IM-0002", "authorization"),
        ("IM-0002", "floor_plan"),
        ("IM-0002", "other"),
        ("IM-0002", "property_tax"),
        ("IM-0002", "registry_record"),
        // Only authorized by the person, who does not own it any more.
        ("IM-0003", "floor_plan"),
        ("IM-0003", "other"),
        ("IM-0003", "property_tax"),
        ("IM-0003", "registry_record"),
        ("IM-0004", "authorization"),
    ];
    assert_eq!(shown, expected);
    for file in kept {
        assert_eq!(file["is_removed"], file["code"] == "IM-0003");
    }
    let of = |id: &str, code: &str, is_removed: bool, count: i64| json!({ "property_id": id, "code": code, "is_removed": is_removed, "has_left": false, "count": count });
    let photos = json!([
        of(&shared, "IM-0002", false, 2),
        of(&left, "IM-0003", true, 1)
    ]);
    assert_eq!(preview["data"]["kept_property_photos"], photos);
    assert_eq!(
        [&kept[0]["id"], &kept[1]["id"]],
        [&together["id"], &by_lia["id"]]
    );
    assert_eq!(
        (&kept[0]["property_id"], &kept[0]["file_name"]),
        (&json!(shared), &json!(SIGNED))
    );
    for has_left in [false, true] {
        leave(&pool, Some(has_left)).await;
        let of_all = get_as(&router, &session, &uri).await.1;
        let lists = ["properties", "kept_property_files", "kept_property_photos"];
        assert_left(&of_all["data"], &lists, has_left);
    }
    leave(&pool, None).await;
    assert_eq!(
        anonymize(&router, &session, &rui, "Rui Inventado").await,
        204
    );
    let remaining: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM properties.authorizations UNION ALL SELECT id FROM properties.documents",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(remaining.len(), kept.len());
    let photos: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.photos")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(photos, 3);
    for file in kept {
        let id: Uuid = file["id"].as_str().unwrap().parse().unwrap();
        assert!(remaining.contains(&id));
    }
    assert!(!format!("{remaining:?}").contains(given_alone["id"].as_str().unwrap()));
    // The one that lost nobody, in a property with an owner, keeps its name.
    let names = authorizations(&router, &session, &shared).await;
    for one in &names {
        let expected = if one["id"] == by_lia["id"] {
            SIGNED
        } else {
            NEUTRAL
        };
        assert_eq!(one["file"]["file_name"], expected);
    }
    let names = authorizations(&router, &session, &emptied).await;
    assert_eq!(names[0]["file"]["file_name"], NEUTRAL);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_signed_file_on_its_way_while_who_gave_it_is_anonymized_leaves_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    for has_authorization in [false, true] {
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
        // The other owner did not give it, so the property stays open.
        let [rui, lia] = people(&router, &session).await;
        let id = property(&router, &session, json!({})).await;
        let set = set_owners(&router, &session, &id, (1, &[&rui, &lia])).await;
        assert_eq!(set.0, 200);
        let mut file_uri = None;
        if has_authorization {
            let form = json!({ "purpose": "sale", "signer_ids": [rui], "given_to": "Corretora",
                "is_exclusive": false, "starts_on": "2026-01-01", "has_no_end": true });
            let form = format!(
                "--limit\r\ncontent-disposition: form-data; name=\"terms\"\r\n\r\n{form}\r\n--limit--\r\n"
            );
            let key = Uuid::now_v7();
            let uri = format!("/api/properties/{id}/authorizations?action_id={key}");
            let kind = "multipart/form-data; boundary=limit";
            let (status, one) = send_bytes(&router, &session, &uri, kind, form.into_bytes()).await;
            assert_eq!(status, 201, "{one}");
            let one = one["data"]["id"].as_str().unwrap();
            file_uri = Some(format!(
                "/api/properties/{id}/authorizations/{one}/file?version=1"
            ));
        }
        customers.storage = Arc::new(ActsMeanwhile {
            storage: storage.clone(),
            router,
            session: session.clone(),
            act: Act::Anonymize(rui.clone()),
        });
        let sending = router_with(customers);
        if let Some(uri) = file_uri {
            let refused = upload(&sending, &session, ("POST", &uri), PDF.to_vec()).await;
            assert_eq!(refused.0, 409);
        } else {
            let (status, refused) = try_to_give(&sending, &session, &id, &[&rui]).await;
            let field = &refused["error"]["field"];
            assert_eq!((status, field), (422, &json!("signer_ids")));
        }
        assert_eq!(rows(&pool).await, [0; 3]);
        let files = storage.list(ana.workspace_id, FOLDER).await.unwrap();
        assert_eq!(files, Vec::<String>::new());
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_preview_counts_the_authorizations_that_go_and_the_ones_that_stay(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let [rui, lia] = people(&router, &session).await;
    let twin = json!({ "name": "Rui Repetido", "whatsapp": "62900000008" });
    let twin = contact(&router, &session, twin).await;
    let mut ids = Vec::new();
    // Only of the person, not theirs any more, with another owner, and of the one merged into them.
    for owners in [
        vec![rui.as_str()],
        vec![&rui, &lia],
        vec![&rui, &lia],
        vec![&rui, &twin],
    ] {
        let id = property(&router, &session, json!({})).await;
        let set = set_owners(&router, &session, &id, (1, &owners)).await;
        assert_eq!(set.0, 200);
        ids.push(id);
    }
    let [own, left, shared, merged] = ids.try_into().unwrap();
    for (id, signers) in [
        (&own, vec![rui.as_str()]),
        (&own, vec![&rui]),
        (&left, vec![&rui]),
        (&left, vec![&rui, &lia]),
        (&shared, vec![&rui]),
        (&shared, vec![&rui, &lia]),
        (&shared, vec![&rui, &lia]),
        (&shared, vec![&lia]),
        (&merged, vec![&twin]),
        (&merged, vec![&rui, &twin]),
    ] {
        give(&router, &session, id, &signers).await;
    }
    sqlx::query(
        "UPDATE properties.authorizations SET file_name = NULL, storage_key = NULL, \
         content_type = NULL, size_bytes = NULL, sent_at = NULL WHERE id = \
         (SELECT id FROM properties.authorizations WHERE property_id = $1::uuid LIMIT 1)",
    )
    .bind(&own)
    .execute(&pool)
    .await
    .unwrap();
    let set = set_owners(&router, &session, &left, (2, &[&lia])).await;
    assert_eq!(set.0, 200);
    let body = json!({ "version": 1, "other_id": twin, "other_version": 1 });
    let uri = format!("/api/contacts/{rui}/merge");
    let done = call(&router, &session, "POST", &uri, body).await;
    assert_eq!(done.0, 200, "{}", done.1);
    sqlx::query(
        "UPDATE properties.properties SET deleted_at = now(), \
         removed_by_member_id = registered_by_member_id WHERE id = $1::uuid",
    )
    .bind(&left)
    .execute(&pool)
    .await
    .unwrap();

    let preview = async |id: &str| {
        let uri = format!("/api/contacts/{id}/anonymize");
        let (status, preview) = get_as(&router, &session, &uri).await;
        assert_eq!(status, 200);
        let of = |list: &str| preview["data"][list].clone();
        [
            of("erased_property_authorizations"),
            of("kept_property_authorizations"),
        ]
    };
    let of = |id: &str, code: &str, is_removed: bool, count: i64, signed_files: i64| {
        json!({ "property_id": id, "code": code, "is_removed": is_removed,
            "has_left": false, "count": count,
            "signed_files": signed_files })
    };
    let without_ids = |mut list: Value| {
        for line in list.as_array_mut().unwrap() {
            let ids = line.as_object_mut().unwrap().remove("ids").unwrap();
            assert_eq!(json!(ids.as_array().unwrap().len()), line["count"]);
        }
        list
    };
    let [erased, kept] = preview(&rui).await;
    let erased = without_ids(erased);
    assert_eq!(
        erased,
        json!([
            of(&own, "IM-0001", false, 2, 1),
            of(&left, "IM-0002", true, 1, 1),
            of(&shared, "IM-0003", false, 1, 1),
            of(&merged, "IM-0004", false, 2, 2),
        ])
    );
    assert_eq!(
        kept,
        json!([
            of(&left, "IM-0002", true, 1, 1),
            of(&shared, "IM-0003", false, 2, 2),
        ])
    );

    let by_property = async || -> Vec<(String, i64)> {
        sqlx::query_as(
            "SELECT p.id::text, count(a.id) FROM properties.properties p \
             LEFT JOIN properties.authorizations a ON a.property_id = p.id \
             GROUP BY p.id ORDER BY p.code_number",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = by_property().await;
    let done = anonymize(&router, &session, &rui, "Rui Inventado").await;
    assert_eq!(done, 204);
    let gone: Vec<(String, i64)> = before
        .into_iter()
        .zip(by_property().await)
        .map(|((id, before), (_, after))| (id, before - after))
        .collect();
    let told: Vec<(String, i64)> = erased
        .as_array()
        .unwrap()
        .iter()
        .map(|one| {
            let id = one["property_id"].as_str().unwrap().to_string();
            (id, one["count"].as_i64().unwrap())
        })
        .collect();
    assert_eq!(gone, told);
    // What was given with the one who left is now only of the other.
    let [erased, kept] = preview(&lia).await;
    let expected = json!([
        of(&left, "IM-0002", true, 1, 1),
        of(&shared, "IM-0003", false, 3, 3),
    ]);
    assert_eq!((without_ids(erased), kept), (expected, json!([])));
    app.close().await;
}

/// What an answer of 409 must leave as it was.
async fn everything(pool: &PgPool, storage: &Arc<dyn Storage>, workspace_id: Uuid) -> Vec<String> {
    let mut found = Vec::new();
    for table in [
        "customers.contacts",
        "properties.properties",
        "properties.owners",
        "properties.photos",
        "properties.documents",
        "properties.history",
        "properties.authorizations",
        "properties.authorization_signers",
        "properties.authorization_events",
        "kernel.outbox",
    ] {
        // What sends the events works on them meanwhile.
        let row = if table == "kernel.outbox" {
            "t.id::text"
        } else {
            "t::text"
        };
        let sql = format!("SELECT {row} FROM {table} t ORDER BY 1");
        let rows: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_all(pool)
            .await
            .unwrap();
        found.push(table.to_string());
        found.extend(rows);
    }
    for folder in [FOLDER, "property-documents", "property-photos"] {
        let mut files = storage.list(workspace_id, folder).await.unwrap();
        files.sort_unstable();
        found.extend(files);
    }
    found
}

#[sqlx::test(migrations = false)]
async fn only_the_authorizations_that_were_shown_are_erased(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let (router, storage) = with_storage(&app);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let conflict = (409, json!("conflict"));

    for is_merged in [false, true] {
        let [rui, lia] = people(&router, &session).await;
        let third = json!({ "name": "Bento Inventado", "whatsapp": "62900000006" });
        let bento = contact(&router, &session, third).await;
        let id = property(&router, &session, json!({})).await;
        // With another owner all the time, so that only the authorizations may differ.
        let owners = [rui.as_str(), &lia, &bento];
        let set = set_owners(&router, &session, &id, (1, &owners)).await;
        assert_eq!(set.0, 200);
        let alone = give(&router, &session, &id, &[&rui]).await["id"].clone();
        give(&router, &session, &id, &[&rui, &lia]).await;
        let shown = shown_to_go(&router, &session, &rui, "Rui Inventado").await;
        let with = |ids: Value| {
            json!({ "name": "Rui Inventado", "erased_property_ids": [],
                "erased_authorization_ids": ids, "erased_rental_file_ids": [],
                "leaving_unit_ids": [], "leaving_reservation_ids": [] })
        };
        assert_eq!(shown, with(json!([alone])));

        if is_merged {
            merge(&router, &session, &rui, &lia).await;
        } else {
            let done = anonymize(&router, &session, &lia, "Lia Inventada").await;
            assert_eq!(done, 204);
        }
        let before = everything(&pool, &storage, ana.workspace_id).await;
        for shown in [
            json!({ "name": "Rui Inventado" }),
            with(json!([])),
            shown,
            with(json!([alone, Uuid::now_v7()])),
        ] {
            let refused = anonymize_as_shown(&router, &session, &rui, &shown).await;
            assert_eq!((refused.0, refused.1["error"]["code"].clone()), conflict);
        }
        let other_name = json!({ "name": "Outra Pessoa" });
        let refused = anonymize_as_shown(&router, &session, &rui, &other_name).await;
        assert_eq!(
            (refused.0, &refused.1["error"]["field"]),
            (422, &json!("name"))
        );
        let after = everything(&pool, &storage, ana.workspace_id).await;
        assert_eq!(after, before);

        let mut shown = shown_to_go(&router, &session, &rui, "Rui Inventado").await;
        let ids = shown["erased_authorization_ids"].as_array_mut().unwrap();
        assert_eq!(ids.len(), 2);
        // One less than what was shown changes nothing for who asked.
        ids.push(json!(Uuid::now_v7()));
        let done = anonymize_as_shown(&router, &session, &rui, &shown).await;
        assert_eq!(done.0, 204, "{}", done.1);
        assert_eq!(rows(&pool).await, [0; 3]);
        let files = storage.list(ana.workspace_id, FOLDER).await.unwrap();
        assert_eq!(files, Vec::<String>::new());
    }

    let [_, lia] = people(&router, &session).await;
    let only_the_name = json!({ "name": "Lia Inventada" });
    let done = anonymize_as_shown(&router, &session, &lia, &only_the_name).await;
    assert_eq!(done.0, 204, "{}", done.1);
    app.close().await;
}

async fn merge(router: &Router, session: &str, kept: &str, other: &str) {
    let body = json!({ "version": 1, "other_id": other, "other_version": 1 });
    let uri = format!("/api/contacts/{kept}/merge");
    let done = call(router, session, "POST", &uri, body).await;
    assert_eq!(done.0, 200, "{}", done.1);
}

/// Of these owners, with everything that is erased for good: address, registry number, photo and file.
async fn full_property(router: &Router, session: &str, owners: &[&str]) -> String {
    let id = property(router, session, json!({ "street": "Rua Inventada" })).await;
    let set = set_owners(router, session, &id, (1, owners)).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let of = format!("/api/properties/{id}");
    let number = json!({ "version": 2, "registry_number": "55.443" });
    let set = call(
        router,
        session,
        "PUT",
        &format!("{of}/registry-number"),
        number,
    )
    .await;
    assert_eq!(set.0, 200, "{}", set.1);
    let key = Uuid::now_v7();
    for (uri, bytes) in [
        ("documents?kind=floor_plan".to_string(), PDF),
        (
            format!("photos?action_id={key}&batch_id={key}&place=1"),
            JPG,
        ),
    ] {
        let sent = upload(
            router,
            session,
            ("POST", &format!("{of}/{uri}")),
            bytes.to_vec(),
        )
        .await;
        assert_eq!(sent.0, 201);
    }
    id
}

/// Address, registry number, photos and files, and whether it was emptied.
async fn left_in(pool: &PgPool, id: &str) -> (bool, bool, i64, i64, bool) {
    sqlx::query_as(
        "SELECT street IS NOT NULL, registry_number IS NOT NULL, \
         (SELECT count(*) FROM properties.photos WHERE property_id = p.id), \
         (SELECT count(*) FROM properties.documents WHERE property_id = p.id), \
         anonymized_at IS NOT NULL FROM properties.properties p WHERE id = $1::uuid",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

const WHOLE: (bool, bool, i64, i64, bool) = (true, true, 1, 1, false);
const EMPTIED: (bool, bool, i64, i64, bool) = (false, false, 0, 0, true);

#[sqlx::test(migrations = false)]
async fn only_the_properties_that_were_shown_are_erased(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let (router, storage) = with_storage(&app);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let stored = async || {
        let mut found = 0;
        for folder in ["property-documents", "property-photos"] {
            let files = storage.list(ana.workspace_id, folder).await.unwrap();
            found += files.len();
        }
        found
    };

    for how in ["anonymized", "taken out", "merged", "of a removed property"] {
        let [rui, lia] = people(&router, &session).await;
        let id = full_property(&router, &session, &[&rui, &lia]).await;
        let uri = format!("/api/properties/{id}");
        let version = get_as(&router, &session, &uri).await.1["data"]["version"].clone();
        if how == "of a removed property" {
            let removal = format!("{uri}?version={version}");
            let removed = call(&router, &session, "DELETE", &removal, Value::Null).await;
            assert_eq!(removed.0, 204, "{}", removed.1);
        }
        let shown = shown_to_go(&router, &session, &rui, "Rui Inventado").await;
        assert_eq!(shown["erased_property_ids"], json!([]));

        match how {
            "taken out" => {
                let version = version.as_i64().unwrap();
                let set = set_owners(&router, &session, &id, (version, &[&rui])).await;
                assert_eq!(set.0, 200);
            }
            "merged" => merge(&router, &session, &rui, &lia).await,
            _ => {
                let done = anonymize(&router, &session, &lia, "Lia Inventada").await;
                assert_eq!(done, 204);
            }
        }
        let before = everything(&pool, &storage, ana.workspace_id).await;
        let elsewhere = json!({ "name": "Rui Inventado", "erased_property_ids": [Uuid::now_v7()] });
        for shown in [json!({ "name": "Rui Inventado" }), shown, elsewhere] {
            let refused = anonymize_as_shown(&router, &session, &rui, &shown).await;
            let answer = (refused.0, &refused.1["error"]["code"]);
            assert_eq!(answer, (409, &json!("conflict")), "{how}");
        }
        let after = everything(&pool, &storage, ana.workspace_id).await;
        assert_eq!(after, before, "{how}");
        assert_eq!(
            (left_in(&pool, &id).await, stored().await),
            (WHOLE, 2),
            "{how}"
        );

        let shown = shown_to_go(&router, &session, &rui, "Rui Inventado").await;
        assert_eq!(shown["erased_property_ids"], json!([id]), "{how}");
        let done = anonymize_as_shown(&router, &session, &rui, &shown).await;
        assert_eq!(done.0, 204, "{how} {}", done.1);
        assert_eq!(
            (left_in(&pool, &id).await, stored().await),
            (EMPTIED, 0),
            "{how}"
        );
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_property_that_gains_an_owner_after_the_preview_stays(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let [rui, lia] = people(&router, &session).await;
    let id = full_property(&router, &session, &[&rui]).await;
    let shown = shown_to_go(&router, &session, &rui, "Rui Inventado").await;
    assert_eq!(shown["erased_property_ids"], json!([id]));
    let uri = format!("/api/properties/{id}");
    let version = get_as(&router, &session, &uri).await.1["data"]["version"].clone();
    let version = version.as_i64().unwrap();
    let set = set_owners(&router, &session, &id, (version, &[&rui, &lia])).await;
    assert_eq!(set.0, 200);

    let done = anonymize_as_shown(&router, &session, &rui, &shown).await;
    assert_eq!(done.0, 204, "{}", done.1);
    assert_eq!(left_in(&pool, &id).await, WHOLE);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_last_two_owners_anonymized_at_the_same_time_need_a_second_look(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for _ in 0..5 {
        let [rui, lia] = people(&router, &session).await;
        let id = full_property(&router, &session, &[&rui, &lia]).await;
        let of_rui = shown_to_go(&router, &session, &rui, "Rui Inventado").await;
        let of_lia = shown_to_go(&router, &session, &lia, "Lia Inventada").await;
        let (first, second) = tokio::join!(
            anonymize_as_shown(&router, &session, &rui, &of_rui),
            anonymize_as_shown(&router, &session, &lia, &of_lia),
        );
        let mut done = [first.0, second.0];
        let (last, name) = if done[0] == 204 {
            (&lia, "Lia Inventada")
        } else {
            (&rui, "Rui Inventado")
        };
        done.sort_unstable();
        assert_eq!(done, [204, 409]);
        assert_eq!(left_in(&pool, &id).await, WHOLE);
        assert_eq!(anonymize(&router, &session, last, name).await, 204);
        assert_eq!(left_in(&pool, &id).await, EMPTIED);
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn what_another_account_has_in_the_lists_changes_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let bia = Person::bia(&pool, "owner").await.sign_in(&router).await;
    let mut given = Vec::new();
    for session in [&ana, &bia] {
        let [rui, _] = people(&router, session).await;
        let id = property(&router, session, json!({})).await;
        let set = set_owners(&router, session, &id, (1, &[&rui])).await;
        assert_eq!(set.0, 200);
        let one = give(&router, session, &id, &[&rui]).await["id"].clone();
        given.push((rui, [json!(id), one]));
    }
    let [(rui, of_ana), (_, of_bia)] = given.try_into().unwrap();
    let shown = |[properties, authorizations]: [Value; 2]| {
        json!({ "name": "Rui Inventado", "erased_property_ids": properties,
            "erased_authorization_ids": authorizations })
    };

    let of_nobody = [0, 1].map(|_| json!(Uuid::now_v7()));
    let mut answers = Vec::new();
    for ids in [&of_bia, &of_nobody] {
        let shown = shown(ids.clone().map(|id| json!([id])));
        answers.push(anonymize_as_shown(&router, &ana, &rui, &shown).await);
    }
    assert_eq!(answers[0].0, 409);
    assert_eq!(answers[0], answers[1]);
    assert_eq!(rows(&pool).await[0], 2);
    let all = shown([0, 1].map(|kind| json!([of_ana[kind], of_bia[kind]])));
    let done = anonymize_as_shown(&router, &ana, &rui, &all).await;
    assert_eq!(done.0, 204, "{}", done.1);
    let left: Vec<String> = sqlx::query_scalar(
        "SELECT id::text FROM properties.properties WHERE anonymized_at IS NULL \
         UNION ALL SELECT id::text FROM properties.authorizations",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(json!(left), json!(of_bia));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_hint_of_the_fee_is_said_only_when_it_is_on_and_there_are_properties(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router(app.clone())).await;
    for (is_on, properties_enabled, said) in [
        (true, true, Some(&json!(true))),
        (true, false, None),
        (false, true, None),
    ] {
        let config = AuthConfig {
            authorization_fee_hint_enabled: is_on,
            properties_enabled,
            ..auth_config()
        };
        let router = super::properties::configured(&app, config);
        let (_, me) = get_as(&router, &session, "/api/me").await;
        assert_eq!(me["data"].get("authorization_fee_hint_enabled"), said);
    }
    app.close().await;
}
