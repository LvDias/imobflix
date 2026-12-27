//! Who looks for a property like this one, with the customers and the properties of the real modules.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use super::agency_property_people::Team;
use super::customer_ownership::erasure_requests::property_of;
use super::customer_ownership::register;
use super::properties::configured;
use super::*;

async fn set(pool: &PgPool, property: Uuid, changes: &str) {
    let sql = format!("UPDATE properties.properties SET {changes} WHERE id = $1");
    let changed = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(property);
    assert_eq!(changed.execute(pool).await.unwrap().rows_affected(), 1);
}

/// The fields of a search, with the two lists that it always has.
fn search(mut fields: Value) -> Value {
    for list in ["districts", "categories"] {
        if fields[list].is_null() {
            fields[list] = json!([]);
        }
    }
    fields
}

async fn look_for(router: &Router, session: &str, contact: Uuid, fields: Value) {
    let uri = format!("/api/contacts/{contact}/property-search");
    let (_, stored) = get_as(router, session, &uri).await;
    let body = json!({ "search": search(fields), "version": stored["data"]["version"] });
    let (status, answer) = call(router, session, "PUT", &uri, body).await;
    assert_eq!(status, 204, "{answer}");
}

fn ids(list: &Value, field: &str) -> BTreeSet<String> {
    let rows = list["data"].as_array().unwrap().iter();
    rows.map(|row| row[field].as_str().unwrap().to_owned())
        .collect()
}

async fn list(router: &Router, session: &str, uri: &str) -> Value {
    let (status, answer) = get_as(router, session, &format!("{uri}?per_page=100")).await;
    assert_eq!(status, StatusCode::OK, "{uri} {answer}");
    answer
}

async fn properties_for(router: &Router, session: &str, contact: Uuid) -> Value {
    let uri = format!("/api/contacts/{contact}/matching-properties");
    list(router, session, &uri).await
}

async fn contacts_for(router: &Router, session: &str, property: Uuid) -> Value {
    let uri = format!("/api/properties/{property}/matching-contacts");
    list(router, session, &uri).await
}

#[test]
fn a_customer_looks_for_the_same_kinds_that_a_property_has() {
    let searched = customers::SearchedCategory::ALL
        .iter()
        .map(|one| one.as_str());
    let registered = ::properties::Category::ALL.iter().map(|one| one.as_str());
    assert_eq!(searched.collect::<Vec<_>>(), registered.collect::<Vec<_>>());
    for purpose in customers::SearchPurpose::ALL {
        assert!(::properties::Purpose::parse(purpose.as_str()).is_some());
    }
}

