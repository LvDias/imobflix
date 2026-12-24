use sqlx::Row;

use super::deal_properties::{buyer, close, deal};
use super::property_authorizations::give;
use super::property_owners::{contact, property, set_owners};
use super::restore::{BACKUP, KEEP, erase_authorization, run};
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
    let name = json!({ "name": "Rui Inventado" });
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
    let name = json!({ "name": "Rui Repetido" });
    let uri = format!("/api/contacts/{twin}/anonymize");
    assert_eq!(call(&back, &session, "POST", &uri, name).await.0, 204);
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
