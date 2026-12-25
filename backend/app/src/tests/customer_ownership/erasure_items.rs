//! Who asks to erase a customer confirms what leaves of the properties with them.

use shared_kernel::Storage;

use super::erasure_requests::{
    ask_to_erase, days_later, days_later_with, rental_ended, rental_of, send_form,
};
use super::*;
use crate::tests::agency_property_people::{Team, refused};
use crate::tests::deal_properties::{Call, read, spawn};
use crate::tests::property_authorizations::{assert_left, leave, try_to_give};
use crate::tests::property_files::PDF;
use crate::tests::property_side_requests::{CUSTOMER, PROPERTY, in_order};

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

/// Of the only rental there is.
async fn rental_file(pool: &PgPool) -> Uuid {
    let file = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO properties.rental_files (id, workspace_id, rental_id, kind, file_name, \
         storage_key, content_type, size_bytes, sent_by_member_id, created_at) \
         SELECT $1::uuid, workspace_id, id, 'contract', 'a.pdf', 'rental-files/' || $1::uuid || '.pdf', \
         'application/pdf', 1, $1::uuid, now() FROM properties.rentals",
    )
    .bind(file)
    .execute(pool)
    .await
    .unwrap();
    file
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
    let file = rental_file(&pool).await;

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
async fn a_property_that_left_with_its_broker_is_marked_where_its_people_still_reach_it(
    pool: PgPool,
) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(&team.of_bia, "Lia da Bia").await;
    let shared = team.property("agency", team.caio_id, &[rui, lia]).await;
    let [of_rui, of_lia] = [rui.to_string(), lia.to_string()];
    for signers in [&[of_rui.as_str()][..], &[&of_rui, &of_lia]] {
        let given = try_to_give(&team.router, &team.of_ana, &shared.to_string(), signers).await;
        assert_eq!(given.0, 201, "{}", given.1);
    }
    rental_of(&pool, team.agency, rui).await;
    rental_file(&pool).await;
    let lists = [
        "properties",
        "erased_property_authorizations",
        "erased_rental_files",
        "kept_property_files",
        "kept_property_authorizations",
    ];
    // One that still waits to leave opens.
    for has_left in [false, true] {
        leave(&pool, Some(has_left)).await;
        rental_ended(&pool, Some(5)).await;
        for route in ["erasure-items", "anonymize"] {
            let uri = format!("/api/contacts/{rui}/{route}");
            let shown = read(&team.router, &team.of_ana, &uri).await;
            assert_left(&shown["data"], &lists, has_left);
        }
        // In force, it is what keeps the person.
        rental_ended(&pool, None).await;
        let uri = format!("/api/contacts/{rui}/anonymize");
        let shown = read(&team.router, &team.of_ana, &uri).await;
        assert_left(&shown["data"], &["rentals"], has_left);
    }
}

