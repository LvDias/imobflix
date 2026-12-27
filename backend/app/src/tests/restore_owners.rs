use sqlx::Row;

use super::agency_property_people::Team;
use super::customer_ownership::erasure_requests::{ask_to_erase, days_later};
use super::deal_properties::{buyer, close, deal};
use super::property_authorizations::give;
use super::property_owners::{anonymize, contact, property, set_owners, shown_to_go};
use super::rental_money::{record, stored_month};
use super::restore::{
    BACKUP, GUIDE, KEEP, close_what_nobody_can_check, erase_authorization, keep_from, run,
};
use super::uploads::{JPG, upload};
use super::*;

/// A copy of the database as it is now, like the backup of that instant.
async fn copy(pool: PgPool) -> (PgPool, PgPool) {
    let options = (*pool.connect_options()).clone();
    pool.close().await;
    let current = options.get_database().unwrap().to_string();
    let name = format!("restored_{}", Uuid::now_v7().simple());
    let connect = async |database: &str| {
        PgPoolOptions::new()
            .connect_with(options.clone().database(database))
            .await
            .unwrap()
    };
    let admin = connect("postgres").await;
    // A database is only copied when nobody is connected to it, and the pools of a router are not closed above.
    let alone = format!(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = '{current}'"
    );
    run(&admin, &alone).await;
    let create = format!("CREATE DATABASE {name} TEMPLATE \"{current}\"");
    run(&admin, &create).await;
    admin.close().await;
    (connect(&current).await, connect(&name).await)
}

async fn name_of(pool: &PgPool) -> String {
    sqlx::query_scalar("SELECT current_database()")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn drop_copy(pool: &PgPool, copy: PgPool) {
    let name = name_of(&copy).await;
    copy.close().await;
    run(pool, &format!("DROP DATABASE {name} WITH (FORCE)")).await;
}

/// What step 4 of backup.md reads from the database put aside.
async fn what_the_guide_hides(aside: &PgPool) -> String {
    let queries = BACKUP.lines().filter_map(|line| {
        line.trim()
            .strip_prefix("-c \"")
            .filter(|line| line.starts_with("SELECT format("))
            .and_then(|line| line.rsplit_once('"'))
    });
    let mut hide = Vec::new();
    for (query, _) in queries {
        let lines: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(query.to_string()))
            .fetch_all(aside)
            .await
            .unwrap();
        hide.extend(lines);
    }
    hide.join("\n")
}

fn flat(street: &str) -> Value {
    json!({ "street": street, "private_notes": "Nota reservada" })
}

