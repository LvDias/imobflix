//! Who asks to erase a customer confirms what leaves of the properties with them.

use super::erasure_requests::{
    ask_to_erase, days_later, days_later_with, rental_ended, rental_of, send_form,
};
use super::*;
use crate::tests::agency_property_people::{Team, refused};
use crate::tests::property_authorizations::try_to_give;

const ASKED: [(&str, &[u8]); 2] = [
    ("reason", b"A pessoa pediu"),
    ("current_password", PASSWORD.as_bytes()),
];

/// The kind and the id of each item, as stored.
async fn confirmed(team: &Team, contact: Uuid) -> Vec<(String, Uuid)> {
    let rows = "SELECT kind, item_id FROM customers.confirmed_erasures \
                WHERE contact_id = $1 ORDER BY kind, item_id";
    let rows = sqlx::query_as(rows).bind(contact);
    rows.fetch_all(&team.pool).await.unwrap()
}

async fn asks(team: &Team, contact: Uuid, items: &[(&str, Uuid)]) -> (u16, Value) {
    let ids: Vec<(&str, String)> = items
        .iter()
        .map(|(name, id)| (*name, id.to_string()))
        .collect();
    let mut fields = ASKED.to_vec();
    fields.extend(ids.iter().map(|(name, id)| (*name, id.as_bytes())));
    let uri = format!("/api/contacts/{contact}/erasure-requests");
    send_form(&team.router, &team.of_ana, &uri, &fields).await
}

async fn confirm(team: &Team, session: &str, contact: Uuid, properties: &[Uuid]) -> (u16, Value) {
    let uri = format!("/api/contacts/{contact}/erasure-items");
    let body = json!({ "current_password": PASSWORD, "erased_property_ids": properties });
    team.call(session, "POST", &uri, body).await
}

#[sqlx::test(migrations = false)]
async fn a_request_opens_only_when_everything_that_leaves_was_shown(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(&team.of_bia, "Lia da Bia").await;
    let alone = team.property("agency", team.caio_id, &[rui]).await;
    let shared = team.property("agency", team.caio_id, &[rui, lia]).await;
    let of_another = team.property("agency", team.caio_id, &[lia]).await;
    let signer = [rui.to_string()];
    let signer = [signer[0].as_str()];
    let given = try_to_give(&team.router, &team.of_ana, &shared.to_string(), &signer).await;
    assert_eq!(given.0, 201, "{}", given.1);
    let given: Uuid = given.1["data"]["id"].as_str().unwrap().parse().unwrap();
    // A rental in force keeps the person, and one ended 5 years ago gives up its files.
    rental_of(&pool, team.agency, rui).await;
    rental_ended(&pool, Some(5)).await;
    let file = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO properties.rental_files (id, workspace_id, rental_id, kind, file_name, \
         storage_key, content_type, size_bytes, sent_by_member_id, created_at) \
         SELECT $1::uuid, workspace_id, id, 'contract', 'a.pdf', 'rental-files/' || $1::uuid || '.pdf', \
         'application/pdf', 1, $1::uuid, now() FROM properties.rentals",
    )
    .bind(file)
    .execute(&pool)
    .await
    .unwrap();

    let uri = format!("/api/contacts/{rui}/erasure-items");
    let (status, read) = get_as(&team.router, &team.of_ana, &uri).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    let read = &read["data"];
    let owned = read["properties"].as_array().unwrap().iter();
    let owned: Vec<_> = owned
        .map(|one| (&one["id"], &one["has_other_owners"]))
        .collect();
    assert_eq!(
        owned,
        [
            (&json!(alone), &json!(false)),
            (&json!(shared), &json!(true))
        ]
    );
    assert_eq!(
        read["erased_property_authorizations"][0]["ids"],
        json!([given])
    );
    assert_eq!(read["erased_rental_files"][0]["id"], json!(file));

    let property = ("erased_property_ids", alone);
    let authorization = ("erased_authorization_ids", given);
    let contract = ("erased_rental_file_ids", file);
    let invented = ("erased_property_ids", Uuid::now_v7());
    for items in [
        &[][..],
        &[property, authorization],
        &[property, contract],
        &[authorization, contract, invented],
        // The right id in the list of another kind.
        &[("erased_property_ids", given), property, contract],
    ] {
        refused(&asks(&team, rui, items).await, 409, "conflict");
        assert!(confirmed(&team, rui).await.is_empty());
    }
    let other = ("erased_property_ids", of_another);
    let whole = [property, authorization, contract, invented, other, property];
    let opened = asks(&team, rui, &whole).await;
    assert_eq!(opened.0, 201, "{}", opened.1);
    let expected = [
        ("authorization".to_owned(), given),
        ("property".to_owned(), alone),
        ("rental_file".to_owned(), file),
    ];
    assert_eq!(confirmed(&team, rui).await, expected);
}