#[sqlx::test(migrations = false)]
async fn what_leaves_is_confirmed_again_only_by_who_answers_an_open_request(pool: PgPool) {
    let team = Team::new(&pool).await;
    // With an address, which one of the requests is about.
    let rui = closing_questions::complete(&team.router, &team.of_bia, "52998224725").await;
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
    let audited = "SELECT ARRAY(SELECT jsonb_array_elements_text(payload -> 'changes' -> 'property_ids') \
                   ORDER BY 1) FROM kernel.outbox \
                   WHERE payload -> 'changes' ->> 'erasure_request' = 'items_confirmed'";
    let audited: Vec<String> = sqlx::query_scalar(audited).fetch_one(&pool).await.unwrap();
    assert_eq!(audited, both.each_ref().map(|(_, id)| id.to_string()));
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

#[sqlx::test(migrations = false)]
async fn every_kind_that_came_after_waits_to_be_confirmed(pool: PgPool) {
    let team = Team::new(&pool).await;
    let app = app_role_pool(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let lia = team.customer(&team.of_bia, "Lia da Bia").await;
    let shared = team.property("agency", team.caio_id, &[rui, lia]).await;
    rental_of(&pool, team.agency, rui).await;
    rental_ended(&pool, Some(5)).await;
    let asked = ask_to_erase(&team.router, &team.of_ana, rui, &ASKED).await;
    assert_eq!(asked.0, 201, "{}", asked.1);

    let signer = rui.to_string();
    let given = try_to_give(
        &team.router,
        &team.of_ana,
        &shared.to_string(),
        &[signer.as_str()],
    )
    .await;
    assert_eq!(given.0, 201, "{}", given.1);
    let given = &given.1["data"]["id"];
    let uri = format!("/api/contacts/{rui}/erasure-items");
    let mut files = Vec::new();
    for times in [1, 2] {
        days_later(&app, 6).await;
        assert!(!is_erased(&pool, "customers.contacts", rui).await);
        assert_eq!(told(&pool).await.len(), times);
        let body = json!({ "current_password": PASSWORD, "erased_authorization_ids": [given],
            "erased_rental_file_ids": files });
        let answered = team.call(&team.of_ana, "POST", &uri, body).await;
        assert_eq!(answered.0, 204, "{}", answered.1);
        if times == 1 {
            files.push(rental_file(&pool).await);
        }
    }
    days_later(&app, 6).await;
    assert!(is_erased(&pool, "customers.contacts", rui).await);
    let left = "SELECT (SELECT count(*) FROM properties.rental_files) \
                + (SELECT count(*) FROM properties.authorizations)";
    let left: i64 = sqlx::query_scalar(left).fetch_one(&pool).await.unwrap();
    assert_eq!((left, told(&pool).await.len()), (0, 2));
}

#[sqlx::test(migrations = false)]
async fn a_confirmed_rental_file_is_erased_without_asking(pool: PgPool) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    rental_of(&pool, team.agency, rui).await;
    rental_ended(&pool, Some(5)).await;
    let file = rental_file(&pool).await;
    let asked = ask_to_erase(&team.router, &team.of_ana, rui, &ASKED).await;
    assert_eq!(asked.0, 201, "{}", asked.1);
    assert_eq!(
        confirmed(&team, rui).await,
        [("rental_file".to_owned(), file)]
    );
    days_later(&app_role_pool(&pool).await, 6).await;
    assert!(is_erased(&pool, "customers.contacts", rui).await);
    let left = "SELECT count(*) FROM properties.rental_files";
    let left: i64 = sqlx::query_scalar(left).fetch_one(&pool).await.unwrap();
    assert_eq!((left, told(&pool).await.len()), (0, 0));
}

#[sqlx::test(migrations = false)]
async fn a_confirmation_waits_for_another_one_a_cancellation_and_the_routine(pool: PgPool) {
    let team = Team::new(&pool).await;
    let app = app_role_pool(&pool).await;
    // What the confirmation answers when it comes last. The routine only asks for it.
    for (what, late) in [
        ("routine", 204),
        ("cancellation", 409),
        ("confirmation", 204),
    ] {
        for is_confirmed_first in [true, false] {
            let round = format!("{what}, confirmed first: {is_confirmed_first}");
            let rui = team.customer(&team.of_bia, "Rui da Bia").await;
            let first = team.property("agency", team.caio_id, &[rui]).await;
            let asked = ask_to_erase(&team.router, &team.of_ana, rui, &ASKED).await;
            assert_eq!(asked.0, 201, "{}", asked.1);
            let second = team.property("agency", team.caio_id, &[rui]).await;

            let post = |uri: String, body| spawn(&team.router, &team.of_ana, "POST", uri, body);
            let confirming = || {
                let uri = format!("/api/contacts/{rui}/erasure-items");
                let items =
                    json!({ "current_password": PASSWORD, "erased_property_ids": [first, second] });
                post(uri, items)
            };
            let other = || match what {
                "routine" => {
                    let app = app.clone();
                    tokio::spawn(async move {
                        days_later(&app, 6).await;
                        (204, Value::Null)
                    })
                }
                "cancellation" => {
                    let uri = format!("/api/erasure-requests/{}/cancel", id_of(&asked.1));
                    post(uri, Value::Null)
                }
                _ => confirming(),
            };
            let calls: [&dyn Fn() -> Call; 2] = match is_confirmed_first {
                true => [&confirming, &other],
                false => [&other, &confirming],
            };
            let [one, two] = in_order(&pool, CUSTOMER, rui, calls).await;
            assert_eq!(one.0, 204, "{round} {}", one.1);
            let expected = if is_confirmed_first { 204 } else { late };
            assert_eq!(two.0, expected, "{round} {}", two.1);

            let left = match (what, is_confirmed_first) {
                ("routine", true) | ("cancellation", _) => 0,
                _ => 2,
            };
            assert_eq!(confirmed(&team, rui).await.len(), left, "{round}");
            let erased = is_erased(&pool, "customers.contacts", rui).await;
            assert_eq!(erased, what == "routine" && is_confirmed_first, "{round}");
        }
    }
}

/// Lia is another customer: only the property makes the two wait for each other.
#[sqlx::test(migrations = false)]
async fn a_confirmation_waits_for_the_other_owner_who_is_erased(pool: PgPool) {
    let team = Team::new(&pool).await;
    for is_confirmed_first in [true, false] {
        let rui = team.customer(&team.of_bia, "Rui da Bia").await;
        let lia = register(&team.router, &team.of_ana, "Lia da Casa", Some("agency")).await;
        let alone = team.property("agency", team.caio_id, &[rui]).await;
        let shared = team.property("agency", team.caio_id, &[rui, lia]).await;
        let asked = ask_to_erase(&team.router, &team.of_ana, rui, &ASKED).await;
        assert_eq!(asked.0, 201, "{}", asked.1);

        let post = |uri: String, body| spawn(&team.router, &team.of_ana, "POST", uri, body);
        let confirming = || {
            let uri = format!("/api/contacts/{rui}/erasure-items");
            let items = json!({ "current_password": PASSWORD, "erased_property_ids": [alone] });
            post(uri, items)
        };
        let erasing = || {
            let uri = format!("/api/contacts/{lia}/anonymize");
            post(uri, json!({ "name": "Lia da Casa" }))
        };
        let calls: [&dyn Fn() -> Call; 2] = match is_confirmed_first {
            true => [&confirming, &erasing],
            false => [&erasing, &confirming],
        };
        let [one, two] = in_order(&pool, PROPERTY, shared, calls).await;
        assert_eq!(one.0, 204, "{}", one.1);
        if is_confirmed_first {
            assert_eq!(two.0, 204, "{}", two.1);
        } else {
            refused(&two, 409, "conflict");
        }
        assert_eq!(
            confirmed(&team, rui).await,
            [("property".to_owned(), alone)]
        );
    }
}