async fn stored(pool: &PgPool, id: &str) -> (Option<String>, Option<String>, bool) {
    sqlx::query_as(
        "SELECT street, private_notes, anonymized_at IS NOT NULL FROM properties.properties WHERE id = $1::uuid",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_plain_restore_hides_the_property_of_who_was_anonymized_until_it_is_emptied_again(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let old = router(pool.clone());
    let session = ana.sign_in(&old).await;
    let rui = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
    let rui = contact(&old, &session, rui).await;
    let id = property(&old, &session, flat("Rua Reservada")).await;
    let other = property(&old, &session, flat("Rua Aberta")).await;
    assert_eq!(set_owners(&old, &session, &id, (1, &[&rui])).await.0, 200);
    for property_id in [&id, &other] {
        let key = Uuid::now_v7();
        let uri =
            format!("/api/properties/{property_id}/photos?action_id={key}&batch_id={key}&place=1");
        let sent = upload(&old, &session, ("POST", &uri), JPG.to_vec()).await;
        assert_eq!(sent.0, 201);
    }

    let (pool, restored) = copy(pool).await;
    let anonymization = format!("/api/contacts/{rui}/anonymize");
    let name = json!({ "name": "Rui Inventado", "erased_property_ids": [id] });
    let current = router(pool.clone());
    let session = ana.sign_in(&current).await;
    let done = call(&current, &session, "POST", &anonymization, name.clone()).await;
    assert_eq!(done.0, 204, "{}", done.1);

    run(&restored, &what_the_guide_hides(&pool).await).await;
    let with_photos: Vec<String> =
        sqlx::query_scalar("SELECT property_id::text FROM properties.photos")
            .fetch_all(&restored)
            .await
            .unwrap();
    assert_eq!(with_photos, [other.as_str()]);
    let back = router(restored.clone());
    let session = ana.sign_in(&back).await;
    let uri = |id: &str| format!("/api/properties/{id}");
    assert_eq!(get_as(&back, &session, &uri(&id)).await.0, 404);
    assert_eq!(get_as(&back, &session, &uri(&other)).await.0, 200);
    let (street, notes, _) = stored(&restored, &id).await;
    assert_eq!(
        (street.as_deref(), notes.as_deref()),
        (Some("Rua Reservada"), Some("Nota reservada"))
    );

    let again = call(&back, &session, "POST", &anonymization, name).await;
    assert_eq!(again.0, 204, "{}", again.1);
    assert_eq!(stored(&restored, &id).await, (None, None, true));
    assert_eq!(get_as(&back, &session, &uri(&id)).await.0, 404);
    drop_copy(&pool, restored).await;
}

#[sqlx::test(migrations = false)]
async fn undoing_a_merge_gives_the_property_back_to_who_owned_it(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let old = router(pool.clone());
    let session = ana.sign_in(&old).await;
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let mut people = Vec::new();
    for name in [
        "Rui",
        "Rui Repetido",
        "Lia",
        "Lia do Meio",
        "Bia",
        "Caio",
        "Caio Repetido",
    ] {
        people.push(contact(&old, &session, person(name)).await);
    }
    let [rui, twin, lia, middle, bia, caio, caio_twin] = people.try_into().unwrap();
    let mut properties = Vec::new();
    for owners in [
        vec![twin.as_str()],
        vec![&rui, &twin],
        vec![&lia],
        vec![&bia],
        vec![&bia],
        vec![],
        vec![],
    ] {
        let id = property(&old, &session, flat("Rua Reservada")).await;
        let set = set_owners(&old, &session, &id, (1, &owners)).await;
        assert_eq!(set.0, 200, "{}", set.1);
        properties.push(id);
    }
    let [of_twin, of_both, of_lia, sold, freed, never_owned, of_caio] =
        properties.try_into().unwrap();

    let by_lia = give(&old, &session, &of_lia, &[&lia]).await;
    let by_lia = by_lia["id"].as_str().unwrap();

    let (pool, restored) = copy(pool).await;
    let current = router(pool.clone());
    let session = ana.sign_in(&current).await;
    // Neither the record that stays with Lia's nor the new owner is in the backup.
    let newer = contact(&current, &session, person("Lia Nova")).await;
    // Caio owns and authorizes after the backup, and is then merged into a record that is not in it.
    let set = set_owners(&current, &session, &of_caio, (1, &[&caio])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let given = give(&current, &session, &of_caio, &[&caio]).await;
    let given = given["id"].as_str().unwrap();
    let caio_new = contact(&current, &session, person("Caio Novo")).await;
    for (kept, removed) in [
        (&rui, &twin),
        (&middle, &lia),
        (&newer, &middle),
        (&caio_new, &caio),
        (&caio_new, &caio_twin),
    ] {
        let (_, kept_now) = get_as(&current, &session, &format!("/api/contacts/{kept}")).await;
        let (_, removed_now) =
            get_as(&current, &session, &format!("/api/contacts/{removed}")).await;
        let body = json!({
            "version": kept_now["data"]["version"], "other_id": removed,
            "other_version": removed_now["data"]["version"],
        });
        let uri = format!("/api/contacts/{kept}/merge");
        let merged = call(&current, &session, "POST", &uri, body).await;
        assert_eq!(merged.0, 200, "{}", merged.1);
    }
    let buyer = contact(&current, &session, person("Compradora Nova")).await;
    for (id, owners) in [(&sold, vec![buyer.as_str()]), (&freed, vec![])] {
        let set = set_owners(&current, &session, id, (2, &owners)).await;
        assert_eq!(set.0, 200, "{}", set.1);
    }

    let keep = KEEP.replace("imobflix_before", &name_of(&pool).await);
    let lists = run(&restored, &keep).await;
    let to_check: Vec<(String, String)> = lists
        .iter()
        .filter_map(|row| {
            Some((
                row.try_get("lost").ok()?,
                row.get::<Uuid, _>("id").to_string(),
            ))
        })
        .filter(|(lost, _): &(String, String)| {
            lost.starts_with("property") || lost.starts_with("authorization")
        })
        .collect();
    let line = |lost: &str, id: &str| (lost.to_string(), id.to_string());
    assert_eq!(
        to_check,
        [
            line("property left without an owner", &sold),
            line("property to check who owns it", &of_caio),
            line("authorization to check who gave it", given),
        ]
    );

    let back = router(restored.clone());
    let session = ana.sign_in(&back).await;
    for (id, expected) in [
        (&of_twin, vec![&twin]),
        (&of_both, vec![&rui, &twin]),
        (&of_lia, vec![&lia]),
        (&sold, vec![]),
        (&freed, vec![]),
        (&never_owned, vec![]),
        // Nothing says which of the two it was, so it is of both.
        (&of_caio, vec![&caio, &caio_twin]),
    ] {
        let uri = format!("/api/properties/{id}/owners");
        let (_, owners) = get_as(&back, &session, &uri).await;
        let owners = owners["data"]["owners"].as_array().unwrap();
        let owners: Vec<_> = owners
            .iter()
            .map(|one| one["contact_id"].as_str().unwrap())
            .collect();
        assert_eq!(owners, expected);
    }
    run(&restored, &erase_authorization(given)).await;
    // Lia gave hers before the backup, which says that it was not the other one merged with her.
    for (property_id, id, expected) in [
        (&of_caio, given, vec![&caio, &caio_twin]),
        (&of_lia, by_lia, vec![&lia]),
    ] {
        let uri = format!("/api/properties/{property_id}/authorizations");
        let (_, left) = get_as(&back, &session, &uri).await;
        assert_eq!(left["data"][0]["id"], id);
        let signers = left["data"][0]["signers"].as_array().unwrap().iter();
        let mut signers: Vec<_> = signers
            .map(|one| one["contact_id"].as_str().unwrap())
            .collect();
        signers.sort_unstable();
        assert_eq!(signers, expected);
    }
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM properties.authorization_events")
        .fetch_one(&restored)
        .await
        .unwrap();
    assert_eq!(events, 2);
    let done = anonymize(&back, &session, &twin, "Rui Repetido").await;
    assert_eq!(done, 204);
    assert_eq!(stored(&restored, &of_twin).await, (None, None, true));
    assert!(!stored(&restored, &of_both).await.2);
    drop_copy(&pool, restored).await;
}

/// Rui sold the flat after the backup, and Lia was merged after closing hers.
#[sqlx::test(migrations = false)]
async fn who_owned_the_property_of_a_deal_closed_after_the_backup_is_still_kept(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let old = router(pool.clone());
    let session = ana.sign_in(&old).await;
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let mut people = Vec::new();
    for name in ["Rui", "Lia", "Lia Repetida", "Bia", "Bia Repetida"] {
        people.push(contact(&old, &session, person(name)).await);
    }
    let [rui, lia, lia_twin, bia, bia_twin] = people.try_into().unwrap();
    let buyer = contact(&old, &session, buyer()).await;
    let mut deals = Vec::new();
    let mut flats = Vec::new();
    for owner in [&rui, &lia, &bia] {
        let flat = property(&old, &session, flat("Rua Reservada")).await;
        assert_eq!(
            set_owners(&old, &session, &flat, (1, &[owner])).await.0,
            200
        );
        let card = json!({ "contact_id": buyer, "property_id": flat });
        let (status, created) = deal(&old, &session, card).await;
        assert_eq!(status, 201, "{created}");
        deals.push(created["data"]["id"].as_str().unwrap().to_string());
        flats.push(flat);
    }
    let close_now = async |router: &Router, session: &str, id: &str| {
        let (method, uri, body) = close(&format!("/api/deals/{id}"), 1);
        let closed = call(router, session, method, &uri, body).await;
        assert_eq!(closed.0, 200, "{}", closed.1);
    };
    // Bia's was already closed in the backup.
    close_now(&old, &session, &deals[2]).await;

    let (pool, restored) = copy(pool).await;
    let current = router(pool.clone());
    let session = ana.sign_in(&current).await;
    close_now(&current, &session, &deals[0]).await;
    close_now(&current, &session, &deals[1]).await;
    let sold = set_owners(&current, &session, &flats[0], (2, &[&buyer])).await;
    assert_eq!(sold.0, 200, "{}", sold.1);
    for (kept, removed) in [(&lia_twin, &lia), (&bia_twin, &bia)] {
        let body = json!({ "version": 1, "other_id": removed, "other_version": 1 });
        let uri = format!("/api/contacts/{kept}/merge");
        let merged = call(&current, &session, "POST", &uri, body).await;
        assert_eq!(merged.0, 200, "{}", merged.1);
    }

    let keep = KEEP.replace("imobflix_before", &name_of(&pool).await);
    let lists = run(&restored, &keep).await;
    let listed = |what: &str| {
        let mut ids: Vec<String> = lists
            .iter()
            .filter(|row| {
                row.try_get::<String, _>("lost")
                    .is_ok_and(|lost| lost == what)
            })
            .map(|row| row.get::<Uuid, _>("id").to_string())
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(listed("deal closed after the backup"), deals[..2]);
    let undone = listed("customer kept as an owner because a merge was undone");
    assert_eq!(undone, [lia.clone(), lia_twin.clone()]);

    let back = router(restored.clone());
    let session = ana.sign_in(&back).await;
    for (id, name, expected) in [
        (&rui, "Rui", 409),
        (&lia, "Lia", 409),
        (&lia_twin, "Lia Repetida", 409),
        (&bia, "Bia", 409),
        (&bia_twin, "Bia Repetida", 204),
    ] {
        let uri = format!("/api/contacts/{id}/anonymize");
        let (status, answer) = call(&back, &session, "POST", &uri, json!({ "name": name })).await;
        assert_eq!(status, expected, "{name}: {answer}");
        if expected == 409 {
            assert_eq!(answer["error"]["as_owner"], true, "{name}: {answer}");
        }
    }
    drop_copy(&pool, restored).await;
}

#[sqlx::test(migrations = false)]
async fn a_version_without_the_owners_of_a_closing_says_which_deals_were_closed(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let old = router(pool.clone());
    let session = ana.sign_in(&old).await;
    let buyer = contact(&old, &session, buyer()).await;
    let flat = property(&old, &session, json!({})).await;
    let owner = json!({ "name": "Rui", "whatsapp": "62900000008" });
    let owner = contact(&old, &session, owner).await;
    assert_eq!(
        set_owners(&old, &session, &flat, (1, &[&owner])).await.0,
        200
    );
    let card = json!({ "contact_id": buyer, "property_id": flat });
    let (_, created) = deal(&old, &session, card).await;
    let id = created["data"]["id"].as_str().unwrap();

    let (pool, restored) = copy(pool).await;
    run(&restored, "DROP TABLE customers.closing_owners").await;
    let current = router(pool.clone());
    let session = ana.sign_in(&current).await;
    let (method, uri, body) = close(&format!("/api/deals/{id}"), 1);
    assert_eq!(call(&current, &session, method, &uri, body).await.0, 200);

    let keep = KEEP.replace("imobflix_before", &name_of(&pool).await);
    let lists = run(&restored, &keep).await;
    let listed = lists.iter().any(|row| {
        row.try_get::<String, _>("lost")
            .is_ok_and(|lost| lost == "deal closed after the backup")
            && row.get::<Uuid, _>("id").to_string() == id
    });
    assert!(listed);
    drop_copy(&pool, restored).await;
}

/// Rented in 2018, by the first one to the others. The answer is the id of the rental, in version 1.
async fn rent((router, session): (&Router, &str), property_id: &str, people: &[&str]) -> String {
    let uri = format!("/api/properties/{property_id}");
    let (_, property) = get_as(router, session, &uri).await;
    let body = json!({ "property_version": property["data"]["version"], "terms": {
        "kind": "residential", "landlord_ids": people[..1], "tenant_ids": people[1..],
        "starts_on": "2018-01-01", "has_no_end": true, "rent_cents": 250_000, "due_day": 5,
        "adjustment_index": "O que a Lia pediu" } });
    let uri = format!("{uri}/rentals?action_id={}", Uuid::now_v7());
    let (status, saved) = call(router, session, "POST", &uri, body).await;
    assert_eq!(status, 201, "{saved}");
    saved["data"]["id"].as_str().unwrap().into()
}

async fn end(
    (router, session): (&Router, &str),
    [property_id, rental_id]: [&str; 2],
    version: i64,
) {
    let uri = format!("/api/properties/{property_id}/rentals/{rental_id}/ending");
    let body = json!({ "version": version, "ended_on": "2020-06-01", "reason": "A Lia mudou" });
    let ended = call(router, session, "POST", &uri, body).await;
    assert_eq!(ended.0, 200, "{}", ended.1);
}

#[sqlx::test(migrations = false)]
async fn the_rentals_come_back_as_they_are_now_and_hold_whoever_was_in_them(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let old = router(pool.clone());
    let session = ana.sign_in(&old).await;
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let mut people = Vec::new();
    for name in ["Rui", "Lia", "Caio", "Caio Repetido"] {
        people.push(contact(&old, &session, person(name)).await);
    }
    let [rui, lia, caio, twin] = people.try_into().unwrap();
    let mut flats = Vec::new();
    for _ in 0..6 {
        let id = property(&old, &session, json!({ "purpose": "sale_and_rent" })).await;
        let set = set_owners(&old, &session, &id, (1, &[&rui])).await;
        assert_eq!(set.0, 200, "{}", set.1);
        flats.push(id);
    }
    let [erased, ended, new, of_twin, of_both, together] = flats.try_into().unwrap();
    let who = (&old, session.as_str());
    let of_lia = rent(who, &erased, &[&rui, &lia]).await;
    end(who, [&erased, &of_lia], 1).await;
    let of_caio = rent(who, &ended, &[&rui, &caio]).await;
    rent(who, &of_twin, &[&rui, &twin]).await;
    rent(who, &together, &[&rui, &caio, &twin]).await;

    let (pool, restored) = copy(pool).await;
    // The purpose was changed after the backup.
    let sale = format!("UPDATE properties.properties SET purpose = 'sale' WHERE id = '{new}'");
    run(&restored, &sale).await;
    let current = router(pool.clone());
    let session = ana.sign_in(&current).await;
    let who = (&current, session.as_str());
    assert_eq!(anonymize(&current, &session, &lia, "Lia").await, 204);
    end(who, [&ended, &of_caio], 1).await;
    let newer = contact(&current, &session, person("Nova Inquilina")).await;
    let left_alone = rent(who, &new, &[&rui, &newer]).await;
    let guessed = rent(who, &of_both, &[&rui, &twin]).await;
    let lost_flat = property(
        &current,
        &session,
        json!({ "purpose": "rent", "sale_price_cents": null }),
    )
    .await;
    let set = set_owners(&current, &session, &lost_flat, (1, &[&rui])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let lost = rent(who, &lost_flat, &[&rui, &newer]).await;
    let merge = json!({ "version": 1, "other_id": twin, "other_version": 1 });
    let uri = format!("/api/contacts/{caio}/merge");
    let merged = call(&current, &session, "POST", &uri, merge).await;
    assert_eq!(merged.0, 200, "{}", merged.1);

    let keep = KEEP.replace("imobflix_before", &name_of(&pool).await);
    let lists = run(&restored, &keep).await;
    let listed: Vec<(String, String)> = lists
        .iter()
        .filter_map(|row| {
            let lost: String = row.try_get("lost").ok()?;
            let is_ours = lost.contains("rental");
            is_ours.then(|| (lost, row.get::<Uuid, _>("id").to_string()))
        })
        .collect();
    let line = |lost: &str, id: &str| (lost.to_string(), id.to_string());
    assert_eq!(
        listed,
        [
            line("rental that was lost", &lost),
            line("customer of a rental that was lost, not to anonymize", &rui),
            line("rental left without somebody", &left_alone),
            line("rental to check who is in it", &guessed),
            line("property only for sale with a rental in force", &new),
        ]
    );

    let back = router(restored.clone());
    let session = ana.sign_in(&back).await;
    for (id, state, status, expected) in [
        (&erased, "ended", "off_market", vec![]),
        (&ended, "ended", "off_market", vec![&caio]),
        (&new, "in_force", "rented", vec![]),
        (&of_twin, "in_force", "rented", vec![&twin]),
        (&of_both, "in_force", "rented", vec![&caio, &twin]),
        (&together, "in_force", "rented", vec![&caio, &twin]),
    ] {
        let uri = format!("/api/properties/{id}");
        let (_, flat) = get_as(&back, &session, &uri).await;
        assert_eq!(flat["data"]["status"], status, "{id}");
        let (_, rentals) = get_as(&back, &session, &format!("{uri}/rentals")).await;
        let one = &rentals["data"][0];
        assert_eq!(one["state"], state, "{rentals}");
        let tenants = one["tenants"].as_array().unwrap().iter();
        let mut tenants: Vec<_> = tenants
            .map(|one| one["contact_id"].as_str().unwrap())
            .collect();
        tenants.sort_unstable();
        assert_eq!(tenants, expected, "{rentals}");
    }
    let uri = format!("/api/properties/{erased}/rentals");
    let (_, rentals) = get_as(&back, &session, &uri).await;
    assert_eq!(rentals["data"][0]["removed_parties"], 1);
    assert!(!rentals.to_string().contains("Lia"), "{rentals}");
    for (id, name) in [(&caio, "Caio"), (&twin, "Caio Repetido")] {
        assert_eq!(anonymize(&back, &session, id, name).await, 409, "{name}");
    }
    drop_copy(&pool, restored).await;
}

#[sqlx::test(migrations = false)]
async fn after_a_plain_restore_a_rental_ends_again_before_its_people_are_erased(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let old = router(pool.clone());
    let session = ana.sign_in(&old).await;
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let rui = contact(&old, &session, person("Rui")).await;
    let lia = contact(&old, &session, person("Lia")).await;
    let id = property(
        &old,
        &session,
        json!({ "purpose": "rent", "sale_price_cents": null }),
    )
    .await;
    let set = set_owners(&old, &session, &id, (1, &[&rui])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let rental = rent((&old, &session), &id, &[&rui, &lia]).await;

    let (pool, restored) = copy(pool).await;
    let current = router(pool.clone());
    let session = ana.sign_in(&current).await;
    end((&current, &session), [&id, &rental], 1).await;
    assert_eq!(anonymize(&current, &session, &lia, "Lia").await, 204);

    run(&restored, &what_the_guide_hides(&pool).await).await;
    let back = router(restored.clone());
    let session = ana.sign_in(&back).await;
    let shown = shown_to_go(&back, &session, &lia, "Lia").await;
    let uri = format!("/api/contacts/{lia}/anonymize");
    let refused = call(&back, &session, "POST", &uri, shown).await;
    assert_eq!(
        (refused.0, &refused.1["error"]["code"]),
        (409, &json!("refused"))
    );
    end((&back, &session), [&id, &rental], 1).await;
    assert_eq!(anonymize(&back, &session, &lia, "Lia").await, 204);
    drop_copy(&pool, restored).await;
}

#[sqlx::test(migrations = false)]
async fn the_payments_of_the_rentals_come_back_as_they_are_now_and_to_who_received_them(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let old = router(pool.clone());
    let session = ana.sign_in(&old).await;
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let mut people = Vec::new();
    for name in ["Rui", "Rui Repetido", "Lia", "Bia", "Caio"] {
        people.push(contact(&old, &session, person(name)).await);
    }
    let [rui, twin, lia, bia, caio] = people.try_into().unwrap();
    let mut flats = Vec::new();
    for owner in [&twin, &lia] {
        let id = property(&old, &session, json!({ "purpose": "sale_and_rent" })).await;
        let set = set_owners(&old, &session, &id, (1, &[owner])).await;
        assert_eq!(set.0, 200, "{}", set.1);
        flats.push(id);
    }
    let who = (&old, session.as_str());
    let of_twin = rent(who, &flats[0], &[&twin, &caio]).await;
    let of_lia = rent(who, &flats[1], &[&lia, &caio]).await;
    end(who, [&flats[1], &of_lia], 1).await;
    stored_month(&pool, &of_twin).await;
    stored_month(&pool, &of_lia).await;
    let before = record(&pool, &of_twin, ("transfer", 1, Some(&twin))).await;
    let to_bia = record(&pool, &of_lia, ("transfer", 2, Some(&bia))).await;

    let (pool, restored) = copy(pool).await;
    let current = router(pool.clone());
    let session = ana.sign_in(&current).await;
    let who = (&current, session.as_str());
    assert_eq!(anonymize(&current, &session, &bia, "Bia").await, 204);
    let version = async |id: &str| {
        let (_, contact) = get_as(&current, &session, &format!("/api/contacts/{id}")).await;
        contact["data"]["version"].clone()
    };
    let merge = json!({ "version": version(&rui).await, "other_id": twin,
        "other_version": version(&twin).await });
    let uri = format!("/api/contacts/{rui}/merge");
    let merged = call(&current, &session, "POST", &uri, merge).await;
    assert_eq!(merged.0, 200, "{}", merged.1);
    let newer = contact(&current, &session, person("Nova Dona")).await;
    let later = record(&pool, &of_twin, ("transfer", 3, Some(&rui))).await;
    let unclear = record(&pool, &of_lia, ("transfer", 4, Some(&rui))).await;
    let to_newer = record(&pool, &of_lia, ("transfer", 5, Some(&newer))).await;
    let lost_flat = property(&current, &session, json!({ "purpose": "sale_and_rent" })).await;
    let set = set_owners(&current, &session, &lost_flat, (1, &[&lia])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    let lost = rent(who, &lost_flat, &[&lia, &newer]).await;
    stored_month(&pool, &lost).await;
    record(&pool, &lost, ("transfer", 6, Some(&caio))).await;

    let keep = KEEP.replace("imobflix_before", &name_of(&pool).await);
    let lists = run(&restored, &keep).await;
    let mut listed: Vec<(String, String)> = lists
        .iter()
        .filter_map(|row| {
            let lost: String = row.try_get("lost").ok()?;
            let is_ours = lost.contains("rental") || lost.contains("transfer");
            is_ours.then(|| (lost, row.get::<Uuid, _>("id").to_string()))
        })
        .collect();
    listed.sort();
    let held = "customer of a rental that was lost, not to anonymize";
    let unsure = "customer who may have received a transfer, not to anonymize, export or merge";
    let mut expected = [
        ("rental that was lost", &lost),
        ("rental that was lost, with payments recorded", &lost),
        (held, &lia),
        // Out of the contract, with a transfer.
        (held, &caio),
        (
            "rental with a transfer left without who received it",
            &of_lia,
        ),
        ("rental with a transfer to check who received it", &of_lia),
        (unsure, &rui),
        (unsure, &twin),
    ]
    .map(|(lost, id)| (lost.to_string(), id.clone()));
    expected.sort();
    assert_eq!(listed, expected);

    let stored: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, contact_id FROM properties.rental_month_records ORDER BY amount_cents",
    )
    .fetch_all(&restored)
    .await
    .unwrap();
    let id = |contact: &str| Some(Uuid::parse_str(contact).unwrap());
    assert_eq!(
        stored,
        [
            (before, id(&twin)),
            (to_bia, None),
            (later, id(&twin)),
            (unclear, id(&rui)),
            (to_newer, None),
        ]
    );
    let counts: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM properties.rental_months), (SELECT count(*) FROM properties.rental_controls), \
         (SELECT count(*) FROM properties.rental_earlier_amounts)",
    )
    .fetch_one(&restored)
    .await
    .unwrap();
    assert_eq!(counts, (2, 2, 2));

    // A version from before the months has nowhere to put them, and stops before changing anything.
    run(
        &restored,
        "DROP TABLE properties.rental_month_events, properties.rental_month_records, \
         properties.rental_months, properties.rental_controls",
    )
    .await;
    let stopped = sqlx::raw_sql(sqlx::AssertSqlSafe(keep))
        .execute(&restored)
        .await
        .unwrap_err();
    assert!(
        stopped.to_string().contains("properties.rental_months"),
        "{stopped}"
    );
    drop_copy(&pool, restored).await;
}

/// A name that it does not know would keep it from showing the history.
#[sqlx::test(migrations = false)]
async fn a_version_from_before_the_percentages_reads_the_history_of_a_rental(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let old = router(pool.clone());
    let session = ana.sign_in(&old).await;
    let person = |name: &str| json!({ "name": name, "whatsapp": "62900000008" });
    let rui = contact(&old, &session, person("Rui")).await;
    let lia = contact(&old, &session, person("Lia")).await;
    let flat = property(&old, &session, json!({ "purpose": "sale_and_rent" })).await;
    let set = set_owners(&old, &session, &flat, (1, &[&rui])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    rent((&old, &session), &flat, &[&rui, &lia]).await;

    let (pool, restored) = copy(pool).await;
    run(
        &pool,
        "UPDATE properties.rental_events SET kind = 'corrected', fields = '{rent,landlord_shares}'",
    )
    .await;
    run(
        &restored,
        "ALTER TABLE properties.rental_parties DROP COLUMN share CASCADE; \
         ALTER TABLE properties.rentals DROP COLUMN shares_set_at",
    )
    .await;
    run(
        &restored,
        &KEEP.replace("imobflix_before", &name_of(&pool).await),
    )
    .await;
    let fields: Vec<Vec<String>> =
        sqlx::query_scalar("SELECT fields FROM properties.rental_events")
            .fetch_all(&restored)
            .await
            .unwrap();
    assert_eq!(fields, [["rent"]]);
    drop_copy(&pool, restored).await;
}

/// Whose each property is and who looks after it.
async fn sides(pool: &PgPool) -> Vec<(Uuid, String, Option<Uuid>)> {
    let sides = "SELECT id, belongs_to, captor_member_id FROM properties.properties ORDER BY id";
    sqlx::query_as(sides).fetch_all(pool).await.unwrap()
}

/// What the agency did after the backup, and what each way back shows of it.
struct SidesChanged {
    now: Team,
    given: Uuid,
    asked: Uuid,
    /// Of the agency and of the broker, with somebody who entered the team after the backup.
    of_newcomer: [Uuid; 2],
    /// It belongs to Bia now, and in the backup its owner is of Caio.
    mixed: Uuid,
}

async fn sides_changed(pool: PgPool) -> (SidesChanged, PgPool) {
    let team = Team::new(&pool).await;
    let of_bia = team.customer(&team.of_bia, "Rui da Bia").await;
    let of_caio = team.customer(&team.of_caio, "Lia do Caio").await;
    let given = team.property("agency", team.bia_id, &[of_bia]).await;
    let asked = team.property("captor", team.caio_id, &[of_caio]).await;
    let of_newcomer = [
        team.property("agency", team.caio_id, &[of_caio]).await,
        team.property("captor", team.caio_id, &[of_caio]).await,
    ];
    let mixed = team.property("agency", team.bia_id, &[of_caio]).await;
    let request = team.asked(&team.of_caio, asked, "agency").await;

    let (pool, restored) = copy(pool).await;
    let now = team.at(&pool).await;
    let accept = format!("{request}/accept");
    let accepted = now.call(&now.of_ana, "POST", &accept, Value::Null).await;
    assert!(accepted.0 < 300, "{}", accepted.1);
    let newcomer = Uuid::now_v7();
    for (property, side, captor) in [
        (given, "agency", now.caio_id),
        (of_newcomer[0], "agency", newcomer),
        (of_newcomer[1], "captor", newcomer),
        (mixed, "captor", now.bia_id),
    ] {
        let change = "UPDATE properties.properties SET belongs_to = $2, captor_member_id = $3 \
                      WHERE id = $1";
        let change = sqlx::query(change).bind(property).bind(side).bind(captor);
        change.execute(&pool).await.unwrap();
    }
    let changed = SidesChanged {
        now,
        given,
        asked,
        of_newcomer,
        mixed,
    };
    (changed, restored)
}

impl SidesChanged {
    /// As they are today, except the one of the agency whose captor is not in the backup.
    async fn expect_kept(&self, restored: &PgPool) {
        let mut wanted = sides(&self.now.pool).await;
        for (id, _, captor) in &mut wanted {
            if *id == self.of_newcomer[0] {
                *captor = None;
            }
        }
        assert_eq!(sides(restored).await, wanted);

        let request = "SELECT to_jsonb(r) FROM properties.side_requests r";
        let request = async |pool: &PgPool| -> Value {
            sqlx::query_scalar(request).fetch_one(pool).await.unwrap()
        };
        let kept = request(restored).await;
        assert_eq!(kept, request(&self.now.pool).await);
        assert_eq!(kept["status"], "accepted");

        let team = self.now.at(restored).await;
        let opens = async |session: &str, property: Uuid| {
            let uri = format!("/api/properties/{property}");
            get_as(&team.router, session, &uri).await.0 == 200
        };
        for (property, wanted) in [
            (self.given, [true, false, true]),
            (self.asked, [true, false, true]),
            (self.of_newcomer[0], [true, false, false]),
            (self.of_newcomer[1], [true, false, false]),
            (self.mixed, [true, true, false]),
        ] {
            let mut found = Vec::new();
            for session in [&team.of_ana, &team.of_bia, &team.of_caio] {
                found.push(opens(session, property).await);
            }
            assert_eq!(found, wanted);
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_plain_restore_keeps_who_looks_after_each_property_today(pool: PgPool) {
    let (changed, restored) = sides_changed(pool).await;
    let hide = what_the_guide_hides(&changed.now.pool).await;
    let shown = run(&restored, &hide).await;
    let shown = shown.iter().map(|row| {
        assert_eq!(row.get::<Uuid, _>(1), changed.now.agency);
        (row.get::<String, _>(0), row.get::<Uuid, _>(2))
    });
    let mut shown: Vec<(String, Uuid)> = shown.collect();
    shown.sort();
    let wanted = [
        (
            String::from("broker not in the copy"),
            changed.of_newcomer[1],
        ),
        (String::from("customer of somebody else"), changed.mixed),
    ];
    assert_eq!(shown, wanted);
    changed.expect_kept(&restored).await;
    drop_copy(&changed.now.pool, restored).await;
}

#[sqlx::test(migrations = false)]
async fn a_full_restore_shows_the_property_of_a_broker_who_was_lost(pool: PgPool) {
    let (changed, restored) = sides_changed(pool).await;
    let keep = KEEP.replace("imobflix_before", &name_of(&changed.now.pool).await);
    let lists = run(&restored, &keep).await;
    let listed = lists.iter().filter(|row| {
        row.try_get::<String, _>("lost")
            .is_ok_and(|lost| lost == "property of a broker whose membership was lost")
    });
    let listed: Vec<Uuid> = listed.map(|row| row.get("id")).collect();
    assert_eq!(listed, [changed.of_newcomer[1]]);
    let sessions = "UPDATE auth.sessions SET ended_at = NULL";
    run(&restored, sessions).await;
    changed.expect_kept(&restored).await;
    drop_copy(&changed.now.pool, restored).await;
}

const ASKED: [(&str, &[u8]); 2] = [
    ("reason", b"A pessoa pediu"),
    ("current_password", PASSWORD.as_bytes()),
];

/// Rui, the only owner of a property, in a backup with their request open and what leaves already confirmed.
async fn asked_before_the_backup(pool: PgPool) -> (Team, PgPool, Uuid, Uuid) {
    let team = Team::new(&pool).await;
    let rui = team.customer(&team.of_bia, "Rui da Bia").await;
    let property = team.property("agency", team.caio_id, &[rui]).await;
    let asked = ask_to_erase(&team.router, &team.of_ana, rui, &ASKED).await;
    assert_eq!(asked.0, 201, "{}", asked.1);
    assert_eq!(confirmed(&pool).await, 1);
    let (pool, restored) = copy(pool).await;
    (team.at(&pool).await, restored, rui, property)
}

async fn confirmed(pool: &PgPool) -> i64 {
    let confirmed = "SELECT count(*) FROM customers.confirmed_erasures";
    sqlx::query_scalar(confirmed).fetch_one(pool).await.unwrap()
}

/// Whether the customer and the property were erased, after the days of the request.
async fn erased_by_the_routine(pool: &PgPool, rui: Uuid, property: Uuid) -> [bool; 2] {
    days_later(&app_role_pool(pool).await, 6).await;
    let erased = "SELECT ARRAY[ \
         (SELECT anonymized_at IS NOT NULL FROM customers.contacts WHERE id = $1), \
         (SELECT anonymized_at IS NOT NULL FROM properties.properties WHERE id = $2)]";
    let erased = sqlx::query_scalar(erased).bind(rui).bind(property);
    let erased: Vec<bool> = erased.fetch_one(pool).await.unwrap();
    erased.try_into().unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_full_restore_asks_again_what_leaves_with_an_open_request(pool: PgPool) {
    let (now, restored, rui, property) = asked_before_the_backup(pool).await;
    keep_from(&now.pool, &restored).await;
    run(&restored, "UPDATE auth.sessions SET ended_at = NULL").await;
    assert_eq!(confirmed(&restored).await, 0);
    let erased = erased_by_the_routine(&restored, rui, property).await;
    assert_eq!(erased, [false, false]);

    let team = now.at(&restored).await;
    let uri = format!("/api/contacts/{rui}/erasure-items");
    let items = json!({ "current_password": PASSWORD, "erased_property_ids": [property] });
    let again = team.call(&team.of_ana, "POST", &uri, items).await;
    assert_eq!(again.0, 204, "{}", again.1);
    let erased = erased_by_the_routine(&restored, rui, property).await;
    assert_eq!(erased, [true, true]);
    drop_copy(&now.pool, restored).await;
}

/// The guide cancels the request, so it is recorded again, with everything that leaves shown.
#[sqlx::test(migrations = false)]
async fn a_plain_restore_asks_again_for_the_request_and_for_what_leaves(pool: PgPool) {
    let (now, restored, rui, property) = asked_before_the_backup(pool).await;
    run(&restored, close_what_nobody_can_check()).await;
    assert_eq!(confirmed(&restored).await, 0);
    let erased = erased_by_the_routine(&restored, rui, property).await;
    assert_eq!(erased, [false, false]);

    let team = now.at(&restored).await;
    let uri = format!("/api/contacts/{rui}/erasure-items");
    let items = json!({ "current_password": PASSWORD, "erased_property_ids": [property] });
    let closed = team.call(&team.of_ana, "POST", &uri, items).await;
    assert_eq!(closed.0, 409, "{}", closed.1);
    let again = ask_to_erase(&team.router, &team.of_ana, rui, &ASKED).await;
    assert_eq!(again.0, 201, "{}", again.1);
    assert_eq!(confirmed(&restored).await, 1);
    let erased = erased_by_the_routine(&restored, rui, property).await;
    assert_eq!(erased, [true, true]);
    drop_copy(&now.pool, restored).await;
}

/// The part of the guide for who was invited again. Answers how many properties still wait.
async fn gives_back(aside: &PgPool, restored: &PgPool) -> i64 {
    let (_, part) = GUIDE
        .split_once("### Give the property back to its broker")
        .unwrap();
    let queries = part.lines().filter_map(|line| {
        let query = line.trim().strip_prefix("-c \"")?;
        query.rsplit_once('"').map(|(query, _)| query)
    });
    let mut lines = Vec::new();
    for query in queries.take(2) {
        let written: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(query.to_string()))
            .fetch_all(aside)
            .await
            .unwrap();
        assert!(!written.is_empty(), "{query}");
        assert!(!written.join("").contains('@'), "no e-mail goes to a file");
        lines.extend(written);
    }
    run(restored, &lines.join("\n")).await[0].get(1)
}

/// The user is the one with that e-mail, or a new one.
async fn enters(pool: &PgPool, account: Uuid, email: &str, member_id: Uuid) {
    let mut tx = pool.begin().await.unwrap();
    // One of the accounts here does not exist.
    for sql in [
        "SET LOCAL session_replication_role = replica",
        "INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, \
         email_verified_at, phone_verified_at, created_at, updated_at) \
         SELECT gen_random_uuid(), 'Pessoa Inventada', $1, $1, '+55629' || right(md5($1), 8), 'x', \
         now(), now(), now(), now() \
         WHERE NOT EXISTS (SELECT FROM auth.users WHERE email_normalized = $1)",
    ] {
        let entered = sqlx::query(sql);
        let entered = if sql.contains("$1") {
            entered.bind(email)
        } else {
            entered
        };
        entered.execute(&mut *tx).await.unwrap();
    }
    sqlx::query(
        "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
         SELECT $1, $2, id, 'broker', 'agency', now(), now() FROM auth.users WHERE email_normalized = $3",
    )
    .bind(member_id)
    .bind(account)
    .bind(email)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_property_goes_back_only_to_the_same_person_invited_again(pool: PgPool) {
    const LOST: &str = "nina@example.com";
    let (changed, restored) = sides_changed(pool).await;
    let (now, agency) = (&changed.now, changed.now.agency);
    let of_the_lost = changed.of_newcomer[1];
    let old = sides(&now.pool).await;
    let old = old.iter().find(|(id, ..)| *id == of_the_lost).unwrap();
    enters(&now.pool, agency, LOST, old.2.unwrap()).await;
    run(&restored, &what_the_guide_hides(&now.pool).await).await;
    // Bia is in the restored database, and left the team: her property is not of whoever comes after.
    let left = "UPDATE auth.members SET deleted_at = now() WHERE id = $1";
    let left = sqlx::query(left).bind(now.bia_id);
    left.execute(&restored).await.unwrap();
    enters(&restored, agency, "bia@example.com", Uuid::now_v7()).await;

    let before = sides(&restored).await;
    enters(&restored, agency, "outra@example.com", Uuid::now_v7()).await;
    enters(&restored, Uuid::now_v7(), LOST, Uuid::now_v7()).await;
    assert_eq!(gives_back(&now.pool, &restored).await, 1);
    assert_eq!(sides(&restored).await, before);

    let again = Uuid::now_v7();
    enters(&restored, agency, LOST, again).await;
    let is_verified = async |is_verified: bool| {
        let verified = "UPDATE auth.users SET email_verified_at = CASE WHEN $2 THEN now() END \
                        WHERE email_normalized = $1";
        let verified = sqlx::query(verified).bind(LOST).bind(is_verified);
        verified.execute(&restored).await.unwrap();
    };
    is_verified(false).await;
    assert_eq!(gives_back(&now.pool, &restored).await, 1);
    assert_eq!(sides(&restored).await, before);
    is_verified(true).await;
    let mut wanted = before;
    for (id, _, captor) in &mut wanted {
        if *id == of_the_lost {
            *captor = Some(again);
        }
    }
    for _ in 0..2 {
        assert_eq!(gives_back(&now.pool, &restored).await, 0);
        assert_eq!(sides(&restored).await, wanted);
    }
    drop_copy(&now.pool, restored).await;
}
