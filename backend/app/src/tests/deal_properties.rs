use super::property_owners::{contact, property, set_owners, shown_to_go, takes_the_role};
use super::*;

const BEFORE_THE_LINK: i64 = 20261225120000;

pub(super) async fn deal(router: &Router, session: &str, body: Value) -> (u16, Value) {
    call(router, session, "POST", "/api/deals", body).await
}

pub(super) async fn change(router: &Router, session: &str, uri: &str, body: Value) -> (u16, Value) {
    call(router, session, "PATCH", uri, body).await
}

pub(super) async fn read(router: &Router, session: &str, uri: &str) -> Value {
    let (status, answer) = get_as(router, session, uri).await;
    assert_eq!(status, 200, "{uri}: {answer}");
    answer
}

pub(super) fn close(deal: &str, version: i64) -> (&'static str, String, Value) {
    let body = json!({
        "version": version, "property_title": "Apartamento de 3 quartos, Setor Bueno",
        "sale_value_cents": 34_000_000, "fee": { "amount_cents": 910_000 },
        "closed_on": "2026-12-20",
    });
    ("POST", format!("{deal}/close"), body)
}

pub(super) fn buyer() -> Value {
    json!({
        "name": "Cliente Inventado", "whatsapp": "62900000009", "rg": "1234567",
        "document": { "type": "cpf", "value": "39053344705" },
        "zip_code": "74000000", "street": "Rua das Flores", "number": "10",
        "district": "Centro", "city": "Goiânia", "state": "GO",
    })
}

