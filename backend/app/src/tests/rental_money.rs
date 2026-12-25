//! The people in the payments of a rental: who received a transfer may already be out of the contract.

use shared_kernel::clock;

use super::deal_properties::read;
use super::property_owners::{contact, set_owners};
use super::property_rentals::{Ready, anonymize, ended_rental, long_ago, ready, registered};
use super::uploads::{JPG, upload};
use super::*;

pub(super) fn managed() -> Value {
    let mut changes = long_ago();
    changes["management"] = json!({ "rent_receiver": "broker", "fee_cents": 25_000,
        "fee_percentage": null, "fee_base": null, "transfer_day": 5 });
    changes
}

fn id_of(rental: &str) -> Uuid {
    Uuid::parse_str(rental.rsplit('/').next().unwrap()).unwrap()
}

/// The month of March 2018, worth 2.500 with a fee of 250.
pub(super) async fn stored_month(pool: &PgPool, rental: &str) {
    for sql in [
        "INSERT INTO properties.rental_controls (workspace_id, rental_id, first_month, charged_month, \
         turned_on_by_member_id, created_at, updated_at) \
         SELECT workspace_id, id, '2018-01-01', 'current', id, now(), now() FROM properties.rentals WHERE id = $1",
        "INSERT INTO properties.rental_months (workspace_id, rental_id, month, rent_cents, fee_cents, \
         contract_rent_cents, contract_fee_cents, rent_receiver, due_on, created_at) \
         SELECT workspace_id, id, '2018-03-01', 250000, 25000, 250000, 25000, 'broker', '2018-03-05', now() \
         FROM properties.rentals WHERE id = $1",
    ] {
        let stored = sqlx::query(sql).bind(id_of(rental)).execute(pool).await;
        assert_eq!(stored.unwrap().rows_affected(), 1);
    }
}

