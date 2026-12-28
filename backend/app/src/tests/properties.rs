use auth::ManagerGuard;
use shared_kernel::Storage;

use super::uploads::{JPG, upload};
use super::*;

pub(super) fn body() -> Value {
    json!({ "action_id": Uuid::now_v7(), "purpose": "sale", "category": "apartment",
        "state": "GO", "city": "Goiânia", "district": "Setor Bueno", "sale_price_cents": 100 })
}

pub(super) fn turned_off(pool: &PgPool) -> Router {
    switched(pool, false, true, true)
}

pub(super) fn switched(
    pool: &PgPool,
    properties_enabled: bool,
    developments_enabled: bool,
    rental_months_enabled: bool,
) -> Router {
    let config = AuthConfig {
        properties_enabled,
        developments_enabled,
        rental_months_enabled,
        ..auth_config()
    };
    configured(pool, config)
}

pub(super) fn configured(pool: &PgPool, config: AuthConfig) -> Router {
    configured_with(pool, config, Arc::new(InMemoryStorage::default()))
}

pub(super) fn configured_with(
    pool: &PgPool,
    config: AuthConfig,
    storage: Arc<InMemoryStorage>,
) -> Router {
    let auth = AuthContext::new(
        pool.clone(),
        config,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
        Arc::new(InMemoryStorage::default()),
    )
    .with_manager_guard(Arc::new(ManagersOfAccount));
    let mut customers = customers_context(pool, &auth);
    customers.storage = storage;
    showing_the_active_account(http::router(
        pool.clone(),
        auth,
        customers,
        assistant_on(),
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    ))
}

