//! The people in the payments of a rental: who received a transfer may already be out of the contract.

use shared_kernel::clock;

use super::deal_properties::read;
use super::property_authorizations::{assert_left, leave};
use super::property_owners::{contact, set_owners, shown_to_go, takes_the_role};
use super::property_rentals::{
    Ready, anonymize, ended_rental, long_ago, one_after_the_other, ready, registered,
};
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
        "INSERT INTO properties.rental_earlier_amounts (workspace_id, rental_id, position, item, from_month, member_id, \
         created_at) SELECT workspace_id, id, 0, 'property_tax', '2018-03-01', id, now() \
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
         reason, happened_on, amount_cents, contact_id, recorded_by_member_id, created_at) \
         SELECT $2, workspace_id, id, '2018-03-01', $2, $3, CASE $3 WHEN 'deduction' THEN 'repair' END, \
         '2018-03-10', $4, $5::uuid, id, now() \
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

    let in_force = "Esta pessoa recebeu repasses da locação em vigor do imóvel IM-0001. Os dados dela só podem ser apagados depois que a locação acabar.";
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
            "is_property_removed": false, "has_left": false, "has_money_to_transfer": to_transfer,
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
    for has_left in [false, true] {
        leave(&pool, Some(has_left)).await;
        let preview = json!({ "rentals_with_money": of(&ready.lia).await });
        assert_left(&preview, &["rentals_with_money"], has_left);
    }
    leave(&pool, None).await;
    record(&pool, &one, ("transfer", 225_000, Some(&ready.rui))).await;
    assert_eq!(of(&ready.lia).await, line(true, [false, true]));
    // It refuses nothing, and nothing more is recorded after the first one.
    let erased = anonymize(&router, &session, &ready.lia, "Lia Inventada").await;
    assert_eq!(erased.0, 204, "{}", erased.1);
    assert_eq!(of(&ready.rui).await, json!([]));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_property_is_not_removed_while_a_rental_of_it_has_money_of_somebody(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (ana, bia) = (Person::ana(&pool).await, Person::bia(&pool, "broker").await);
    let session = ana.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let (one, _) = ended_rental(&router, &session, &ready, managed(), "2020-06-01").await;
    stored_month(&pool, &one).await;
    // The assistant registered it, and may not know about the money.
    sqlx::query(
        "UPDATE properties.properties SET registered_by_member_id = \
         (SELECT id FROM auth.members WHERE user_id = $1)",
    )
    .bind(bia.user_id)
    .execute(&pool)
    .await
    .unwrap();
    takes_the_role(&pool, &bia, &ana, "assistant").await;
    let assistant = bia.sign_in(&router).await;
    let property = ready.rentals.trim_end_matches("/rentals");
    let version = read(&router, &session, property).await["data"]["version"].clone();
    let uri = format!("{property}?version={version}");
    let remove = async |session: &str| {
        let (status, answer) = call(&router, session, "DELETE", &uri, Value::Null).await;
        (status, answer["error"]["message"].clone())
    };

    // Each one stops it alone: what is to be transferred, and then what is to be returned.
    record(&pool, &one, ("receipt", 250_000, None)).await;
    let reason = json!(
        "Este imóvel tem dinheiro de uma locação a repassar ou a devolver. Registre isso na locação antes de remover."
    );
    assert_eq!(remove(&session).await, (409, reason.clone()));
    let neutral = json!("Este imóvel não pode ser removido agora.");
    assert_eq!(remove(&assistant).await, (409, neutral));
    record(&pool, &one, ("transfer", 225_000, Some(&ready.rui))).await;
    let excess = record(&pool, &one, ("receipt", 1, None)).await;
    assert_eq!(remove(&session).await, (409, reason));

    // Of another account it is nobody's money, and a removed record does not count.
    let mut conn = pool.acquire().await.unwrap();
    let id = Uuid::parse_str(property.rsplit('/').next().unwrap()).unwrap();
    for (account, expected) in [(ana.workspace_id, true), (Uuid::now_v7(), false)] {
        let pending = ::properties::has_pending_money(&mut conn, account, id).await;
        assert_eq!(pending.unwrap(), expected);
    }
    drop(conn);
    sqlx::query("UPDATE properties.rental_month_records SET removed_at = now(), removed_by_member_id = id WHERE id = $1")
        .bind(excess)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(remove(&session).await, (204, Value::Null));
    app.close().await;
}