/// The two lists have the same rule, each in the SQL of its module.
#[sqlx::test(migrations = false)]
async fn the_two_lists_say_the_same_of_every_pair(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let mut offered = Vec::new();
    for changes in [
        "category = 'house', bedrooms = 3, sale_price_cents = 50000000, district = 'Setor Bueno'",
        "purpose = 'sale_and_rent', category = 'apartment', bedrooms = 2, sale_price_cents = 30000000, \
         rent_cents = 200000, district = 'Marista'",
        "purpose = 'rent', sale_price_cents = NULL, rent_cents = 300000, city = 'Anápolis'",
        "category = 'lot', sale_price_cents = NULL, district = 'Setor Bueno'",
    ] {
        let id = property_of(&pool, ana.workspace_id, &[]).await;
        set(&pool, id, changes).await;
        offered.push(id);
    }
    let foreign = property_of(&pool, Uuid::now_v7(), &[]).await;
    set(&pool, foreign, "bedrooms = 3").await;

    for (n, (fields, expected)) in [
        (
            json!({ "purpose": "sale", "state": "GO", "city": "goiania", "price_to_cents": 50_000_000 }),
            vec![0, 1],
        ),
        (
            json!({ "purpose": "rent", "price_from_cents": 200_000, "price_to_cents": 300_000 }),
            vec![1, 2],
        ),
        // The price of a sale is never compared with a rent.
        (
            json!({ "purpose": "rent", "price_from_cents": 30_000_000 }),
            vec![],
        ),
        (
            json!({ "purpose": "sale", "price_to_cents": 300_000 }),
            vec![],
        ),
        (json!({ "bedrooms_from": 2 }), vec![0, 1]),
        (
            json!({ "state": "GO", "city": "Goiânia", "districts": ["Centro", "SETOR  bueno"] }),
            vec![0, 3],
        ),
        (json!({ "categories": ["lot", "house"] }), vec![0, 2, 3]),
        (json!({ "state": "SP", "city": "Goiânia" }), vec![]),
        (json!({ "purpose": "sale" }), vec![]),
        (json!({}), vec![]),
    ]
    .into_iter()
    .enumerate()
    {
        let contact = register(&router, &session, &format!("Cliente {n}"), None).await;
        look_for(&router, &session, contact, fields.clone()).await;
        let found = properties_for(&router, &session, contact).await;
        let expected: BTreeSet<_> = expected.into_iter().map(|at: usize| offered[at]).collect();
        let as_text: BTreeSet<_> = expected.iter().map(Uuid::to_string).collect();
        assert_eq!(ids(&found, "id"), as_text, "{fields}");
        assert_eq!(found["meta"]["total"], as_text.len(), "{fields}");
        for property in &offered {
            let found = contacts_for(&router, &session, *property).await;
            assert_eq!(
                ids(&found, "contact_id").contains(&contact.to_string()),
                expected.contains(property),
                "{fields} {found}"
            );
        }
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_property_that_is_not_offered_is_in_no_list_and_counts_nobody(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let property = property_of(&pool, ana.workspace_id, &[]).await;
    let contact = register(&router, &session, "Eva Inventada", None).await;
    look_for(
        &router,
        &session,
        contact,
        json!({ "categories": ["house"] }),
    )
    .await;
    let shown = async || {
        let contacts = contacts_for(&router, &session, property).await;
        let properties = properties_for(&router, &session, contact).await;
        assert_eq!(
            contacts["data"].as_array().unwrap().len(),
            contacts["meta"]["total"].as_u64().unwrap() as usize
        );
        (
            contacts["is_available"] == true,
            contacts["meta"]["total"].as_u64().unwrap(),
            properties["meta"]["total"].as_u64().unwrap(),
        )
    };
    for (changes, expected) in [
        ("status = 'available'", (true, 1, 1)),
        ("status = 'reserved'", (false, 0, 0)),
        ("status = 'sold'", (false, 0, 0)),
        ("status = 'rented', purpose = 'rent'", (false, 0, 0)),
        (
            "status = 'off_market', title_is_manual = false",
            (false, 0, 0),
        ),
        ("anonymized_at = now()", (false, 0, 0)),
    ] {
        set(&pool, property, changes).await;
        assert_eq!(shown().await, expected, "{changes}");
    }
    let back = "anonymized_at = NULL, status = 'available'";
    set(&pool, property, back).await;
    assert_eq!(shown().await, (true, 1, 1));

    let uri = format!("/api/contacts/{contact}");
    let removed = call(&router, &session, "DELETE", &uri, Value::Null).await;
    assert!((200..300).contains(&removed.0), "{}", removed.1);
    let found = contacts_for(&router, &session, property).await;
    assert_eq!(found["meta"]["total"], 0);
    let gone = "deleted_at = now(), removed_by_member_id = id";
    set(&pool, property, gone).await;
    let uri = format!("/api/properties/{property}/matching-contacts");
    assert_eq!(get_as(&router, &session, &uri).await.0, 404);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_broker_of_an_agency_learns_of_no_customer_or_property_of_a_colleague(pool: PgPool) {
    let team = Team::new(&pool).await;
    let of_the_agency = team.property("agency", team.bia_id, &[]).await;
    let of_bia = team.property("captor", team.bia_id, &[]).await;
    let leaving = team.property("captor", team.bia_id, &[]).await;
    set(&pool, leaving, "leaving_since = now()").await;
    let mut contacts = Vec::new();
    for (session, name) in [
        (&team.of_bia, "Cliente da Bia"),
        (&team.of_caio, "Cliente do Caio"),
    ] {
        let contact = team.customer(session, name).await;
        let houses = json!({ "categories": ["house"] });
        look_for(&team.router, session, contact, houses).await;
        contacts.push(contact.to_string());
    }
    let [for_bia, for_caio] = [&contacts[0], &contacts[1]];

    for (session, seen) in [
        (&team.of_ana, vec![for_bia, for_caio]),
        (&team.of_bia, vec![for_bia]),
        (&team.of_caio, vec![for_caio]),
    ] {
        let found = contacts_for(&team.router, session, of_the_agency).await;
        let expected: BTreeSet<_> = seen.iter().map(|id| id.to_string()).collect();
        assert_eq!(ids(&found, "contact_id"), expected);
        assert_eq!(found["meta"]["total"], expected.len());
    }

    let own: Uuid = for_caio.parse().unwrap();
    let found = properties_for(&team.router, &team.of_caio, own).await;
    assert_eq!(
        ids(&found, "id"),
        BTreeSet::from([of_the_agency.to_string()])
    );
    assert_eq!(found["meta"]["total"], 1);
    for private in ["Rua das Flores", "Chave na portaria", "owner"] {
        assert!(!found.to_string().contains(private), "{private}");
    }
    let own: Uuid = for_bia.parse().unwrap();
    let found = properties_for(&team.router, &team.of_bia, own).await;
    let expected = [of_the_agency, of_bia].map(|id| id.to_string());
    assert_eq!(ids(&found, "id"), BTreeSet::from(expected));
    let waiting = contacts_for(&team.router, &team.of_ana, leaving).await;
    assert_eq!(
        (&waiting["is_available"], &waiting["meta"]["total"]),
        (&json!(false), &json!(0))
    );

    let empty = json!({ "search": search(json!({})), "version": 1 });
    for (method, uri) in [
        ("GET", format!("/api/properties/{of_bia}/matching-contacts")),
        ("GET", format!("/api/contacts/{for_bia}/property-search")),
        ("PUT", format!("/api/contacts/{for_bia}/property-search")),
        (
            "GET",
            format!("/api/contacts/{for_bia}/matching-properties"),
        ),
    ] {
        let absent = uri
            .replace(&of_bia.to_string(), &Uuid::now_v7().to_string())
            .replace(for_bia.as_str(), &Uuid::now_v7().to_string());
        let hidden = team.call(&team.of_caio, method, &uri, empty.clone()).await;
        let nothing = team
            .call(&team.of_caio, method, &absent, empty.clone())
            .await;
        assert_eq!(hidden.0, 404, "{method} {uri}");
        assert_eq!(hidden, nothing, "{method} {uri}");
    }
}

#[sqlx::test(migrations = false)]
async fn nothing_exists_while_it_is_off_or_without_properties_and_what_is_stored_is_exported(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let on = router(app.clone());
    let session = ana.sign_in(&on).await;
    let (_, me) = get_as(&on, &session, "/api/me").await;
    assert_eq!(me["data"]["property_match_enabled"], true);
    let property = property_of(&pool, ana.workspace_id, &[]).await;
    let contact = register(&on, &session, "Eva Inventada", None).await;
    look_for(&on, &session, contact, json!({ "bedrooms_from": 2 })).await;

    for config in [
        AuthConfig {
            property_match_enabled: false,
            ..auth_config()
        },
        AuthConfig {
            properties_enabled: false,
            ..auth_config()
        },
    ] {
        let off = configured(&app, config);
        let (_, me) = get_as(&off, &session, "/api/me").await;
        assert_eq!(me["data"].get("property_match_enabled"), None);
        for (method, uri) in [
            ("GET", format!("/api/contacts/{contact}/property-search")),
            ("PUT", format!("/api/contacts/{contact}/property-search")),
            (
                "GET",
                format!("/api/contacts/{contact}/matching-properties"),
            ),
            (
                "GET",
                format!("/api/properties/{property}/matching-contacts"),
            ),
        ] {
            let body = json!({ "search": search(json!({})), "version": 1 });
            let (status, _) = call(&off, &session, method, &uri, body).await;
            assert_eq!(status, 404, "{method} {uri}");
        }
        let exports = format!("/api/contacts/{contact}/exports");
        let (_, export) = call(&off, &session, "POST", &exports, json!({})).await;
        assert_eq!(
            export["data"]["property_search"]["bedrooms_from"], 2,
            "{export}"
        );
    }
    let stored: Vec<String> = sqlx::query_scalar(
        "SELECT payload::text FROM kernel.outbox WHERE payload::text LIKE '%property_search%'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(stored.len(), 1, "{stored:?}");
    assert!(stored[0].contains("bedrooms_from"));
    app.close().await;
}

/// 10,000 customers who look for something and 2,000 properties, in 100 cities.
#[sqlx::test(migrations = false)]
async fn each_list_answers_in_less_than_a_second_with_a_large_account(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let property = property_of(&pool, ana.workspace_id, &[]).await;
    set(&pool, property, "city = 'Cidade 7', bedrooms = 4").await;
    for (sql, rows) in [
        (
            "INSERT INTO properties.properties (id, workspace_id, action_id, code_number, \
             registered_by_member_id, purpose, category, status, title, title_is_manual, sale_price_cents, \
             bedrooms, guarantees, state, city, district, reference_points, version, created_at, updated_at) \
             SELECT gen_random_uuid(), $1, gen_random_uuid(), 100 + n, $1, 'sale', 'house', 'available', \
             'Casa ' || n, true, 100, 1 + n % 4, '{}', 'GO', 'Cidade ' || n % 100, 'Centro', '{}', 1, now(), \
             now() - make_interval(mins => n) FROM generate_series(1, 2000) n",
            2_000,
        ),
        (
            "INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, \
             first_contact_on, legal_basis, version, created_at, updated_at) \
             SELECT gen_random_uuid(), $1, 'person', 'Cliente ' || n, '', '{}', current_date, 'consent', 1, \
             now(), now() FROM generate_series(1, 10000) n",
            10_000,
        ),
        (
            "INSERT INTO customers.property_searches (workspace_id, contact_id, purpose, state, city, \
             districts, categories, bedrooms_from, price_to_cents, recorded_by_user_id, updated_at) \
             SELECT $1, id, 'sale', 'GO', 'Cidade ' || split_part(name, ' ', 2)::int % 100, '{Centro}', \
             '{house}', 1, 100, $1, now() FROM customers.contacts WHERE workspace_id = $1",
            10_000,
        ),
    ] {
        let filled = sqlx::query(sql).bind(ana.workspace_id).execute(&pool);
        assert_eq!(filled.await.unwrap().rows_affected(), rows);
    }
    sqlx::raw_sql(
        "ANALYZE properties.properties; ANALYZE customers.contacts; ANALYZE customers.property_searches",
    )
    .execute(&pool)
    .await
    .unwrap();
    let contact = "SELECT id FROM customers.contacts WHERE name = 'Cliente 7'";
    let contact: Uuid = sqlx::query_scalar(contact).fetch_one(&pool).await.unwrap();

    for (uri, total) in [
        (format!("/api/properties/{property}/matching-contacts"), 100),
        (format!("/api/contacts/{contact}/matching-properties"), 21),
    ] {
        let started = Instant::now();
        let found = list(&router, &session, &uri).await;
        let took = started.elapsed();
        assert_eq!(found["meta"]["total"], total, "{uri}");
        assert!(took < Duration::from_secs(1), "{uri} {took:?}");
    }
    let (_, first) = get_as(
        &router,
        &session,
        &format!("/api/contacts/{contact}/matching-properties?per_page=10"),
    )
    .await;
    assert_eq!(first["data"].as_array().unwrap().len(), 10);
    assert_eq!(first["data"][0]["id"], property.to_string());
    let (_, last) = get_as(
        &router,
        &session,
        &format!("/api/contacts/{contact}/matching-properties?per_page=10&page=4"),
    )
    .await;
    assert_eq!(last["data"], json!([]));
    app.close().await;
}