#[sqlx::test(migrations = false)]
async fn what_leaves_is_confirmed_again_only_by_who_answers_an_open_request(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let first = team.property("agency", team.caio_id, &[rui]).await;
    let ana = &team.of_ana;

    refused(&confirm(&team, ana, rui, &[first]).await, 409, "refused");
    let item = [ASKED[0], ASKED[1], ("block", b"address".as_slice())];
    let of_item = ask_to_erase(&team.router, ana, rui, &item).await;
    assert_eq!(of_item.0, 201, "{}", of_item.1);
    refused(&confirm(&team, ana, rui, &[first]).await, 409, "refused");
    let whole = ask_to_erase(&team.router, ana, rui, &ASKED).await;
    assert_eq!(whole.0, 201, "{}", whole.1);

    let second = team.property("captor", team.bia_id, &[rui]).await;
    let before = [("property".to_owned(), first)];
    let mut both = [first, second].map(|id| ("property".to_owned(), id));
    both.sort();
    refused(&confirm(&team, ana, rui, &[first]).await, 409, "conflict");
    let uri = format!("/api/contacts/{rui}/erasure-items");
    let wrong = json!({ "current_password": "errada", "erased_property_ids": [first, second] });
    let wrong = team.call(ana, "POST", &uri, wrong).await;
    refused(&wrong, 422, "current_password");
    for session in [&team.of_bia, &team.of_caio] {
        let by_a_broker = confirm(&team, session, rui, &[first, second]).await;
        refused(&by_a_broker, 403, "forbidden");
        let (status, read) = get_as(&team.router, session, &uri).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{read}");
    }
    assert_eq!(confirmed(&team, rui).await, before);
    let answered = confirm(&team, ana, rui, &[first, second]).await;
    assert_eq!(answered.0, 204, "{}", answered.1);
    assert_eq!(confirmed(&team, rui).await, both);
    // The whole set again, and never only what came after.
    sqlx::query("DELETE FROM properties.owners WHERE property_id = $1")
        .bind(first)
        .execute(&pool)
        .await
        .unwrap();
    let answered = confirm(&team, ana, rui, &[second]).await;
    assert_eq!(answered.0, 204, "{}", answered.1);
    assert_eq!(
        confirmed(&team, rui).await,
        [("property".to_owned(), second)]
    );

    // Cancelling the one about an item leaves it as it was.
    for (request, left) in [(&of_item.1, 1), (&whole.1, 0)] {
        let cancel = format!("/api/erasure-requests/{}/cancel", id_of(request));
        let cancelled = team.call(ana, "POST", &cancel, Value::Null).await;
        assert_eq!(cancelled.0, 204, "{}", cancelled.1);
        assert_eq!(confirmed(&team, rui).await.len(), left);
    }
    refused(&confirm(&team, ana, rui, &[second]).await, 409, "refused");

    let elsewhere = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO customers.contacts (id, workspace_id, name, contact_type, whatsapp, source, \
         profiles, first_contact_on, version, legal_basis, created_at, updated_at) \
         VALUES ($1, $1, 'x', 'person', '5562900000001', 'other', '{}', now(), 1, 'pre_contract', \
         now(), now())",
    )
    .bind(elsewhere)
    .execute(&pool)
    .await
    .unwrap();
    for contact in [Uuid::now_v7(), elsewhere] {
        refused(&confirm(&team, ana, contact, &[]).await, 404, "not_found");
        let uri = format!("/api/contacts/{contact}/erasure-items");
        let (status, read) = get_as(&team.router, ana, &uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{read}");
    }
}

/// Held, removed, gone with the broker or with the copy erased by the term: it never says which.
#[sqlx::test(migrations = false)]
async fn the_items_read_the_same_whatever_happened_to_the_customer(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    team.property("agency", team.caio_id, &[rui]).await;
    let uri = format!("/api/contacts/{rui}/erasure-items");
    let first = get_as(&team.router, &team.of_ana, &uri).await;
    assert_eq!(first.0, StatusCode::OK, "{}", first.1);
    team.retain(rui).await;
    assert_eq!(get_as(&team.router, &team.of_ana, &uri).await, first);
    for change in ["deleted_at", "transferred_at", "anonymized_at"] {
        let change = format!("UPDATE customers.contacts SET {change} = now() WHERE id = $1");
        let change = sqlx::query(sqlx::AssertSqlSafe(change)).bind(rui);
        change.execute(&pool).await.unwrap();
        assert_eq!(get_as(&team.router, &team.of_ana, &uri).await, first);
    }
}

#[sqlx::test(migrations = false)]
async fn nothing_confirmed_is_left_after_the_erasure(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let property = team.property("agency", team.caio_id, &[rui]).await;
    let asked = ask_to_erase(&team.router, &team.of_ana, rui, &ASKED).await;
    assert_eq!(asked.0, 201, "{}", asked.1);
    assert_eq!(confirmed(&team, rui).await.len(), 1);
    days_later(&app_role_pool(&pool).await, 6).await;
    let emptied = "SELECT anonymized_at IS NOT NULL FROM properties.properties WHERE id = $1";
    let emptied: bool = sqlx::query_scalar(emptied)
        .bind(property)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(emptied);
    assert!(confirmed(&team, rui).await.is_empty());
}