#[sqlx::test(migrations = false)]
async fn each_role_does_what_the_matrix_says_with_the_api_role(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let owner = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "broker").await;
    let session = owner.sign_in(&router).await;
    let (status, created) = call(&router, &session, "POST", "/api/properties", body()).await;
    assert_eq!(status, 201, "{created}");
    let uri = format!(
        "/api/properties/{}",
        created["data"]["id"].as_str().unwrap()
    );
    let (_, me) = get_as(&router, &session, "/api/me").await;
    assert_eq!(me["data"]["properties_enabled"], true);

    sqlx::query("UPDATE auth.members SET workspace_id = $1 WHERE user_id = $2")
        .bind(owner.workspace_id)
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let session = bia.sign_in(&router).await;
    for (role, read, write, remove) in [
        ("broker", 200, 201, 403),
        ("assistant", 200, 201, 403),
        ("finance", 403, 403, 403),
        ("admin", 200, 201, 204),
    ] {
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(bia.user_id)
            .execute(&pool)
            .await
            .unwrap();
        let got = get_as(&router, &session, &uri).await.0;
        let wrote = call(&router, &session, "POST", "/api/properties", body()).await;
        let removal = format!("{uri}?version=1");
        let removed = call(&router, &session, "DELETE", &removal, Value::Null).await;
        assert_eq!(
            [got.as_u16(), wrote.0, removed.0],
            [read, write, remove],
            "{role}"
        );
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn each_role_changes_the_developments_as_the_matrix_says_with_the_api_role(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let owner = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "broker").await;
    let body = || {
        json!({ "action_id": Uuid::now_v7(), "name": "Residencial Inventado",
            "developer_name": "Construtora Exemplo", "category": "apartment", "state": "GO",
            "city": "Goiânia", "district": "Setor Bueno", "accepts_same_name": true })
    };
    let session = owner.sign_in(&router).await;
    let (status, created) = call(&router, &session, "POST", "/api/developments", body()).await;
    assert_eq!(status, 201, "{created}");
    let uri = format!(
        "/api/developments/{}",
        created["data"]["id"].as_str().unwrap()
    );
    // Another developer erases the one that nothing uses, with the grants of the API.
    let other = json!({ "version": 1, "developer_name": "Outra Exemplo" });
    let (status, saved) = call(&router, &session, "PATCH", &uri, other).await;
    assert_eq!(status, 200, "{saved}");
    let plan = json!({ "action_id": Uuid::now_v7(), "floor_plan": { "name": "Da titular",
        "category": "apartment", "availability": "available" } });
    let plans = format!("{uri}/floor-plans");
    let (status, owner_plan) = call(&router, &session, "POST", &plans, plan).await;
    assert_eq!(status, 201, "{owner_plan}");
    let owner_plan = owner_plan["data"]["id"].clone();
    let owner_session = session;
    sqlx::query("UPDATE auth.members SET workspace_id = $1 WHERE user_id = $2")
        .bind(owner.workspace_id)
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let session = bia.sign_in(&router).await;
    for (role, read, write, remove) in [
        ("broker", 200, 201, 403),
        ("assistant", 200, 201, 403),
        ("finance", 403, 403, 403),
        ("admin", 200, 201, 204),
    ] {
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(bia.user_id)
            .execute(&pool)
            .await
            .unwrap();
        let got = get_as(&router, &session, &uri).await.0;
        let wrote = call(&router, &session, "POST", "/api/developments", body()).await;
        let plan = json!({ "action_id": Uuid::now_v7(), "floor_plan": { "name": role,
            "category": "apartment", "availability": "available" } });
        let plans = format!("{uri}/floor-plans");
        let (planned, answer) = call(&router, &session, "POST", &plans, plan).await;
        if let Some(id) = answer["data"]["id"].as_str() {
            let removal = format!("{plans}/{id}?version=1");
            let removed = call(&router, &session, "DELETE", &removal, Value::Null).await;
            assert_eq!(removed.0, remove, "{role}");
        }
        let (_, shown) = call(&router, &owner_session, "GET", &uri, Value::Null).await;
        let version = shown["data"]["catalog_version"].as_i64().unwrap();
        let prices = json!([{ "floor_plan_id": owner_plan, "price_cents": 100 }]);
        let mut list = json!({ "action_id": Uuid::now_v7(), "catalog_version": version,
            "starts_on": format!("2999-01-{:02}", version), "prices": prices });
        let lists = format!("{uri}/price-lists");
        let (listed, answer) = call(&router, &session, "POST", &lists, list.clone()).await;
        assert_eq!(listed, write, "{role} {answer}");
        if let Some(id) = answer["data"]["id"].as_str() {
            let one = format!("{lists}/{id}");
            list["catalog_version"] = json!(version + 1);
            list["prices"][0]["price_cents"] = json!(200);
            let (corrected, answer) = call(&router, &session, "PUT", &one, list).await;
            assert_eq!(corrected, 200, "{role} {answer}");
            let removal = format!("{one}?catalog_version={}", version + 2);
            let (erased, answer) = call(&router, &session, "DELETE", &removal, Value::Null).await;
            assert_eq!(erased, 204, "{role} {answer}");
        }
        let removal = format!("{uri}?version=2");
        let removed = call(&router, &session, "DELETE", &removal, Value::Null).await;
        assert_eq!(
            [got.as_u16(), wrote.0, planned, removed.0],
            [read, write, write, remove],
            "{role}"
        );
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn each_role_changes_the_photos_as_the_matrix_says_with_the_api_role(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let owner = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "broker").await;
    let session = owner.sign_in(&router).await;
    let (_, created) = call(&router, &session, "POST", "/api/properties", body()).await;
    let id = created["data"]["id"].as_str().unwrap();
    let new = json!({ "action_id": Uuid::now_v7(), "name": "Residencial Inventado",
        "developer_name": "Construtora Exemplo", "category": "apartment", "state": "GO",
        "city": "Goiânia", "district": "Setor Bueno" });
    let (status, created) = call(&router, &session, "POST", "/api/developments", new).await;
    assert_eq!(status, 201, "{created}");
    let development = created["data"]["id"].as_str().unwrap();
    let development = format!("/api/developments/{development}");
    let plans = format!("{development}/floor-plans");
    let plan = json!({ "action_id": Uuid::now_v7(), "floor_plan": { "name": "2 quartos",
        "category": "apartment", "availability": "available" } });
    let (status, added) = call(&router, &session, "POST", &plans, plan).await;
    assert_eq!(status, 201, "{added}");
    let plan = added["data"]["id"].as_str().unwrap();
    let albums = [
        format!("/api/properties/{id}/photos"),
        format!("{development}/photos"),
        format!("{plans}/{plan}/photos"),
    ];
    sqlx::query("UPDATE auth.members SET workspace_id = $1 WHERE user_id = $2")
        .bind(owner.workspace_id)
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let bia_session = bia.sign_in(&router).await;
    for (role, writes) in [
        ("owner", true),
        ("admin", true),
        ("broker", true),
        ("assistant", true),
        ("finance", false),
    ] {
        let as_bia = role != "owner";
        if as_bia {
            sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
                .bind(role)
                .bind(bia.user_id)
                .execute(&pool)
                .await
                .unwrap();
        }
        let doer = if as_bia { &bia_session } else { &session };
        for photos in &albums {
            let send = async |session: &str| {
                let key = Uuid::now_v7();
                let route = format!("{photos}?action_id={key}&batch_id={key}&place=1");
                let bytes = [JPG, key.as_bytes()].concat();
                upload(&router, session, ("POST", &route), bytes).await.0
            };
            assert_eq!(send(&session).await, 201);
            let (_, album) = get_as(&router, &session, photos).await;
            let photo = album["data"][0]["id"].as_str().unwrap();
            let uri = format!("{photos}/{photo}");
            let order = json!({ "version": album["meta"]["version"], "photo_ids": [photo] });
            let answers = [
                get_as(&router, doer, photos).await.0.as_u16(),
                call(&router, doer, "PUT", &format!("{photos}/order"), order)
                    .await
                    .0,
                call(&router, doer, "PATCH", &uri, json!({ "caption": "Sala" }))
                    .await
                    .0,
                call(
                    &router,
                    doer,
                    "POST",
                    &format!("{uri}/preparation"),
                    Value::Null,
                )
                .await
                .0,
                call(&router, doer, "DELETE", &uri, Value::Null).await.0,
                send(doer).await,
            ];
            let expected = if writes {
                [200, 200, 200, 200, 204, 201]
            } else {
                [403; 6]
            };
            assert_eq!(answers, expected, "{role} {photos}");
            sqlx::query("DELETE FROM properties.photos")
                .execute(&pool)
                .await
                .unwrap();
        }
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn turned_off_or_in_an_agency_the_routes_do_not_exist(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let individual = Person::insert(
        &pool,
        "dani@example.com",
        "+5562900000004",
        "52998224725",
        "owner",
    )
    .await;
    let (_, [owner, _, _]) = customer_ownership::agency(&pool).await;
    for (router, person) in [
        (turned_off(&pool), &individual),
        (turned_off(&pool), &owner),
        (router(pool.clone()), &owner),
    ] {
        let session = person.sign_in(&router).await;
        let (_, me) = get_as(&router, &session, "/api/me").await;
        assert_eq!(me["data"]["properties_enabled"], false);
        let listed = get_as(&router, &session, "/api/properties").await;
        assert_eq!(listed.0, 404);
        let refused = call(&router, &session, "POST", "/api/properties", body()).await;
        assert_eq!(refused.0, 404);
    }
}

#[sqlx::test(migrations = false)]
async fn in_an_agency_a_tab_of_another_account_is_told_before_the_routes_do_not_exist(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let router = bare_router(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let (agency, [owner, _, _]) = customer_ownership::agency(&pool).await;
    let session = owner.sign_in(&router).await;
    let missing = (404, "not_found");
    let changed = (409, "workspace_changed");
    let outdated = (422, "page_outdated");
    let signed_out = (401, "unauthorized");
    for (session, shown, read, write) in [
        (session.as_str(), Some(agency), missing, missing),
        (session.as_str(), Some(Uuid::now_v7()), changed, changed),
        (session.as_str(), None, missing, outdated),
        ("", None, signed_out, signed_out),
    ] {
        let mut answered = 0;
        for (route, status, body) in answers_of_every_account_route(&router, session, shown).await {
            let (_, path) = route.split_once(' ').unwrap();
            if !assistant_locks::of_properties(path) {
                continue;
            }
            let (expected, code) = if route.starts_with("get ") {
                read
            } else {
                write
            };
            let answer = (status, &body["error"]["code"]);
            assert_eq!(answer, (expected, &json!(code)), "{route} {shown:?}");
            answered += 1;
        }
        assert_eq!(answered, 154);
    }
}

/// What an agency reaches with the key on, of what answers without a property: the lists, and whatever asks for a
/// body or a version before it looks for the property.
const OPEN_IN_AN_AGENCY: &[&str] = &[
    "delete /api/photo-logo",
    "delete /api/properties/{id}",
    "delete /api/properties/{id}/rentals/{rental_id}",
    "delete /api/properties/{id}/rentals/{rental_id}/adjustments/{adjustment_id}",
    "delete /api/properties/{id}/rentals/{rental_id}/ending",
    "get /api/followed-deals",
    "get /api/photo-logo",
    "get /api/properties",
    "get /api/properties/authorization-notices",
    "get /api/properties/captors",
    "get /api/properties/places",
    "get /api/properties/removed",
    "get /api/properties/rental-notices",
    "get /api/properties/side-requests",
    "patch /api/properties/{id}",
    "patch /api/properties/{id}/photos/{photo_id}",
    "post /api/properties",
    "post /api/properties/matches",
    "post /api/properties/matches/registry-number",
    "post /api/properties/searches",
    "post /api/properties/{id}/authorizations",
    "post /api/properties/{id}/authorizations/{authorization_id}/ending",
    "post /api/properties/{id}/authorizations/{authorization_id}/file",
    "post /api/properties/{id}/documents",
    "post /api/properties/{id}/photos",
    "post /api/properties/{id}/referral/remove",
    "post /api/properties/{id}/rentals",
    "post /api/properties/{id}/rentals/{rental_id}/adjustments",
    "post /api/properties/{id}/rentals/{rental_id}/ending",
    "post /api/properties/{id}/rentals/{rental_id}/files",
    "post /api/properties/{id}/rentals/{rental_id}/penalty-previews",
    "post /api/properties/{id}/rentals/{rental_id}/renewal-dismissal",
    "post /api/properties/{id}/side-requests",
    "put /api/photo-logo",
    "put /api/properties/{id}/authorizations/{authorization_id}",
    "put /api/properties/{id}/captor",
    "put /api/properties/{id}/owners",
    "put /api/properties/{id}/photos/order",
    "put /api/properties/{id}/referral",
    "put /api/properties/{id}/referral/validity",
    "put /api/properties/{id}/registry-number",
    "put /api/properties/{id}/rentals/{rental_id}",
    "put /api/properties/{id}/rentals/{rental_id}/end",
    "put /api/properties/{id}/status",
];

/// The other open routes answer 404 here, as the closed ones: the tests of the module reach them with a property.
/// The developments, the months and what arrived with a broker stay closed with the key on.
#[sqlx::test(migrations = false)]
async fn in_an_agency_the_lists_of_the_properties_open_only_with_their_key(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let (agency, [owner, _, _]) = customer_ownership::agency(&pool).await;
    for agency_properties_enabled in [false, true] {
        let config = AuthConfig {
            agency_properties_enabled,
            ..auth_config()
        };
        let router = configured(&pool, config);
        let session = owner.sign_in(&router).await;
        let (_, me) = get_as(&router, &session, "/api/me").await;
        for (flag, expected) in [
            ("properties_enabled", agency_properties_enabled),
            ("can_register_properties", agency_properties_enabled),
            ("developments_enabled", false),
            ("development_units_enabled", false),
            ("rental_months_enabled", false),
            ("rental_fees_enabled", false),
        ] {
            assert_eq!(me["data"][flag], expected, "{flag}");
        }
        let answers = answers_of_every_account_route(&router, &session, Some(agency)).await;
        let mut closed = [0; 3];
        let mut open = Vec::new();
        for (route, status, body) in answers {
            let (_, path) = route.split_once(' ').unwrap();
            if !assistant_locks::of_properties(path) {
                continue;
            }
            if status != 404 {
                open.push(route);
                continue;
            }
            assert_eq!(body["error"]["code"], "not_found", "{route}");
            let group = if path.starts_with("/api/develop") {
                0
            } else if path.contains("rental-month") {
                1
            } else {
                2
            };
            closed[group] += 1;
        }
        assert!(closed.iter().all(|routes| *routes > 0), "{closed:?}");
        open.sort_unstable();
        let expected: &[&str] = match agency_properties_enabled {
            true => OPEN_IN_AN_AGENCY,
            false => &[],
        };
        assert_eq!(open, expected);
        assert_eq!(closed.iter().sum::<i32>() + expected.len() as i32, 154);
    }
}

/// The property of the agency `workspace_id` that `captor` captures.
async fn captured(pool: &PgPool, workspace_id: Uuid, captor: Uuid) -> Uuid {
    let id = customer_ownership::erasure_requests::property_of(pool, workspace_id, &[]).await;
    let captured = "UPDATE properties.properties SET belongs_to = 'agency', captor_member_id = $2 \
                    WHERE id = $1";
    let captured = sqlx::query(captured).bind(id).bind(captor);
    captured.execute(pool).await.unwrap();
    id
}

async fn set_role(conn: &mut sqlx::PgConnection, member: Uuid, role: &str) {
    let changed = sqlx::query("UPDATE auth.members SET role = $2 WHERE id = $1");
    changed.bind(member).bind(role).execute(conn).await.unwrap();
}

/// The request was let in with the role of before, and waits for the change to end.
#[sqlx::test(migrations = false)]
async fn who_loses_a_permission_meanwhile_writes_nothing_in_a_property(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let config = AuthConfig {
        agency_properties_enabled: true,
        ..auth_config()
    };
    let storage = Arc::new(InMemoryStorage::default());
    let router = configured_with(&app, config, storage.clone());
    let (agency, [_, bia, caio]) = customer_ownership::agency(&pool).await;
    let bia_id = customer_ownership::member_of(&pool, &bia).await;
    let caio_id = customer_ownership::member_of(&pool, &caio).await;
    let property = captured(&pool, agency, bia_id).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let one = format!("/api/properties/{property}");
    let edit = async || {
        let body = json!({ "version": 1, "private_notes": "Outra chave" });
        let sent = call(&router, &of_caio, "PATCH", &one, body).await;
        (sent.0, sent.1["error"]["code"].clone())
    };
    let key = Uuid::now_v7();
    let photos = format!("{one}/photos?action_id={key}&batch_id={key}&place=1");
    let photo = async || {
        let sent = upload(&router, &of_bia, ("POST", &photos), JPG.to_vec()).await;
        (sent.0, sent.1)
    };
    let trace = async || {
        let trace: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM kernel.outbox), (SELECT count(*) FROM properties.photos), \
             (SELECT sum(version)::bigint FROM properties.properties)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let files = storage.list(agency, "property-photos").await.unwrap();
        (trace, files.len())
    };
    let mut conn = pool.acquire().await.unwrap();
    // A manager edits the one of a colleague, and a broker sends a photo of their own.
    set_role(&mut conn, caio_id, "admin").await;
    set_role(&mut conn, bia_id, "broker").await;
    drop(conn);
    let before = trace().await;
    for (member, role, is_edit) in [(caio_id, "broker", true), (bia_id, "assistant", false)] {
        let mut changing = pool.begin().await.unwrap();
        let alone =
            "SELECT pg_advisory_xact_lock(hashtextextended('customers.members:' || $1::text, 0))";
        let alone = sqlx::query(alone).bind(member);
        alone.execute(&mut *changing).await.unwrap();
        set_role(&mut changing, member, role).await;
        let send = async {
            match is_edit {
                true => edit().await,
                false => photo().await,
            }
        };
        let (answer, ()) = tokio::join!(send, async {
            deal_properties::wait_for(&pool, "%pg_advisory_xact_lock_shared%", 1).await;
            changing.commit().await.unwrap();
        });
        assert_eq!(answer, (409, json!("refused")), "{role}");
        assert_eq!(trace().await, before, "{role}");
    }
    // Asked again, the new role answers.
    assert_eq!(edit().await.0, 403);
    assert_eq!(photo().await.0, 403);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_change_of_role_waits_for_what_the_person_is_saving(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let config = AuthConfig {
        agency_properties_enabled: true,
        ..auth_config()
    };
    let router = configured(&app, config);
    let (agency, [owner, bia, _]) = customer_ownership::agency(&pool).await;
    let bia_id = customer_ownership::member_of(&pool, &bia).await;
    set_role(&mut pool.acquire().await.unwrap(), bia_id, "broker").await;
    let property = captured(&pool, agency, bia_id).await;
    let of_bia = bia.sign_in(&router).await;
    let of_owner = owner.sign_in(&router).await;
    // Where every write ends, with the membership already shared.
    let mut held = pool.begin().await.unwrap();
    let stop = sqlx::query("LOCK TABLE kernel.outbox IN SHARE MODE");
    stop.execute(&mut *held).await.unwrap();
    let notes = json!({ "version": 1, "private_notes": "Outra chave" });
    let one = format!("/api/properties/{property}");
    let saving = deal_properties::spawn(&router, &of_bia, "PATCH", one, notes);
    deal_properties::wait_for(&pool, "%INSERT INTO kernel.outbox%", 1).await;
    let role = new_role("admin");
    let member = format!("/api/members/{bia_id}");
    let changing = deal_properties::spawn(&router, &of_owner, "PATCH", member, role);
    deal_properties::wait_for(&pool, "%pg_advisory_xact_lock(%", 1).await;
    held.commit().await.unwrap();
    for sent in [saving, changing] {
        let (status, answer) = sent.await.unwrap();
        assert_eq!(status, 200, "{answer}");
    }
    app.close().await;
}

/// Rui is the customer of Bia. Caio captures two properties of his, where he also is the tenant and signed.
#[sqlx::test(migrations = false)]
async fn who_captures_reads_the_customer_of_a_colleague_by_a_reference_of_that_property(
    pool: PgPool,
) {
    use customer_ownership::erasure_requests::property_of;
    let app = app_role_pool(&pool).await;
    let config = AuthConfig {
        agency_properties_enabled: true,
        ..auth_config()
    };
    let router = configured(&app, config);
    let (agency, [owner, bia, caio]) = customer_ownership::agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let of_the_owner = owner.sign_in(&router).await;
    let rui = customer_ownership::register(&router, &of_bia, "Rui da Bia", Some("me")).await;
    let captor = customer_ownership::member_of(&pool, &caio).await;
    let [first, second] = [
        property_of(&pool, agency, &[rui]).await,
        property_of(&pool, agency, &[rui]).await,
    ];
    for change in [
        "UPDATE properties.properties SET belongs_to = 'agency', captor_member_id = $1 WHERE $2 <> $1",
        "INSERT INTO properties.rentals (id, workspace_id, property_id, action_id, kind, starts_on, \
         term_started_on, rent_cents, due_day, registered_by_member_id, created_at) \
         SELECT id, workspace_id, id, id, 'residential', '2026-01-01', '2026-01-01', 100, 5, $1, now() \
         FROM properties.properties WHERE $2 <> $1",
        "INSERT INTO properties.rental_parties SELECT workspace_id, id, $2, role \
         FROM properties.rentals, unnest(ARRAY['landlord', 'tenant']) AS role WHERE $1 <> $2",
        "INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, \
         given_to, is_exclusive, starts_on, registered_by_member_id, created_at) \
         SELECT id, workspace_id, id, id, 'sale', 'Corretor Inventado', false, '2026-01-01', $1, now() \
         FROM properties.properties WHERE $2 <> $1",
        "INSERT INTO properties.authorization_signers SELECT workspace_id, id, $2 \
         FROM properties.authorizations WHERE $1 <> $2",
    ] {
        let changed = sqlx::query(change).bind(captor).bind(rui);
        changed.execute(&pool).await.unwrap();
    }
    let read = async |session: &str, path: String| {
        let (status, body) = get_as(&router, session, &format!("/api/properties/{path}")).await;
        assert_eq!(status, 200, "{path} {body}");
        body["data"].clone()
    };
    let people = async |session: &str, property: Uuid| {
        let owners = read(session, format!("{property}/owners")).await;
        let signed = read(session, format!("{property}/authorizations")).await;
        let rentals = read(session, format!("{property}/rentals")).await;
        let lists = [
            &owners["owners"],
            &signed[0]["signers"],
            &rentals[0]["landlords"],
            &rentals[0]["tenants"],
        ];
        lists.map(|list| {
            let [person] = &list.as_array().unwrap()[..] else {
                panic!("{list}");
            };
            assert_eq!(person["name"], "Rui da Bia");
            person.clone()
        })
    };
    let mut references = Vec::new();
    for property in [first, second] {
        let seen = people(&of_caio, property).await;
        for person in &seen {
            assert_eq!(person["contact_id"], Value::Null);
            assert_eq!(person["whatsapp"], "+5562987654321");
            assert_eq!(person["reference"], seen[0]["reference"]);
            assert!(!person.to_string().contains(&rui.to_string()));
        }
        // The same one each time, or what the person sends back would find nobody.
        assert_eq!(people(&of_caio, property).await, seen);
        references.push(seen[0]["reference"].as_str().unwrap().to_owned());
        for person in people(&of_the_owner, property).await {
            assert_eq!(person["contact_id"], json!(rui));
            assert_eq!(person.get("reference"), None);
        }
    }
    assert_ne!(references[0], references[1]);

    let elsewhere = [
        "/api/contacts/{}",
        "/api/properties/of-owner/{}",
        "/api/properties/referred-by/{}",
        "/api/properties/rentals-of/{}",
        "/api/properties/{}/overview",
    ];
    for uri in elsewhere {
        let of = async |id: &str| get_as(&router, &of_caio, &uri.replace("{}", id)).await;
        let unknown = of(&Uuid::now_v7().to_string()).await;
        assert_eq!(unknown.0, 404, "{uri}");
        for id in [&references[0], &rui.to_string()] {
            assert_eq!(of(id).await, unknown, "{uri}");
        }
    }

    // Another reader, who does not see Rui either, has another one of the same property.
    let ana = customer_ownership::member_of(&pool, &owner).await;
    for change in [
        "UPDATE auth.members SET role = 'broker' WHERE id = $1 AND $2 <> $1",
        "INSERT INTO auth.rule_acceptances (id, workspace_id, member_id, workspace_name, text_version, \
         hold_days, accepted_at) SELECT $1, workspace_id, id, 'Imobiliária Inventada', 1, 90, \
         '2026-01-01' FROM auth.members WHERE id = $1 AND $2 <> $1",
        "UPDATE properties.properties SET captor_member_id = $1 WHERE id = $2",
    ] {
        let changed = sqlx::query(change)
            .bind(ana)
            .bind(first)
            .execute(&pool)
            .await;
        assert_eq!(changed.unwrap().rows_affected(), 1, "{change}");
    }
    let [owner, ..] = people(&of_the_owner, first).await;
    assert_eq!(owner["contact_id"], Value::Null);
    assert!(owner["reference"].is_string());
    assert_ne!(owner["reference"], json!(references[0]));

    // Who left with their broker is no customer of the agency.
    let left = "UPDATE customers.contacts SET transferred_at = now() WHERE id = $1";
    sqlx::query(left).bind(rui).execute(&pool).await.unwrap();
    let owners = read(&of_caio, format!("{second}/owners")).await;
    assert_eq!(owners["owners"], json!([]));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn developments_exist_only_with_their_switch_and_the_one_of_the_properties(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    for (properties, developments) in [(true, true), (true, false), (false, true), (false, false)] {
        let router = switched(&pool, properties, developments, true);
        let session = ana.sign_in(&router).await;
        let (_, me) = get_as(&router, &session, "/api/me").await;
        let expected = properties && developments;
        assert_eq!(me["data"]["developments_enabled"], expected);
        // Without a name: refused by the route, when there is one.
        let sent = call(&router, &session, "POST", "/api/developments", json!({})).await;
        assert_eq!(sent.0, if expected { 422 } else { 404 }, "{}", sent.1);
        let (status, _) = get_as(&router, &session, "/api/properties").await;
        assert_eq!(status, if properties { 200 } else { 404 });
    }
}

#[sqlx::test(migrations = false)]
async fn the_units_exist_only_with_their_switch_and_the_two_before_it(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    for (properties_enabled, developments_enabled, development_units_enabled) in [
        (true, true, true),
        (true, true, false),
        (true, false, true),
        (false, true, true),
    ] {
        let config = AuthConfig {
            properties_enabled,
            developments_enabled,
            development_units_enabled,
            ..auth_config()
        };
        let router = configured(&pool, config);
        let session = ana.sign_in(&router).await;
        let (_, me) = get_as(&router, &session, "/api/me").await;
        let expected = properties_enabled && developments_enabled && development_units_enabled;
        assert_eq!(me["data"]["development_units_enabled"], expected);
        let path = "/api/developments/reservation-notices";
        let (status, _) = get_as(&router, &session, path).await;
        // Without its route, the address is the one of a development, whose id is not one.
        assert_eq!(status, if expected { 200 } else { 404 });
        let units = format!("/api/developments/{}/units", Uuid::now_v7());
        let (_, body) = call(&router, &session, "POST", &units, json!({})).await;
        assert_eq!(
            body["error"]["code"] == "validation_error",
            expected,
            "{body}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_months_exist_only_with_their_switch_and_the_one_of_the_properties(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    for (properties, months) in [(true, true), (true, false), (false, true), (false, false)] {
        let router = switched(&pool, properties, true, months);
        let session = ana.sign_in(&router).await;
        let (_, me) = get_as(&router, &session, "/api/me").await;
        let expected = properties && months;
        assert_eq!(me["data"]["rental_months_enabled"], expected);
        // An invalid month: refused by the route, when there is one.
        let uri = "/api/properties/rental-months?due_month=2027-13";
        let (status, refused) = get_as(&router, &session, uri).await;
        assert_eq!(status, if expected { 422 } else { 404 }, "{refused}");
        let (status, _) = get_as(&router, &session, "/api/properties").await;
        assert_eq!(status, if properties { 200 } else { 404 });
    }
}

#[sqlx::test(migrations = false)]
async fn the_texts_of_the_ad_exist_only_with_their_switch_and_the_one_of_the_properties(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let on = configured(&app, auth_config());
    let session = ana.sign_in(&on).await;
    let (_, created) = call(&on, &session, "POST", "/api/properties", body()).await;
    let property = created["data"]["id"].as_str().unwrap();
    let uri = format!("/api/properties/{property}/ad-texts");
    let (_, read) = get_as(&on, &session, &uri).await;
    let text =
        json!({ "version": 0, "source_hash": read["data"]["source_hash"], "text": "Inventado" });
    for (properties_enabled, ad_texts_enabled) in
        [(true, false), (false, true), (false, false), (true, true)]
    {
        let config = AuthConfig {
            properties_enabled,
            ad_texts_enabled,
            ..auth_config()
        };
        let router = configured(&app, config);
        let session = ana.sign_in(&router).await;
        let is_on = properties_enabled && ad_texts_enabled;
        let (_, me) = get_as(&router, &session, "/api/me").await;
        let shown = me["data"].get("ad_texts_enabled");
        assert_eq!(shown, is_on.then_some(&json!(true)));
        let expected = if is_on { 200 } else { 404 };
        let to = format!("{uri}/portal");
        let (status, answer) = call(&router, &session, "PUT", &to, text.clone()).await;
        assert_eq!(status, expected, "{answer}");
        assert_eq!(get_as(&router, &session, &uri).await.0, expected);
        // The last one is on, and the role of the application may remove it.
        let to = format!("{to}?version=1");
        let (status, answer) = call(&router, &session, "DELETE", &to, json!(null)).await;
        assert_eq!(status, expected, "{answer}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_migration_changes_no_row_that_existed(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    audit::migrate(&pool).await.unwrap();
    auth::migrate(&pool).await.unwrap();
    billing::migrate(&pool).await.unwrap();
    customers::migrate(&pool).await.unwrap();
    finance::migrate(&pool).await.unwrap();
    let router = turned_off(&pool);
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let contact = json!({ "name": "Cliente Inventado", "whatsapp": "62900000009" });
    let (status, answer) = call(&router, &session, "POST", "/api/contacts", contact).await;
    assert_eq!(status, 201, "{answer}");
    let before = assistant_locks::stored(&pool).await;

    ::properties::migrate(&pool).await.unwrap();

    let after = assistant_locks::stored(&pool).await;
    assert!(after.starts_with(&before));
    assert_ne!(after, before);
}

const MEMBERSHIP: &str =
    "SELECT pg_advisory_xact_lock(hashtextextended('customers.members:' || $1::text, 0))";

/// An agency with the key on: Bia and Caio are brokers.
struct Agency {
    pool: PgPool,
    workspace_id: Uuid,
    router: Router,
    of_ana: String,
    of_bia: String,
    of_caio: String,
    ana_id: Uuid,
    bia_id: Uuid,
    caio_id: Uuid,
}

impl Agency {
    async fn new(pool: &PgPool) -> Self {
        let config = AuthConfig {
            agency_properties_enabled: true,
            ..auth_config()
        };
        let router = configured(&app_role_pool(pool).await, config);
        let (workspace_id, [ana, bia, caio]) = customer_ownership::agency(pool).await;
        let ana_id = customer_ownership::member_of(pool, &ana).await;
        let bia_id = customer_ownership::member_of(pool, &bia).await;
        let caio_id = customer_ownership::member_of(pool, &caio).await;
        let mut conn = pool.acquire().await.unwrap();
        for member in [bia_id, caio_id] {
            set_role(&mut conn, member, "broker").await;
        }
        drop(conn);
        Self {
            pool: pool.clone(),
            workspace_id,
            of_ana: ana.sign_in(&router).await,
            of_bia: bia.sign_in(&router).await,
            of_caio: caio.sign_in(&router).await,
            ana_id,
            bia_id,
            caio_id,
            router,
        }
    }

    async fn register(&self, session: &str, belongs_to: &str) -> (u16, Value) {
        let body = of_side(belongs_to);
        call(&self.router, session, "POST", "/api/properties", body).await
    }

    async fn role(&self, member: Uuid, role: &str) -> (u16, Value) {
        let uri = format!("/api/members/{member}");
        let body = new_role(role);
        call(&self.router, &self.of_ana, "PATCH", &uri, body).await
    }

    /// Gives a role that captures nothing, as the change of role does. An agency accepts none of them today, so the
    /// route refuses it before it gets here.
    async fn stops_capturing(&self, member: Uuid, role: &str) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        ManagersOfAccount
            .hold_member(&mut tx, self.workspace_id, member, self.ana_id)
            .await?;
        set_role(&mut tx, member, role).await;
        let after = auth::current_actor(&mut tx, self.workspace_id, member).await?;
        ManagersOfAccount
            .check_role(&mut tx, &after.unwrap())
            .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn give(&self, session: &str, id: &str, version: i64, to: Uuid) -> (u16, Value) {
        let uri = format!("/api/properties/{id}/captor");
        let body = json!({ "version": version, "member_id": to });
        call(&self.router, session, "PUT", &uri, body).await
    }

    async fn count(&self, sql: &'static str) -> i64 {
        let count = sqlx::query_scalar(sql);
        count.fetch_one(&self.pool).await.unwrap()
    }

    async fn events(&self) -> i64 {
        self.count("SELECT count(*) FROM kernel.outbox").await
    }

    /// Changes the role of `member` in a transaction that ends only when `sent` waits for it.
    async fn while_the_role_changes(
        &self,
        member: Uuid,
        role: &str,
        sent: impl Future<Output = (u16, Value)>,
    ) -> (u16, Value) {
        let mut changing = self.pool.begin().await.unwrap();
        let alone = sqlx::query(MEMBERSHIP).bind(member);
        alone.execute(&mut *changing).await.unwrap();
        set_role(&mut changing, member, role).await;
        let (answer, ()) = tokio::join!(sent, async {
            deal_properties::wait_for(&self.pool, "%pg_advisory_xact_lock_shared%", 1).await;
            changing.commit().await.unwrap();
        });
        answer
    }
}

fn of_side(belongs_to: &str) -> Value {
    let mut property = body();
    property["belongs_to"] = json!(belongs_to);
    property
}

fn id_in(answer: &(u16, Value)) -> String {
    assert!((200..300).contains(&answer.0), "{}", answer.1);
    answer.1["data"]["id"].as_str().unwrap().to_owned()
}

#[sqlx::test(migrations = false)]
async fn who_registers_in_an_agency_captures_the_property(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    for (session, belongs_to) in [
        (&agency.of_ana, "agency"),
        (&agency.of_ana, "captor"),
        (&agency.of_bia, "captor"),
    ] {
        let created = agency.register(session, belongs_to).await;
        assert_eq!(created.0, 201, "{}", created.1);
        let listing = &created.1["data"]["listing"];
        assert_eq!(listing["belongs_to"], belongs_to);
        assert_eq!(listing["is_captor"], true);
    }
    let property = of_side("agency");
    let send = async |session: &str| {
        let sent = call(
            &agency.router,
            session,
            "POST",
            "/api/properties",
            property.clone(),
        );
        sent.await
    };
    let first = id_in(&send(&agency.of_bia).await);
    assert_eq!(id_in(&send(&agency.of_bia).await), first);
    let before = agency.events().await;
    // The owner sees the property, and still is not told that the key is of somebody else.
    for session in [&agency.of_ana, &agency.of_caio] {
        let repeated = send(session).await;
        assert_eq!(repeated.0, 404, "{}", repeated.1);
    }
    let without_side = call(
        &agency.router,
        &agency.of_bia,
        "POST",
        "/api/properties",
        body(),
    );
    let without_side = without_side.await;
    assert_eq!(without_side.0, 422, "{}", without_side.1);
    assert_eq!(without_side.1["error"]["field"], "belongs_to");
    let mut conn = pool.acquire().await.unwrap();
    set_role(&mut conn, agency.caio_id, "assistant").await;
    drop(conn);
    let refused = agency.register(&agency.of_caio, "agency").await;
    assert_eq!(refused.0, 403, "{}", refused.1);
    assert_eq!(agency.events().await, before);
}

#[sqlx::test(migrations = false)]
async fn a_property_of_the_agency_goes_to_another_captor(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    let id = id_in(&agency.register(&agency.of_bia, "agency").await);
    let own = id_in(&agency.register(&agency.of_bia, "captor").await);
    let read = async |session: &str| {
        let uri = format!("/api/properties/{id}");
        get_as(&agency.router, session, &uri).await
    };
    let mut conn = pool.acquire().await.unwrap();
    let before = agency.events().await;
    for (session, property, version, to, expected, what) in [
        (&agency.of_bia, &id, 1, agency.caio_id, 403, "forbidden"),
        (&agency.of_ana, &own, 1, agency.caio_id, 403, "forbidden"),
        (&agency.of_ana, &id, 9, agency.caio_id, 409, "conflict"),
        (&agency.of_ana, &id, 1, Uuid::now_v7(), 422, "member_id"),
    ] {
        let refused = agency.give(session, property, version, to).await;
        let error = &refused.1["error"];
        let found = error["field"].as_str().or(error["code"].as_str());
        assert_eq!((refused.0, found), (expected, Some(what)), "{}", refused.1);
    }
    for role in ["assistant", "finance"] {
        set_role(&mut conn, agency.caio_id, role).await;
        let refused = agency.give(&agency.of_ana, &id, 1, agency.caio_id).await;
        assert_eq!(refused.0, 422, "{role} {}", refused.1);
    }
    set_role(&mut conn, agency.caio_id, "broker").await;
    let given = agency.give(&agency.of_ana, &id, 1, agency.caio_id);
    let meanwhile = agency.while_the_role_changes(agency.caio_id, "assistant", given);
    let meanwhile = meanwhile.await;
    assert_eq!(meanwhile.0, 422, "{}", meanwhile.1);
    assert_eq!(agency.events().await, before);

    set_role(&mut conn, agency.caio_id, "broker").await;
    for version in [1, 2] {
        let given = agency.give(&agency.of_ana, &id, version, agency.caio_id);
        let given = given.await;
        assert_eq!(given.0, 200, "{}", given.1);
        assert_eq!(given.1["data"]["version"], 2);
    }
    assert_eq!(agency.events().await, before + 1);
    assert_eq!(read(&agency.of_bia).await.0, 404);
    let (status, seen) = read(&agency.of_caio).await;
    assert_eq!(status, 200, "{seen}");
    assert_eq!(seen["data"]["listing"]["is_captor"], true);
    let uri = format!("/api/properties/{id}/history");
    let (_, history) = get_as(&agency.router, &agency.of_ana, &uri).await;
    let last = &history["data"][0];
    let changed = (&last["kind"], &last["sections"]);
    assert_eq!(changed, (&json!("updated"), &json!(["captor"])));
    let audited: String = sqlx::query_scalar(
        "SELECT payload::text FROM kernel.outbox WHERE payload->>'action' = 'updated' \
         AND payload->>'entity_id' = $1 AND payload::text LIKE '%captor_member_id%'",
    )
    .bind(&id)
    .fetch_one(&pool)
    .await
    .unwrap();
    for member in [agency.bia_id, agency.caio_id] {
        assert!(audited.contains(&member.to_string()), "{audited}");
    }
}

#[sqlx::test(migrations = false)]
async fn who_still_captures_their_own_property_keeps_a_role_that_captures(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    let own = id_in(&agency.register(&agency.of_bia, "captor").await);
    id_in(&agency.register(&agency.of_bia, "agency").await);
    for role in ["assistant", "finance"] {
        let unknown = agency.role(agency.bia_id, role).await;
        assert_eq!(unknown.0, 422, "{}", unknown.1);
        assert_eq!(unknown.1["error"]["field"], "role");
        let refused = agency.stops_capturing(agency.bia_id, role).await;
        let Err(UseCaseError::Refused(message)) = &refused else {
            panic!("{role} {refused:?}");
        };
        assert!(
            message.starts_with(
                "Esta pessoa ainda cuida de imóveis próprios nesta conta. Ela precisa"
            ),
            "{message}"
        );
        // Somebody else's do not count.
        let caio = agency.stops_capturing(agency.caio_id, role).await;
        assert!(caio.is_ok(), "{role} {caio:?}");
    }
    for role in ["admin", "broker"] {
        assert_eq!(agency.role(agency.bia_id, role).await.0, 200);
    }
    let uri = format!("/api/properties/{own}?version=1");
    let removed = call(&agency.router, &agency.of_bia, "DELETE", &uri, Value::Null).await;
    assert_eq!(removed.0, 204, "{}", removed.1);
    // The one of the agency only stays without somebody who captures it.
    let changed = agency.stops_capturing(agency.bia_id, "assistant").await;
    assert!(changed.is_ok(), "{changed:?}");
}

#[sqlx::test(migrations = false)]
async fn a_registration_and_a_change_of_role_see_each_other(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    let registering = agency.register(&agency.of_caio, "captor");
    let late = agency.while_the_role_changes(agency.caio_id, "assistant", registering);
    let late = late.await;
    assert_eq!(late.0, 409, "{}", late.1);
    assert_eq!(late.1["error"]["code"], "refused");
    let properties = "SELECT count(*) FROM properties.properties";
    assert_eq!(agency.count(properties).await, 0);

    let mut held = pool.begin().await.unwrap();
    let stop = sqlx::query("LOCK TABLE kernel.outbox IN SHARE MODE");
    stop.execute(&mut *held).await.unwrap();
    let (created, changed, ()) = tokio::join!(
        agency.register(&agency.of_bia, "captor"),
        async {
            deal_properties::wait_for(&pool, "%INSERT INTO kernel.outbox%", 1).await;
            agency.stops_capturing(agency.bia_id, "assistant").await
        },
        async {
            deal_properties::wait_for(&pool, "%pg_advisory_xact_lock(%", 1).await;
            held.commit().await.unwrap();
        }
    );
    assert_eq!(created.0, 201, "{}", created.1);
    let refused = matches!(changed, Err(UseCaseError::Refused(_)));
    assert!(refused, "{changed:?}");
    let broker = "SELECT count(*) FROM auth.members WHERE role = 'broker'";
    assert_eq!(agency.count(broker).await, 1);
}

/// A property that is back belongs to who captures: either the change is refused, or it stays removed.
#[sqlx::test(migrations = false)]
async fn a_restoration_and_a_change_of_role_see_each_other(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    let own = id_in(&agency.register(&agency.of_bia, "captor").await);
    let removal = format!("/api/properties/{own}?version=1");
    let removed = call(
        &agency.router,
        &agency.of_bia,
        "DELETE",
        &removal,
        Value::Null,
    );
    let removed = removed.await;
    assert_eq!(removed.0, 204, "{}", removed.1);
    let restore = async || {
        let uri = format!("/api/properties/{own}/restoration");
        call(&agency.router, &agency.of_bia, "POST", &uri, Value::Null).await
    };
    let still_removed = "SELECT count(*) FROM properties.properties WHERE deleted_at IS NOT NULL";

    let before = agency.events().await;
    let late = agency.while_the_role_changes(agency.bia_id, "assistant", restore());
    let late = late.await;
    assert_eq!(late.0, 409, "{}", late.1);
    assert_eq!(late.1["error"]["code"], "refused");
    assert_eq!(agency.count(still_removed).await, 1);
    assert_eq!(agency.events().await, before);

    let mut conn = pool.acquire().await.unwrap();
    set_role(&mut conn, agency.bia_id, "broker").await;
    drop(conn);
    let mut held = pool.begin().await.unwrap();
    let stop = sqlx::query("LOCK TABLE kernel.outbox IN SHARE MODE");
    stop.execute(&mut *held).await.unwrap();
    let (restored, changed, ()) = tokio::join!(
        restore(),
        async {
            deal_properties::wait_for(&pool, "%INSERT INTO kernel.outbox%", 1).await;
            agency.stops_capturing(agency.bia_id, "assistant").await
        },
        async {
            deal_properties::wait_for(&pool, "%pg_advisory_xact_lock(%", 1).await;
            held.commit().await.unwrap();
        }
    );
    assert_eq!(restored.0, 200, "{}", restored.1);
    let refused = matches!(changed, Err(UseCaseError::Refused(_)));
    assert!(refused, "{changed:?}");
    assert_eq!(agency.count(still_removed).await, 0);
}

/// The side of a broker is never accepted for who captures nothing any more, or left.
#[sqlx::test(migrations = false)]
async fn an_acceptance_and_a_change_of_role_see_each_other(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    let id = id_in(&agency.register(&agency.of_bia, "agency").await);
    let asked = format!("/api/properties/{id}/side-requests");
    let body = json!({ "belongs_to": "captor" });
    let request = call(&agency.router, &agency.of_bia, "POST", &asked, body).await;
    let request = format!("{asked}/{}/accept", id_in(&request));
    let accept = async || {
        let sent = call(
            &agency.router,
            &agency.of_ana,
            "POST",
            &request,
            Value::Null,
        );
        sent.await
    };
    let own = "SELECT count(*) FROM properties.properties WHERE belongs_to = 'captor'";

    let before = agency.events().await;
    let late = agency.while_the_role_changes(agency.bia_id, "assistant", accept());
    let late = late.await;
    assert_eq!(late.0, 409, "{}", late.1);
    assert_eq!(late.1["error"]["code"], "refused");
    assert_eq!(agency.count(own).await, 0);

    let mut conn = pool.acquire().await.unwrap();
    set_role(&mut conn, agency.bia_id, "broker").await;
    let mut leaving = pool.begin().await.unwrap();
    let alone = sqlx::query(MEMBERSHIP).bind(agency.bia_id);
    alone.execute(&mut *leaving).await.unwrap();
    let left = "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, \
                ended_by_member_id, left_at) VALUES ($1, $2, $1, $1, $1, now())";
    let left = sqlx::query(left)
        .bind(agency.bia_id)
        .bind(agency.workspace_id);
    left.execute(&mut *leaving).await.unwrap();
    let (late, ()) = tokio::join!(accept(), async {
        deal_properties::wait_for(&pool, "%pg_advisory_xact_lock_shared%", 1).await;
        leaving.commit().await.unwrap();
    });
    assert_eq!(late.0, 409, "{}", late.1);
    assert_eq!(agency.count(own).await, 0);
    assert_eq!(agency.events().await, before);
    let back = sqlx::query("DELETE FROM customers.departures");
    back.execute(&pool).await.unwrap();

    let mut held = pool.begin().await.unwrap();
    let stop = sqlx::query("LOCK TABLE kernel.outbox IN SHARE MODE");
    stop.execute(&mut *held).await.unwrap();
    let (accepted, changed, ()) = tokio::join!(
        accept(),
        async {
            deal_properties::wait_for(&pool, "%INSERT INTO kernel.outbox%", 1).await;
            agency.stops_capturing(agency.bia_id, "assistant").await
        },
        async {
            deal_properties::wait_for(&pool, "%pg_advisory_xact_lock(%", 1).await;
            held.commit().await.unwrap();
        }
    );
    assert_eq!(accepted.0, 200, "{}", accepted.1);
    let refused = matches!(changed, Err(UseCaseError::Refused(_)));
    assert!(refused, "{changed:?}");
    assert_eq!(agency.count(own).await, 1);
}

#[sqlx::test(migrations = false)]
async fn of_two_admins_who_change_each_other_only_the_first_does(pool: PgPool) {
    let agency = Agency::new(&pool).await;
    let mut conn = pool.acquire().await.unwrap();
    for member in [agency.bia_id, agency.caio_id] {
        set_role(&mut conn, member, "admin").await;
    }
    drop(conn);
    let before = agency.events().await;
    let mut held = pool.begin().await.unwrap();
    for member in [agency.bia_id, agency.caio_id] {
        let alone = sqlx::query(MEMBERSHIP).bind(member);
        alone.execute(&mut *held).await.unwrap();
    }
    let demote = |session: &str, member: Uuid| {
        let uri = format!("/api/members/{member}");
        let body = new_role("broker");
        deal_properties::spawn(&agency.router, session, "PATCH", uri, body)
    };
    let first = demote(&agency.of_bia, agency.caio_id);
    customer_ownership::wait_for_locks(&pool, 1).await;
    let second = demote(&agency.of_caio, agency.bia_id);
    customer_ownership::wait_for_locks(&pool, 2).await;
    held.commit().await.unwrap();
    let first = first.await.unwrap();
    assert_eq!(first.0, 200, "{}", first.1);
    let second = second.await.unwrap();
    assert_eq!(second.0, 409, "{}", second.1);
    let roles: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, role FROM auth.members")
        .fetch_all(&pool)
        .await
        .unwrap();
    for (member, role) in [
        (agency.ana_id, "owner"),
        (agency.bia_id, "admin"),
        (agency.caio_id, "broker"),
    ] {
        assert!(roles.contains(&(member, role.into())), "{roles:?}");
    }
    assert_eq!(agency.events().await, before + 1);
}