#[sqlx::test(migrations = false)]
async fn from_the_registration_of_a_flat_to_its_sale(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let seller = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
    let seller = contact(&router, &session, seller).await;
    let buyer = contact(&router, &session, buyer()).await;
    let flat = json!({ "bedrooms": 3, "sale_price_cents": 35_000_000 });
    let flat = property(&router, &session, flat).await;
    let set = set_owners(&router, &session, &flat, (1, &[&seller])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let found = "/api/properties?category=apartment&bedrooms_from=3";
    let found = read(&router, &session, found).await;
    assert_eq!(found["data"][0]["id"], *flat);

    let card = json!({ "contact_id": buyer, "property_id": flat });
    let (status, created) = deal(&router, &session, card).await;
    assert_eq!(status, 201, "{created}");
    let uri = format!("/api/deals/{}", created["data"]["id"].as_str().unwrap());
    let copied = read(&router, &session, &uri).await["data"].clone();
    let link =
        json!({ "id": flat, "code": "IM-0001", "is_removed": false, "lacks_owner_in_deal": true });
    assert_eq!(copied["linked_property"], link);
    assert_eq!(
        copied["property_title"],
        "Apartamento de 3 quartos, Setor Bueno"
    );
    assert_eq!(copied["property_use"], "residential");
    assert_eq!(copied["property_type"], "Apartamento");
    assert_eq!(copied["value_cents"], 35_000_000);
    let parties = copied["parties"].as_array().unwrap();
    assert_eq!(
        (parties.len(), &parties[0]["contact_id"]),
        (1, &json!(buyer))
    );

    let of_flat = format!("/api/properties/{flat}");
    let mut edited = properties::body();
    edited["version"] = json!(2);
    edited["district"] = json!("Centro");
    edited["sale_price_cents"] = json!(1);
    let (status, answer) = change(&router, &session, &of_flat, edited).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(read(&router, &session, &uri).await["data"], copied);

    let (method, closing, body) = close(&uri, 1);
    let (status, answer) = call(&router, &session, method, &closing, body).await;
    assert_eq!(status, 200, "{answer}");
    let closed = read(&router, &session, &uri).await["data"].clone();
    assert_eq!(closed["linked_property"], link);
    let other = property(&router, &session, json!({})).await;
    for property_id in [json!(other), Value::Null] {
        let body = json!({ "version": 2, "property_id": property_id });
        let (status, answer) = change(&router, &session, &uri, body).await;
        assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    }

    let deals = format!("/api/deals?property_id={flat}");
    let shown = read(&router, &session, &deals).await;
    assert_eq!(shown["meta"]["total"], 1);
    assert_eq!(shown["counts"], json!({ "open": 0, "closed": 1 }));
    assert_eq!(shown["data"][0]["closed_on"], "2026-12-20");
    assert_eq!(shown["data"][0]["customer"]["contact_id"], *buyer);
    let of_flat_now = read(&router, &session, &of_flat).await["data"].clone();
    assert_eq!(
        (&of_flat_now["status"], &of_flat_now["version"]),
        (&json!("available"), &json!(3))
    );
    let sold = json!({ "version": 3, "status": "sold" });
    let status_of = format!("{of_flat}/status");
    let (status, answer) = call(&router, &session, "PUT", &status_of, sold).await;
    assert_eq!(status, 200, "{answer}");
    let reopening = format!("{uri}/reopen");
    let reopen = json!({ "version": 2, "stage_id": copied["stage_id"], "reason": "Desistiu" });
    let (status, answer) = call(&router, &session, "POST", &reopening, reopen).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        read(&router, &session, &of_flat).await["data"]["status"],
        "sold"
    );

    let removal = format!("{of_flat}?version=4");
    let removed = call(&router, &session, "DELETE", &removal, Value::Null).await;
    assert_eq!(removed.0, 204, "{}", removed.1);
    let after = read(&router, &session, &uri).await["data"].clone();
    assert_eq!(after["linked_property"]["is_removed"], true);
    assert_eq!(after["property_title"], copied["property_title"]);
    assert_eq!(after["value_cents"], 34_000_000);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_deal_links_only_a_property_of_its_own_account_that_the_person_may_see(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (ana, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let session = ana.sign_in(&router).await;
    let mine = property(&router, &session, json!({})).await;
    let card = json!({ "name": "Ana Cliente", "whatsapp": "62900000009" });
    let with = |property_id: &str| {
        let mut card = card.clone();
        card["property_id"] = json!(property_id);
        card
    };
    let (status, linked) = deal(&router, &session, with(&mine)).await;
    assert_eq!(status, 201, "{linked}");
    let linked = format!("/api/deals/{}", linked["data"]["id"].as_str().unwrap());

    let other = bia.sign_in(&router).await;
    let (_, typed) = deal(&router, &other, card.clone()).await;
    let typed = format!("/api/deals/{}", typed["data"]["id"].as_str().unwrap());
    let unknown = Uuid::now_v7().to_string();
    let missing = deal(&router, &other, with(&unknown)).await;
    assert_eq!(missing.0, 422);
    assert_eq!(missing.1["error"]["field"], "property_id");
    assert_eq!(deal(&router, &other, with(&mine)).await, missing);
    let crossed = json!({ "version": 1, "property_id": mine });
    assert_eq!(change(&router, &other, &typed, crossed).await, missing);
    let deals = format!("/api/deals?property_id={mine}");
    assert_eq!(read(&router, &other, &deals).await["meta"]["total"], 0);
    assert_eq!(read(&router, &session, &deals).await["meta"]["total"], 1);
    let rent = json!({ "purpose": "rent", "sale_price_cents": null });
    let rent = property(&router, &session, rent).await;
    let (status, refused) = deal(&router, &session, with(&rent)).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("property_id"))
    );

    let session = bia.sign_in(&router).await;
    for role in ["admin", "broker", "assistant"] {
        takes_the_role(&pool, &bia, &ana, role).await;
        let (status, answer) = deal(&router, &session, with(&mine)).await;
        assert_eq!(status, 201, "{role}: {answer}");
        let seen = read(&router, &session, &linked).await;
        assert_eq!(seen["data"]["linked_property"]["id"], *mine, "{role}");
    }
    takes_the_role(&pool, &bia, &ana, "finance").await;
    assert_eq!(deal(&router, &session, with(&mine)).await.0, 403);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn turned_off_or_in_an_agency_a_deal_has_no_registered_property(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let on = router(pool.clone());
    let ana = Person::insert(
        &pool,
        "dani@example.com",
        "+5562900000004",
        "52998224725",
        "owner",
    )
    .await;
    let (_, [owner, _, _]) = customer_ownership::agency(&pool).await;
    let session = ana.sign_in(&on).await;
    let mine = property(&on, &session, json!({})).await;
    let card = json!({ "name": "Ana Cliente", "whatsapp": "62900000009", "property_id": mine });
    let (_, linked) = deal(&on, &session, card.clone()).await;
    let linked = format!("/api/deals/{}", linked["data"]["id"].as_str().unwrap());

    let off = properties::turned_off(&pool);
    for (router, person) in [(&off, &ana), (&off, &owner), (&on, &owner)] {
        let session = person.sign_in(router).await;
        let mut card = card.clone();
        if person.user_id == owner.user_id {
            card["ownership"] = json!("agency");
        }
        let (status, refused) = deal(router, &session, card).await;
        assert_eq!(status, 422, "{refused}");
        assert_eq!(refused["error"]["field"], "property_id");
    }
    let session = ana.sign_in(&off).await;
    let seen = read(&off, &session, &linked).await["data"].clone();
    assert_eq!(seen["linked_property"], Value::Null);
    assert_eq!(seen["property_title"], "Apartamento, Setor Bueno");
    let body = json!({ "version": 1, "description": "Texto" });
    assert_eq!(change(&off, &session, &linked, body).await.0, 200);
    let session = ana.sign_in(&on).await;
    let seen = read(&on, &session, &linked).await["data"].clone();
    assert_eq!(seen["linked_property"]["id"], *mine);
}

/// What happens to a property while a deal is being linked to it.
#[derive(Clone, Copy, Debug)]
enum Change {
    Edited,
    Removed,
    Anonymized,
}

pub(super) type Call = tokio::task::JoinHandle<(u16, Value)>;

pub(super) fn spawn(
    router: &Router,
    session: &str,
    method: &'static str,
    uri: String,
    body: Value,
) -> Call {
    let (router, session) = (router.clone(), session.to_string());
    tokio::spawn(async move { call(&router, &session, method, &uri, body).await })
}

/// Until this many queries like this one wait for a lock.
pub(super) async fn wait_for(pool: &PgPool, query: &str, expected: i64) {
    let waiting = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
                   AND wait_event_type = 'Lock' AND query LIKE $1";
    for _ in 0..100 {
        let count: i64 = sqlx::query_scalar(waiting)
            .bind(query)
            .fetch_one(pool)
            .await
            .unwrap();
        if count == expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("nobody waits for {query}");
}

#[sqlx::test(migrations = false)]
async fn a_link_and_a_change_of_its_property_wait_for_each_other(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for (round, (what, link_is_first)) in [Change::Edited, Change::Removed, Change::Anonymized]
        .into_iter()
        .flat_map(|what| [(what, false), (what, true)])
        .enumerate()
    {
        let case = format!("{what:?}, link first: {link_is_first}");
        let owner = json!({ "name": "Rui Inventado", "whatsapp": format!("6290000001{round}") });
        let owner = contact(&router, &session, owner).await;
        let flat = property(&router, &session, json!({})).await;
        let set = set_owners(&router, &session, &flat, (1, &[&owner])).await;
        assert_eq!(set.0, 200, "{case} {}", set.1);
        let card = json!({ "name": "Ana Cliente", "whatsapp": format!("6290000002{round}") });
        let (_, created) = deal(&router, &session, card).await;
        let uri = format!("/api/deals/{}", created["data"]["id"].as_str().unwrap());

        let linking = || {
            let body = json!({ "version": 1, "property_id": flat });
            spawn(&router, &session, "PATCH", uri.clone(), body)
        };
        let of_flat = format!("/api/properties/{flat}");
        let shown = shown_to_go(&router, &session, &owner, "Rui Inventado").await;
        let changing = || match what {
            Change::Edited => {
                let mut body = properties::body();
                body["version"] = json!(2);
                body["district"] = json!("Centro");
                spawn(&router, &session, "PATCH", of_flat.clone(), body)
            }
            Change::Removed => {
                let uri = format!("{of_flat}?version=2");
                spawn(&router, &session, "DELETE", uri, Value::Null)
            }
            Change::Anonymized => {
                let uri = format!("/api/contacts/{owner}/anonymize");
                spawn(&router, &session, "POST", uri, shown.clone())
            }
        };
        // Every write ends in the outbox: the first one stops there, still holding the property.
        let mut outbox = pool.begin().await.unwrap();
        sqlx::query("LOCK TABLE kernel.outbox IN EXCLUSIVE MODE")
            .execute(&mut *outbox)
            .await
            .unwrap();
        let first = if link_is_first { linking() } else { changing() };
        wait_for(&pool, "%INSERT INTO kernel.outbox%", 1).await;
        let second = if link_is_first { changing() } else { linking() };
        wait_for(&pool, "%properties.properties%", 1).await;
        outbox.commit().await.unwrap();
        let (first, second) = (first.await.unwrap(), second.await.unwrap());

        let (link, changed) = if link_is_first {
            (first, second)
        } else {
            (second, first)
        };
        assert!([200, 204].contains(&changed.0), "{case} {changed:?}");
        let seen = read(&router, &session, &uri).await["data"].clone();
        if link_is_first {
            assert_eq!(link.0, 200, "{case} {link:?}");
            let is_removed = matches!(what, Change::Removed);
            assert_eq!(seen["linked_property"]["id"], *flat, "{case}");
            assert_eq!(seen["linked_property"]["is_removed"], is_removed, "{case}");
            assert_eq!(seen["property_title"], "Apartamento, Setor Bueno", "{case}");
        } else {
            let code = &link.1["error"]["code"];
            assert_eq!((link.0, code), (409, &json!("conflict")), "{case}");
            assert_eq!(seen["linked_property"], Value::Null, "{case}");
            let untouched = (&seen["version"], &seen["property_title"]);
            assert_eq!(untouched, (&json!(1), &Value::Null), "{case}");
        }

        let version = seen["version"].clone();
        let body = json!({ "version": version, "property_id": null });
        let unlinked = change(&router, &session, &uri, body).await;
        assert_eq!(unlinked.0, 200, "{case} {}", unlinked.1);
        let version = read(&router, &session, &uri).await["data"]["version"].clone();
        let body = json!({ "version": version, "property_id": flat });
        let again = change(&router, &session, &uri, body).await;
        let expected = if matches!(what, Change::Edited) {
            200
        } else {
            422
        };
        assert_eq!(again.0, expected, "{case} {}", again.1);
    }
    app.close().await;
}

/// The rows of the deal come back and the property does not: a deal has no foreign key to it.
#[sqlx::test(migrations = false)]
async fn after_going_back_a_deal_opens_without_the_property_that_did_not_come(pool: PgPool) {
    let (current, before) = restore::empty_database(&pool).await;
    migrate(&before).await.unwrap();
    let ana = Person::ana(&before).await;
    let session = ana.sign_in(&router(before.clone())).await;
    let flat = property(&router(before.clone()), &session, json!({})).await;
    let card = json!({ "name": "Ana Cliente", "whatsapp": "62900000009", "property_id": flat });
    let (status, created) = deal(&router(before.clone()), &session, card).await;
    assert_eq!(status, 201, "{created}");
    let uri = format!("/api/deals/{}", created["data"]["id"].as_str().unwrap());
    before.close().await;

    let restored = format!("restored_{}", Uuid::now_v7().simple());
    restore::run(
        &pool,
        &format!("CREATE DATABASE {restored} TEMPLATE {current}"),
    )
    .await;
    let options = (*pool.connect_options()).clone().database(&restored);
    let after = PgPoolOptions::new().connect_with(options).await.unwrap();
    let gone = "DELETE FROM properties.price_changes; DELETE FROM properties.history; \
                DELETE FROM properties.owners; DELETE FROM properties.properties;";
    restore::run(&after, gone).await;
    restore::run(&after, &restore::KEEP.replace("imobflix_before", &current)).await;

    let back = router(after.clone());
    let session = ana.sign_in(&back).await;
    let seen = read(&back, &session, &uri).await["data"].clone();
    assert_eq!(seen["linked_property"], Value::Null);
    assert_eq!(seen["property_title"], "Apartamento, Setor Bueno");
    let deals = read(&back, &session, "/api/deals").await;
    assert_eq!(deals["meta"]["total"], 1);
    let deals = read(&back, &session, &format!("/api/deals?property_id={flat}")).await;
    assert_eq!(deals["meta"]["total"], 1);
    let edited = json!({ "version": 1, "description": "Texto", "property_id": flat });
    let edited = change(&back, &session, &uri, edited).await;
    assert_eq!(edited.0, 200, "{}", edited.1);
    let other = property(&back, &session, json!({ "district": "Centro" })).await;
    let relinked = json!({ "version": 2, "property_id": other });
    let relinked = change(&back, &session, &uri, relinked).await;
    assert_eq!(relinked.0, 200, "{}", relinked.1);
    let seen = read(&back, &session, &uri).await["data"].clone();
    assert_eq!(seen["linked_property"]["id"], *other);
    after.close().await;
    restore::run(&pool, &format!("DROP DATABASE {restored} WITH (FORCE)")).await;
    restore::run(&pool, &format!("DROP DATABASE {current} WITH (FORCE)")).await;
}

#[sqlx::test(migrations = false)]
async fn the_link_starts_empty_and_changes_no_customer_or_deal_that_existed(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    audit::migrate(&pool).await.unwrap();
    auth::migrate(&pool).await.unwrap();
    billing::migrate(&pool).await.unwrap();
    let mut customers = sqlx::migrate!("../crates/customers/migrations");
    customers.create_schema("customers");
    customers.dangerous_set_table_name("customers._sqlx_migrations");
    customers.run_to(BEFORE_THE_LINK, &pool).await.unwrap();
    finance::migrate(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("restore/backup.sql"))
        .execute(&pool)
        .await
        .unwrap();
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables \
         WHERE schemaname = 'customers' AND tablename NOT LIKE '\\_%' ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let rows = async || {
        let mut rows: Vec<String> = Vec::new();
        for table in &tables {
            // Each stage is written again once, with the simple one.
            let place = match table.as_str() {
                "customers.stages" => "",
                _ => "ctid, xmin, ",
            };
            let sql = format!(
                "SELECT concat('{table} ', {place}to_jsonb(t) - '{{property_id,development_id,floor_plan_id,action_id,action_hash,action_content_hash,action_user_id,simple_stage,simple_stage_since,lost_on,is_broker_site,is_visit,note,result_id,unit_id,funnel}}'::text[]) FROM {table} t ORDER BY 1"
            );
            let of_table = sqlx::query_scalar(sqlx::AssertSqlSafe(sql));
            rows.extend(of_table.fetch_all(&pool).await.unwrap());
        }
        rows
    };
    let before = rows().await;
    let deals = before
        .iter()
        .filter(|row| row.starts_with("customers.deals "))
        .count();
    assert!(deals > 3, "{deals}");

    ::customers::migrate(&pool).await.unwrap();

    assert_eq!(rows().await, before);
    let linked: i64 = sqlx::query_scalar("SELECT count(property_id) FROM customers.deals")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(linked, 0);
}

/// The person of the deal and the owner of its property wait in one line, by id: with the first of
/// them taken, the closing holds nobody after it. Either order of two queries fails in one of the cases.
#[sqlx::test(migrations = false)]
async fn a_closing_holds_who_is_in_the_deal_and_the_owner_in_one_line(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for owner_is_first in [true, false] {
        let case = format!("owner first: {owner_is_first}");
        let mut in_the_deal = buyer();
        if owner_is_first {
            in_the_deal["document"]["value"] = json!("52998224725");
        }
        let owner = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
        let people = if owner_is_first {
            [owner, in_the_deal]
        } else {
            [in_the_deal, owner]
        };
        let mut ids = Vec::new();
        for person in people {
            ids.push(contact(&router, &session, person).await);
        }
        let uuid = |id: &String| id.parse::<Uuid>().unwrap();
        let (first, last) = (uuid(&ids[0]), uuid(&ids[1]));
        assert!(first < last, "{case}");
        let (owner, party) = if owner_is_first {
            (&ids[0], &ids[1])
        } else {
            (&ids[1], &ids[0])
        };
        let flat = property(&router, &session, json!({ "sale_price_cents": 35_000_000 })).await;
        let set = set_owners(&router, &session, &flat, (1, &[owner])).await;
        assert_eq!(set.0, 200, "{case} {}", set.1);
        let card = json!({ "contact_id": party, "property_id": flat });
        let (status, created) = deal(&router, &session, card).await;
        assert_eq!(status, 201, "{case} {created}");
        let uri = format!("/api/deals/{}", created["data"]["id"].as_str().unwrap());

        let mut other = pool.begin().await.unwrap();
        sqlx::query("SELECT FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(first)
            .execute(&mut *other)
            .await
            .unwrap();
        let (method, closing, body) = close(&uri, 1);
        let closing = spawn(&router, &session, method, closing, body);
        wait_for(&pool, "%customers.contacts%", 1).await;
        let is_free = sqlx::query("SELECT FROM customers.contacts WHERE id = $1 FOR UPDATE NOWAIT")
            .bind(last)
            .execute(&pool)
            .await;
        assert!(is_free.is_ok(), "{case} {is_free:?}");
        other.commit().await.unwrap();
        let (status, answer) = closing.await.unwrap();
        assert_eq!(status, 200, "{case} {answer}");
    }
    app.close().await;
}