/// Every row of the customer and of the properties, but for what the wait itself writes.
async fn everything(pool: &PgPool) -> Value {
    let mut rows = Vec::new();
    for table in [
        "customers.contacts",
        "customers.deals",
        "customers.contact_documents",
        "customers.confirmed_erasures",
        "customers.activities",
        "properties.properties",
        "properties.owners",
        "properties.documents",
        "properties.history",
        "kernel.outbox",
    ] {
        let of_table =
            format!("SELECT coalesce(jsonb_agg(t ORDER BY t::text), '[]') FROM {table} t");
        let of_table = sqlx::query_scalar(sqlx::AssertSqlSafe(of_table));
        rows.push(of_table.fetch_one(pool).await.unwrap());
    }
    Value::Array(rows)
}

/// Who was told to confirm again.
async fn told(pool: &PgPool) -> Vec<Uuid> {
    let told = "SELECT member_id FROM customers.owner_notices WHERE kind = 'erasure_items'";
    sqlx::query_scalar(told).fetch_all(pool).await.unwrap()
}

async fn is_erased(pool: &PgPool, table: &str, id: Uuid) -> bool {
    let erased = format!("SELECT anonymized_at IS NOT NULL FROM {table} WHERE id = $1");
    let erased = sqlx::query_scalar(sqlx::AssertSqlSafe(erased)).bind(id);
    erased.fetch_one(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn what_came_after_is_never_erased_before_somebody_confirms_it(pool: PgPool) {
    let team = Team::new(&pool).await;
    let app = app_role_pool(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let first = team.property("agency", team.caio_id, &[rui]).await;
    let asked = ask_to_erase(&team.router, &team.of_ana, rui, &ASKED).await;
    assert_eq!(asked.0, 201, "{}", asked.1);

    let second = team.property("agency", team.caio_id, &[rui]).await;
    let key = format!("property-documents/{second}.pdf");
    sqlx::query(
        "INSERT INTO properties.documents SELECT $1, workspace_id, id, 'floor_plan', 'a.pdf', $2, \
         'application/pdf', 1, $1, now() FROM properties.properties WHERE id = $1",
    )
    .bind(second)
    .bind(&key)
    .execute(&pool)
    .await
    .unwrap();
    let storage: Arc<dyn Storage> = Arc::new(InMemoryStorage::default());
    let put = storage.put(team.agency, &key, PDF.to_vec(), "application/pdf");
    put.await.unwrap();

    let before = everything(&pool).await;
    // Told on the first day, and again only some days later.
    for (day, times) in [(6, 1), (6, 1), (10, 1), (11, 2)] {
        days_later_with(&app, storage.clone(), day).await;
        assert_eq!(everything(&pool).await, before);
        assert!(storage.read(team.agency, &key).await.unwrap().is_some());
        let told = told(&pool).await;
        assert_eq!(told.len(), times, "day {day}");
        assert!(!told.contains(&team.bia_id) && !told.contains(&team.caio_id));
    }

    let listed = async |session: &str| {
        let uri = format!("/api/erasure-requests?contact_id={rui}");
        get_as(&team.router, session, &uri).await.1["data"][0].clone()
    };
    assert_eq!(listed(&team.of_ana).await["status"], "open");
    assert!(listed(&team.of_ana).await["items_waiting_since"].is_string());
    let of_broker = listed(&team.of_bia).await;
    assert_eq!(of_broker["items_waiting_since"], Value::Null);
    assert_eq!(of_broker["waits_for_answer"], json!(false));
    assert_eq!(of_broker["nobody_can_answer"], json!(false));

    let answered = confirm(&team, &team.of_ana, rui, &[first, second]).await;
    assert_eq!(answered.0, 204, "{}", answered.1);
    assert_eq!(
        listed(&team.of_ana).await["items_waiting_since"],
        Value::Null
    );
    days_later_with(&app, storage.clone(), 11).await;
    assert!(is_erased(&pool, "customers.contacts", rui).await);
    for property in [first, second] {
        assert!(is_erased(&pool, "properties.properties", property).await);
    }
    assert!(storage.read(team.agency, &key).await.unwrap().is_none());
    assert_eq!(told(&pool).await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn less_than_what_was_confirmed_is_erased_without_asking(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(&team.of_bia, "Lia da Bia").await;
    let alone = team.property("agency", team.caio_id, &[rui]).await;
    let shared = team.property("agency", team.caio_id, &[rui]).await;
    let asked = ask_to_erase(&team.router, &team.of_ana, rui, &ASKED).await;
    assert_eq!(asked.0, 201, "{}", asked.1);
    let owners = [rui.to_string(), lia.to_string()];
    let owners = [owners[0].as_str(), owners[1].as_str()];
    let changed = team.set_owners(&team.of_ana, shared, &owners).await;
    assert!(changed.0 < 300, "{}", changed.1);
    days_later(&app_role_pool(&pool).await, 6).await;
    assert!(is_erased(&pool, "customers.contacts", rui).await);
    assert!(is_erased(&pool, "properties.properties", alone).await);
    assert!(!is_erased(&pool, "properties.properties", shared).await);
    assert!(told(&pool).await.is_empty());
}