pub(super) async fn record(
    pool: &PgPool,
    rental: &str,
    (kind, amount_cents, to): (&str, i64, Option<&str>),
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO properties.rental_month_records (id, workspace_id, rental_id, month, action_id, kind, \
         happened_on, amount_cents, contact_id, recorded_by_member_id, created_at) \
         SELECT $2, workspace_id, id, '2018-03-01', $2, $3, '2018-03-10', $4, $5::uuid, id, now() \
         FROM properties.rentals WHERE id = $1",
    )
    .bind(id_of(rental))
    .bind(id)
    .bind(kind)
    .bind(amount_cents)
    .bind(to)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn receiver(pool: &PgPool, record: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT contact_id FROM properties.rental_month_records WHERE id = $1")
        .bind(record)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn new_contact(router: &Router, session: &str, name: &str) -> String {
    let person = json!({ "name": name, "whatsapp": "62900000007" });
    contact(router, session, person).await
}

#[sqlx::test(migrations = false)]
async fn who_received_a_transfer_and_left_the_contract_is_held_and_erased_without_closing_it(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let (one, _) = registered(&router, &session, &ready, managed()).await;
    stored_month(&pool, &one).await;
    let caio = new_contact(&router, &session, "Caio Inventado").await;
    let paid = record(&pool, &one, ("transfer", 1_000, Some(&caio))).await;

    let in_force = "Esta pessoa recebeu repasses da locação em vigor do imóvel IM-0001. Encerre a locação antes.";
    let refused = anonymize(&router, &session, &caio, "Caio Inventado").await;
    assert_eq!(
        (refused.0, &refused.1["error"]["message"]),
        (409, &json!(in_force))
    );
    let uri = format!("/api/contacts/{caio}");
    let refused = call(&router, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(
        (refused.0, &refused.1["error"]["message"]),
        (409, &json!(in_force))
    );

    let end = async |version: i64, ended_on: &str| {
        let ending = json!({ "version": version, "ended_on": ended_on, "reason": "Caio vendeu" });
        let ended = call(&router, &session, "POST", &format!("{one}/ending"), ending).await;
        assert_eq!(ended.0, 200, "{}", ended.1);
    };
    end(1, "2026-01-15").await;
    let refused = anonymize(&router, &session, &caio, "Caio Inventado").await;
    assert_eq!(
        (refused.0, &refused.1["error"]["code"]),
        (409, &json!("retention_period"))
    );
    sqlx::query("UPDATE properties.rentals SET ended_on = '2020-06-01'")
        .execute(&pool)
        .await
        .unwrap();
    let contract = format!("{one}/files?kind=contract");
    let sent = upload(&router, &session, ("POST", &contract), JPG.to_vec()).await;
    assert_eq!(sent.0, 201);

    // In another account the same id is of nobody.
    let (other, id) = (Uuid::now_v7(), Uuid::parse_str(&caio).unwrap());
    let mut conn = pool.acquire().await.unwrap();
    for (account, expected) in [(ana.workspace_id, 1), (other, 0)] {
        let rentals = ::properties::list_party_rentals(&mut conn, account, id).await;
        assert_eq!(rentals.unwrap().len(), expected);
        let files = ::properties::list_party_rental_files(&mut conn, account, id).await;
        assert_eq!(files.unwrap().len(), expected);
        let is_named = ::properties::is_named(&mut conn, account, id).await;
        assert_eq!(is_named.unwrap(), expected == 1);
    }
    let now = clock::now();
    ::properties::move_owner(&mut conn, other, [Uuid::now_v7(), id], now)
        .await
        .unwrap();
    ::properties::erase_owner(&mut conn, other, id, now)
        .await
        .unwrap();
    drop(conn);
    assert_eq!(receiver(&pool, paid).await, Some(id));

    let uri = format!("/api/contacts/{caio}/anonymize");
    let preview = read(&router, &session, &uri).await["data"].clone();
    assert_eq!(preview["rentals"], json!([]));
    assert_eq!(preview["erased_rental_files"].as_array().unwrap().len(), 1);
    let unseen = json!({ "name": "Caio Inventado" });
    let refused = call(&router, &session, "POST", &uri, unseen).await;
    assert_eq!(
        (refused.0, &refused.1["error"]["code"]),
        (409, &json!("conflict"))
    );
    let erased = anonymize(&router, &session, &caio, "Caio Inventado").await;
    assert_eq!(erased.0, 204, "{}", erased.1);

    assert_eq!(receiver(&pool, paid).await, None);
    let listed = read(&router, &session, &ready.rentals).await;
    let rental = &listed["data"][0];
    assert_eq!(
        (&rental["removed_parties"], &rental["version"]),
        (&json!(0), &json!(3))
    );
    assert_eq!(
        (&rental["ending"]["reason"], &rental["adjustment_index"]),
        (&Value::Null, &Value::Null)
    );
    for role in ["landlords", "tenants"] {
        assert_eq!(rental[role].as_array().unwrap().len(), 1, "{role}");
    }
    let files: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.rental_files")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(files, 0);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_merge_takes_the_transfers_to_the_record_that_stays(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let (one, _) = registered(&router, &session, &ready, managed()).await;
    stored_month(&pool, &one).await;
    let twin = new_contact(&router, &session, "Caio Repetido").await;
    let of_twin = record(&pool, &one, ("transfer", 1_000, Some(&twin))).await;
    let of_rui = record(&pool, &one, ("transfer", 2_000, Some(&ready.rui))).await;

    let caio = new_contact(&router, &session, "Caio Inventado").await;
    let merge = json!({ "version": 1, "other_id": twin, "other_version": 1 });
    let uri = format!("/api/contacts/{caio}/merge");
    let merged = call(&router, &session, "POST", &uri, merge).await;
    assert_eq!(merged.0, 200, "{}", merged.1);

    for (record, to) in [(of_twin, &caio), (of_rui, &ready.rui)] {
        assert_eq!(
            receiver(&pool, record).await.map(|id| id.to_string()),
            Some(to.clone())
        );
    }
    let listed = read(&router, &session, &ready.rentals).await;
    assert_eq!(listed["data"][0]["version"], 2);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_preview_says_which_rentals_still_have_money_of_somebody(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready: Ready = ready(&router, &session).await;
    let (one, _) = ended_rental(&router, &session, &ready, managed(), "2020-06-01").await;
    let property = ready.rentals.split('/').nth(3).unwrap();
    let caio = new_contact(&router, &session, "Caio Inventado").await;
    let set = async |owners: &[&str]| {
        let uri = format!("/api/properties/{property}");
        let version = read(&router, &session, &uri).await["data"]["version"].as_i64();
        let set = set_owners(&router, &session, property, (version.unwrap(), owners)).await;
        assert_eq!(set.0, 200, "{}", set.1);
    };
    let of = async |contact: &str| {
        let uri = format!("/api/contacts/{contact}/anonymize");
        read(&router, &session, &uri).await["data"]["rentals_with_money"].clone()
    };
    let line = |is_party: bool, [to_transfer, to_return]: [bool; 2]| {
        json!([{ "is_party": is_party, "property_id": property, "code": "IM-0001",
            "is_property_removed": false, "has_money_to_transfer": to_transfer,
            "has_excess_to_return": to_return }])
    };
    stored_month(&pool, &one).await;
    assert_eq!(of(&ready.lia).await, json!([]));

    record(&pool, &one, ("receipt", 300_000, None)).await;
    // Only one of the owners: the property stays open.
    set(&[&ready.rui, &caio]).await;
    assert_eq!(of(&caio).await, json!([]));
    set(&[&caio]).await;
    for (contact, is_party) in [(&ready.lia, true), (&ready.rui, true), (&caio, false)] {
        assert_eq!(of(contact).await, line(is_party, [true, true]), "{contact}");
    }
    record(&pool, &one, ("transfer", 225_000, Some(&ready.rui))).await;
    assert_eq!(of(&ready.lia).await, line(true, [false, true]));
    // It refuses nothing, and nothing more is recorded after the first one.
    let erased = anonymize(&router, &session, &ready.lia, "Lia Inventada").await;
    assert_eq!(erased.0, 204, "{}", erased.1);
    assert_eq!(of(&ready.rui).await, json!([]));
    app.close().await;
}