/// The removal saw no money, and then waited for the one who was recording it.
#[sqlx::test(migrations = false)]
async fn a_payment_recorded_while_the_property_is_being_removed_keeps_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let (one, _) = ended_rental(&router, &session, &ready, managed(), "2020-06-01").await;
    stored_month(&pool, &one).await;
    let property = ready.rentals.trim_end_matches("/rentals");
    let version = read(&router, &session, property).await["data"]["version"].clone();
    let receipt = json!({ "action_id": Uuid::now_v7(), "rental_version": 2, "month_version": 1,
        "record": { "kind": "receipt", "on": "2018-03-10", "amount_cents": 250_000 } });
    let requests = [
        ("POST", format!("{one}/months/2018-03/records"), receipt),
        (
            "DELETE",
            format!("{property}?version={version}"),
            Value::Null,
        ),
    ];
    let answers = one_after_the_other(&pool, (&router, &session), requests).await;
    assert_eq!(answers[0].0, 200, "{answers:?}");
    let error = &answers[1].1["error"];
    assert_eq!(
        (answers[1].0, &error["message"]),
        (409, &json!("Este imóvel não pode ser removido agora."))
    );
    read(&router, &session, property).await;
    app.close().await;
}

/// Nothing more is recorded there, so waiting for a record would keep the property for ever.
#[sqlx::test(migrations = false)]
async fn a_property_without_the_data_of_its_owner_is_removed_with_money_of_somebody(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let (one, _) = ended_rental(&router, &session, &ready, managed(), "2020-06-01").await;
    stored_month(&pool, &one).await;
    record(&pool, &one, ("receipt", 250_000, None)).await;
    let property = ready.rentals.trim_end_matches("/rentals");
    let version = async || read(&router, &session, property).await["data"]["version"].clone();
    let remove = async || {
        let uri = format!("{property}?version={}", version().await);
        call(&router, &session, "DELETE", &uri, Value::Null).await.0
    };

    // Sold to somebody who is not in the contract.
    let caio = new_contact(&router, &session, "Caio Inventado").await;
    let id = property.rsplit('/').next().unwrap();
    let owners: (i64, &[&str]) = (version().await.as_i64().unwrap(), &[&caio]);
    let set = set_owners(&router, &session, id, owners).await;
    assert_eq!(set.0, 200, "{}", set.1);
    assert_eq!(remove().await, 409);
    let erased = anonymize(&router, &session, &caio, "Caio Inventado").await;
    assert_eq!(erased.0, 204, "{}", erased.1);
    let lost: i16 = sqlx::query_scalar("SELECT anonymized_parties FROM properties.rentals")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(lost, 0, "the rental itself lost nobody");
    assert_eq!(remove().await, 204);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn each_one_exports_only_their_part_of_the_months(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let ready = ready(&router, &session).await;
    let bia = new_contact(&router, &session, "Bia Fiadora").await;
    let caio = new_contact(&router, &session, "Caio Inventado").await;
    let mut changes = managed();
    changes["guarantee"] = json!("guarantor");
    changes["guarantor_ids"] = json!([&bia]);
    let (one, _) = ended_rental(&router, &session, &ready, changes, "2018-03-31").await;
    stored_month(&pool, &one).await;
    let receipt = record(&pool, &one, ("receipt", 260_000, None)).await;
    sqlx::query(
        "UPDATE properties.rental_month_records SET late_charges_cents = 1_300 WHERE id = $1",
    )
    .bind(receipt)
    .execute(&pool)
    .await
    .unwrap();
    for paid in [
        ("return", 10_000, None),
        ("deduction", 7_000, None),
        ("transfer", 100_000, Some(ready.rui.as_str())),
        ("transfer", 50_000, Some(caio.as_str())),
    ] {
        record(&pool, &one, paid).await;
    }
    let export = async |id: &str| {
        let uri = format!("/api/contacts/{id}/exports");
        let (status, export) = call(&router, &session, "POST", &uri, Value::Null).await;
        assert_eq!(status, 200, "{export}");
        export["data"].clone()
    };

    let of_lia = export(&ready.lia).await;
    let rental = &of_lia["rentals"][0];
    let months: Vec<_> = rental["months"].as_array().unwrap().iter().collect();
    let names: Vec<_> = months.iter().map(|month| &month["month"]).collect();
    assert_eq!(names, ["2018-01", "2018-02", "2018-03"]);
    assert_eq!(rental["months_note"], "Recebido nesta locação.");
    assert_eq!(
        *months[2],
        json!({ "month": "2018-03", "due_on": "2018-03-05", "rent_cents": 250_000,
            "condominium_fee_cents": null, "property_tax_cents": null, "is_dismissed": false,
            "tenant": { "returned_cents": 10_000, "receipts": [
                { "received_on": "2018-03-10", "amount_cents": 260_000, "late_charges_cents": 1_300 }] } })
    );
    assert_eq!(of_lia.get("rental_transfers"), None);

    let of_rui = export(&ready.rui).await;
    let rental = &of_rui["rentals"][0];
    assert_eq!(
        rental["months_note"],
        "Recebido nesta locação. Estes valores são da locação inteira e podem não ser só a sua parte."
    );
    let march = &rental["months"][2];
    assert_eq!(
        (march.get("tenant"), &march["landlord"]),
        (
            None,
            &json!({ "received_cents": 250_000, "late_charges_cents": 1_300, "earned_fee_cents": 25_000,
                "deducted_cents": 7_000 })
        )
    );
    let transfer = |amount: i64| {
        json!([{ "property_code": "IM-0001", "month": "2018-03", "transferred_on": "2018-03-10",
            "amount_cents": amount, "is_removed": false }])
    };
    assert_eq!(of_rui["rental_transfers"], transfer(100_000));

    // Out of the contract, only what they received. The guarantor, nothing.
    let of_caio = export(&caio).await;
    assert_eq!(of_caio.get("rentals"), None);
    assert_eq!(of_caio["rental_transfers"], transfer(50_000));
    let of_bia = export(&bia).await;
    assert_eq!(
        (
            &of_bia["rentals"][0]["months"],
            &of_bia["rentals"][0]["months_note"]
        ),
        (&json!([]), &Value::Null)
    );
    assert_eq!(of_bia.get("rental_transfers"), None);

    let mut conn = pool.acquire().await.unwrap();
    let id = Uuid::parse_str(&caio).unwrap();
    for (account, expected) in [(ana.workspace_id, 1), (Uuid::now_v7(), 0)] {
        let made = ::properties::export_rental_transfers(&mut conn, account, id).await;
        assert_eq!(made.unwrap().len(), expected);
    }
    drop(conn);
    app.close().await;
}

/// Refused, or there: without the person who was erased, and with the record that stays of a merge.
#[sqlx::test(migrations = false)]
async fn a_transfer_never_keeps_who_is_erased_or_merged_at_the_same_time(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    for round in 0..20 {
        let ready = ready(&router, &session).await;
        let twin = new_contact(&router, &session, "Rui Repetido").await;
        let (one, _) = ended_rental(&router, &session, &ready, managed(), "2020-06-01").await;
        stored_month(&pool, &one).await;
        record(&pool, &one, ("receipt", 250_000, None)).await;

        let transfer = json!({ "action_id": Uuid::now_v7(), "rental_version": 2, "month_version": 1,
            "record": { "kind": "transfer", "on": "2018-03-12", "amount_cents": 225_000,
                "contact_id": ready.rui } });
        let transfer = ("POST", format!("{one}/months/2018-03/records"), transfer);
        let (is_merge, transfer_is_first) = (round % 2 == 0, round % 4 < 2);
        let (left, gone) = if is_merge {
            let body = json!({ "version": 1, "other_id": ready.rui, "other_version": 1 });
            (("POST", format!("/api/contacts/{twin}/merge"), body), 200)
        } else {
            let shown = shown_to_go(&router, &session, &ready.rui, "Rui Inventado").await;
            let uri = format!("/api/contacts/{}/anonymize", ready.rui);
            (("POST", uri, shown), 204)
        };

        let who = (&router, session.as_str());
        let (paid, left) = if round >= 4 {
            tokio::join!(
                call(&router, &session, transfer.0, &transfer.1, transfer.2),
                call(&router, &session, left.0, &left.1, left.2)
            )
        } else if transfer_is_first {
            let mut answers = one_after_the_other(&pool, who, [transfer, left]).await;
            let left = answers.remove(1);
            assert_eq!(answers[0].0, 200, "{round} {answers:?}");
            (answers.remove(0), left)
        } else {
            let mut answers = one_after_the_other(&pool, who, [left, transfer]).await;
            let paid = answers.remove(1);
            assert_eq!(paid.0, 409, "{round} {paid:?}");
            (paid, answers.remove(0))
        };
        assert_eq!(left.0, gone, "{round} {left:?}");
        assert!([200, 409].contains(&paid.0), "{round} {paid:?}");
        let stored: Vec<Option<Uuid>> = sqlx::query_scalar(
            "SELECT contact_id FROM properties.rental_month_records WHERE rental_id = $1 AND kind = 'transfer'",
        )
        .bind(id_of(&one))
        .fetch_all(&pool)
        .await
        .unwrap();
        let to = is_merge.then(|| Uuid::parse_str(&twin).unwrap());
        let expected = if paid.0 == 200 { vec![to] } else { vec![] };
        assert_eq!(stored, expected, "{round} {paid:?}");
    }
    app.close().await;
}
