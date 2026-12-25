//! A departure and the properties of the agency at the same instant (ADR 0004).
use shared_kernel::Storage;

use super::*;
use crate::property_members::properties_context;
use crate::tests::customer_ownership::erasure_requests::{days_later, property_of, rental_of};
use crate::tests::deal_properties;
use crate::tests::properties::{body, configured_with};
use crate::tests::property_authorizations::try_to_give;
use crate::tests::property_files::PDF;
use crate::tests::property_owners::anonymize;
use crate::tests::uploads::{JPG, upload};

/// With the properties open to agencies, and the files at hand.
fn open_to_agencies(app: &PgPool) -> (Router, Arc<InMemoryStorage>) {
    let config = AuthConfig {
        agency_properties_enabled: true,
        ..auth_config()
    };
    let storage = Arc::new(InMemoryStorage::default());
    (configured_with(app, config, storage.clone()), storage)
}

/// Of each property, by code: waits or left, left, has a captor, version.
const FATES: &str = "SELECT string_agg(concat_ws(' ', code_number, leaving_since IS NOT NULL, \
    transferred_at IS NOT NULL, captor_member_id IS NOT NULL, version), ', ' ORDER BY code_number) \
    FROM properties.properties";

async fn run(pool: &PgPool, sql: &'static str, id: Uuid) {
    let done = sqlx::query(sql).bind(id).execute(pool).await.unwrap();
    assert_eq!(done.rows_affected(), 1, "{sql}");
}

/// Of the agency, with all that a closing asks for.
async fn buyer(router: &Router, session: &str, cpf: &str) -> Uuid {
    let mut buyer = deal_properties::buyer();
    buyer["name"] = json!("Lia Inventada");
    buyer["ownership"] = json!("agency");
    buyer["document"]["value"] = json!(cpf);
    create(router, session, "/api/contacts", buyer).await
}

async fn captured(pool: &PgPool, property: Uuid, belongs_to: &str, captor: Uuid) {
    let captured =
        "UPDATE properties.properties SET belongs_to = $2, captor_member_id = $3 WHERE id = $1";
    let captured = sqlx::query(captured).bind(property).bind(belongs_to);
    captured.bind(captor).execute(pool).await.unwrap();
}

/// The ones that nobody holds now.
async fn free(pool: &PgPool) -> Vec<Uuid> {
    let mut tx = pool.begin().await.unwrap();
    let free = "SELECT id FROM properties.properties ORDER BY id FOR UPDATE SKIP LOCKED";
    let free = sqlx::query_scalar(free).fetch_all(&mut *tx).await.unwrap();
    tx.rollback().await.unwrap();
    free
}

/// In two statements it would already hold one that comes after the one it waits for.
#[sqlx::test(migrations = false)]
async fn a_departure_locks_the_properties_at_once_and_by_id(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let caio_id = member_of(&pool, &caio).await;
    let ana_id = member_of(&pool, &ana).await;
    let [rui, tito] = [
        register(&router, &of_bia, "Rui Inventado", Some("me")).await,
        register(&router, &of_bia, "Tito Removido", Some("me")).await,
    ];
    let lia = register(&router, &of_ana, "Lia Inventada", Some("agency")).await;
    // By id: what the leaver captures comes between what their customers own or rent.
    rental_of(&pool, workspace_id, rui).await;
    let of_the_agency = property_of(&pool, workspace_id, &[lia]).await;
    let owned = property_of(&pool, workspace_id, &[rui]).await;
    let removed = property_of(&pool, workspace_id, &[]).await;
    let of_a_colleague = property_of(&pool, workspace_id, &[lia]).await;
    let of_the_removed = property_of(&pool, workspace_id, &[tito]).await;
    property_of(&pool, workspace_id, &[lia]).await;
    let all = free(&pool).await;
    assert_eq!(all.len(), 7);
    for property in &all {
        captured(&pool, *property, "agency", caio_id).await;
    }
    captured(&pool, of_the_agency, "agency", bia_id).await;
    captured(&pool, removed, "captor", bia_id).await;
    let locked = [
        of_the_agency,
        owned,
        removed,
        of_a_colleague,
        of_the_removed,
    ];
    assert_eq!(all[1..6], locked);
    // Asked by who leaves about the one of a colleague, by who manages about theirs, and about neither.
    for (property, captor, asks) in [
        (of_a_colleague, caio_id, bia_id),
        (of_the_agency, bia_id, ana_id),
        (all[6], caio_id, ana_id),
    ] {
        let asked = "INSERT INTO properties.side_requests (id, workspace_id, property_id, belongs_to, \
                     captor_member_id, requested_by_member_id, created_at) \
                     VALUES (gen_random_uuid(), $1, $2, 'captor', $3, $4, now())";
        let asked = sqlx::query(asked).bind(workspace_id).bind(property);
        let asked = asked.bind(captor).bind(asks).execute(&pool).await;
        asked.unwrap();
    }
    for (sql, id) in [
        (
            "UPDATE properties.properties SET deleted_at = now(), \
         removed_by_member_id = registered_by_member_id WHERE id = $1",
            removed,
        ),
        (
            "UPDATE customers.contacts SET deleted_at = now() WHERE id = $1",
            tito,
        ),
    ] {
        sqlx::query(sql).bind(id).execute(&pool).await.unwrap();
    }
    let mine = preview(&router, &of_bia, "").await;
    for (place, property) in all[..6].iter().enumerate() {
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM properties.properties WHERE id = $1 FOR UPDATE")
            .bind(property)
            .execute(&mut *held)
            .await
            .unwrap();
        let (left, free) = tokio::join!(
            start_leaving(&app, workspace_id, &bia, bia_id, version(&mine)),
            async {
                wait_for_a_lock(&pool).await;
                let free = free(&pool).await;
                held.commit().await.unwrap();
                free
            }
        );
        assert_eq!(free, all[place + 1..], "{place}");
        left.unwrap().rollback().await.unwrap();
    }
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    let open: Vec<Uuid> = sqlx::query_scalar(
        "SELECT property_id FROM properties.side_requests WHERE status = 'open'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(open, vec![all[6]]);
}

#[derive(Clone, Copy, Debug)]
enum Write {
    Anonymize,
    Merge,
    Close,
}

/// Each one takes customers, deals and then the property, as the departure does.
#[sqlx::test(migrations = false)]
async fn a_departure_and_a_write_that_reaches_its_properties_wait_for_each_other(pool: PgPool) {
    both_orders(&pool, Write::Anonymize, "agency", "emptied").await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_merge_of_an_owner_wait_for_each_other(pool: PgPool) {
    both_orders(&pool, Write::Merge, "agency", "of the one that stays").await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_the_sale_of_its_property_wait_for_each_other(pool: PgPool) {
    both_orders(&pool, Write::Close, "agency", "sold").await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_takes_its_property_before_or_after_the_owner_is_erased(pool: PgPool) {
    both_orders(&pool, Write::Anonymize, "captor", "emptied").await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_takes_its_property_before_or_after_a_merge_of_the_owner(pool: PgPool) {
    both_orders(&pool, Write::Merge, "captor", "of the one that stays").await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_takes_its_property_before_or_after_the_sale(pool: PgPool) {
    both_orders(&pool, Write::Close, "captor", "sold").await;
}

/// Bia leaves before the write, and Caio after it. A write that comes first is saved, and so is one after it when the
/// property is of the agency. When it is of the broker, it left with the owner, and the write finds neither. The ones
/// that move the version of the property ask who leaves to read the preview again.
async fn both_orders(pool: &PgPool, write: Write, side: &str, expected: &str) {
    let app = app_role_pool(pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(pool).await;
    let of_ana = ana.sign_in(&router).await;
    for (leaver, leaves_first, cpf) in [(bia, true, "39053344705"), (caio, false, "52998224725")] {
        let case = format!("{write:?}, {side}, departure first: {leaves_first}");
        let is_gone = leaves_first && side == "captor";
        let session = leaver.sign_in(&router).await;
        let leaver_id = member_of(pool, &leaver).await;
        let (author, brought) = match side {
            "captor" => (&session, "me"),
            _ => (&of_ana, "agency"),
        };
        let rui = register(&router, author, "Rui Inventado", Some(brought)).await;
        let kept = register(&router, author, "Rui Repetido", Some(brought)).await;
        let property = property_of(pool, workspace_id, &[rui]).await;
        captured(pool, property, side, leaver_id).await;
        let buyer = buyer(&router, &of_ana, cpf).await;
        let sale = closing_questions::sale_of(&router, &of_ana, buyer).await;
        sqlx::query("UPDATE customers.deals SET property_id = $1 WHERE id = $2")
            .bind(property)
            .bind(sale)
            .execute(pool)
            .await
            .unwrap();
        // The customer of a broker is only erased by a request, that the routine applies.
        let is_by_request = side == "captor" && matches!(write, Write::Anonymize);
        if is_by_request {
            let fields: [(&str, &[u8]); 2] = [
                ("reason", b"A pessoa pediu"),
                ("current_password", PASSWORD.as_bytes()),
            ];
            let (status, answer) =
                erasure_requests::ask_to_erase(&router, &of_ana, rui, &fields).await;
            assert_eq!(status, 201, "{case} {answer}");
        }
        let mine = preview(&router, &session, "").await;
        let writes = async {
            match write {
                Write::Anonymize if is_by_request => erasure_requests::days_later(&app, 11).await,
                Write::Anonymize => {
                    let rui = rui.to_string();
                    let status = anonymize(&router, &of_ana, &rui, "Rui Inventado").await;
                    assert_eq!(status, 204, "{case}");
                }
                Write::Merge => {
                    let uri = format!("/api/contacts/{kept}/merge");
                    let body = json!({ "version": 1, "other_id": rui, "other_version": 1 });
                    let (status, answer) = call(&router, &of_ana, "POST", &uri, body).await;
                    let expected = if is_gone { 409 } else { 200 };
                    assert_eq!(status, expected, "{case} {answer}");
                }
                Write::Close if is_gone => {
                    let uri = format!("/api/deals/{sale}");
                    let body = with_version(&router, &of_ana, &uri, closed_in_time()).await;
                    let (status, answer) =
                        call(&router, &of_ana, "POST", &format!("{uri}/close"), body).await;
                    assert_eq!(status, 409, "{case} {answer}");
                }
                Write::Close => closing_questions::close(&router, &of_ana, sale).await,
            }
        };
        let leaves = leave(&app, workspace_id, &leaver, leaver_id, version(&mine));
        let left = if leaves_first {
            one_behind_the_other(pool, leaves, writes).await.0
        } else {
            one_behind_the_other(pool, writes, leaves).await.1
        };
        let is_read_again = !leaves_first && !matches!(write, Write::Close);
        if is_read_again {
            assert!(
                matches!(left, Err(UseCaseError::Conflict(_))),
                "{case}: {left:?}"
            );
            let mine = preview(&router, &session, "").await;
            leave(&app, workspace_id, &leaver, leaver_id, version(&mine))
                .await
                .unwrap_or_else(|error| panic!("{case}, read again: {error}"));
        } else {
            left.unwrap_or_else(|error| panic!("{case}: {error}"));
        }
        let saved: String = sqlx::query_scalar(
            "SELECT CASE WHEN p.anonymized_at IS NOT NULL THEN 'emptied' \
             WHEN EXISTS (SELECT 1 FROM properties.owners WHERE contact_id = $2) THEN 'of the one that stays' \
             WHEN EXISTS (SELECT 1 FROM customers.closing_owners WHERE contact_id = $3) THEN 'sold' \
             ELSE 'as before' END FROM properties.properties p WHERE p.id = $1",
        )
        .bind(property)
        .bind(kept)
        .bind(rui)
        .fetch_one(pool)
        .await
        .unwrap();
        assert_eq!(
            saved,
            if is_gone { "as before" } else { expected },
            "{case}"
        );
        let ended: i64 =
            sqlx::query_scalar("SELECT count(*) FROM customers.departures WHERE member_id = $1")
                .bind(leaver_id)
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(ended, 1, "{case}");
    }
}

#[sqlx::test(migrations = false)]
async fn each_property_goes_waits_or_stays_by_its_side_and_its_people(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let (router, _) = open_to_agencies(&app);
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let rui = register(&router, &of_bia, "Rui Inventado", Some("me")).await;
    let sol = register(&router, &of_bia, "Sol Retida", Some("me")).await;
    let sale = closing_questions::sale_of(&router, &of_bia, sol).await;
    let proposal = json!({
        "deal_id": sale, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z", "text": "x",
    });
    create(&router, &of_bia, "/api/activities", proposal).await;
    // The codes go from 1 to 7 in this order.
    let goes = property_of(&pool, workspace_id, &[rui]).await;
    rental_of(&pool, workspace_id, rui).await;
    let rented = "SELECT property_id FROM properties.rentals";
    let rented: Uuid = sqlx::query_scalar(rented).fetch_one(&pool).await.unwrap();
    let waits = property_of(&pool, workspace_id, &[rui, sol]).await;
    let removed = property_of(&pool, workspace_id, &[]).await;
    let stays = property_of(&pool, workspace_id, &[sol]).await;
    let removed_there = property_of(&pool, workspace_id, &[]).await;
    let of_caio_only = property_of(&pool, workspace_id, &[rui]).await;
    for (property, side, captor) in [
        (goes, "captor", bia_id),
        (rented, "captor", bia_id),
        (waits, "captor", bia_id),
        (removed, "captor", bia_id),
        (stays, "agency", bia_id),
        (removed_there, "agency", bia_id),
        (of_caio_only, "captor", caio_id),
    ] {
        captured(&pool, property, side, captor).await;
    }
    for property in [removed, removed_there] {
        let remove = "UPDATE properties.properties SET deleted_at = now(), \
         removed_by_member_id = registered_by_member_id WHERE id = $1";
        run(&pool, remove, property).await;
    }

    let mine = preview(&router, &of_bia, "").await;
    let told = &mine["properties"];
    let ids = |group: &str| {
        let listed = told[group]["data"].as_array().unwrap().iter();
        let ids: Vec<Uuid> = listed
            .map(|one| one["id"].as_str().unwrap().parse().unwrap())
            .collect();
        assert_eq!(told[group]["total"], ids.len(), "{group}");
        ids
    };
    assert_eq!(ids("goes"), [rented, goes], "the rented one comes first");
    assert_eq!(told["goes"]["data"][0]["has_rental_in_force"], true);
    assert_eq!(ids("held"), [waits]);
    assert_eq!(ids("stays"), [stays]);
    assert_eq!(told["removed"], 1);
    assert_eq!(told["leaves_private_notes"], true);

    // What changed after the preview has to be read again.
    for (sql, id) in [
        (
            "UPDATE properties.properties SET version = 2 WHERE id = $1",
            goes,
        ),
        (
            "UPDATE properties.rentals SET version = version + 1 WHERE property_id = $1",
            rented,
        ),
        (
            "INSERT INTO properties.owners SELECT workspace_id, id, registered_by_member_id, id, now() \
             FROM properties.properties WHERE id = $1",
            stays,
        ),
    ] {
        let before = preview(&router, &of_bia, "").await;
        run(&pool, sql, id).await;
        let refused = leave(&app, workspace_id, &bia, bia_id, version(&before)).await;
        assert!(
            matches!(refused, Err(UseCaseError::Conflict(_))),
            "{sql}: {refused:?}"
        );
    }
    let asked = "INSERT INTO properties.side_requests (id, workspace_id, property_id, belongs_to, \
                 captor_member_id, requested_by_member_id, created_at) \
                 SELECT id, workspace_id, id, 'agency', captor_member_id, captor_member_id, now() \
                 FROM properties.properties WHERE id = $1";
    for property in [goes, waits, stays, of_caio_only] {
        run(&pool, asked, property).await;
    }
    // And what is of a colleague does not.
    let mine = preview(&router, &of_bia, "").await;
    let of_a_colleague = "UPDATE properties.properties SET version = 2 WHERE id = $1";
    run(&pool, of_a_colleague, of_caio_only).await;
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    assert_eq!(
        text(&pool, FATES).await,
        "1 t t t 3, 2 t t t 2, 3 t f t 2, 4 t f t 2, 5 f f f 2, 6 f f f 2, 7 f f t 2"
    );
    let requests = "SELECT string_agg(concat_ws(' ', p.code_number, r.status), ', ' ORDER BY p.code_number) \
                    FROM properties.side_requests r JOIN properties.properties p ON p.id = r.property_id";
    assert_eq!(
        text(&pool, requests).await,
        "1 cancelled, 3 cancelled, 5 cancelled, 7 open"
    );
    // What stays says when it lost who captured it.
    let lost = "SELECT string_agg(p.code_number::text, ' ' ORDER BY p.code_number) \
                FROM properties.history h JOIN properties.properties p ON p.id = h.property_id \
                WHERE h.kind = 'updated' AND h.sections = '{captor}'";
    assert_eq!(text(&pool, lost).await, "5 6");

    // Each side reads the same codes, and nothing else of them.
    let departure = text(&pool, "SELECT id::text FROM customers.departures").await;
    let left_with_her = bia.sign_in(&router).await;
    let mut pages = Vec::new();
    for (session, side) in [
        (&left_with_her, "departures"),
        (&of_ana, "member-departures"),
    ] {
        let uri = format!("/api/{side}/{departure}");
        let (status, page) = get_as(&router, session, &uri).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        pages.push(page["properties"].clone());
    }
    let agency = pages[1].as_array().unwrap();
    assert_eq!(agency.len(), 3);
    for (listed, expected) in agency.iter().zip([true, true, false]) {
        assert_eq!(listed["has_left"], expected);
        assert_eq!(listed.as_object().unwrap().len(), 2, "{listed}");
    }
    // Only who left is told what the property became in their account.
    let mut hers = agency.clone();
    for listed in &mut hers {
        listed["arrived_as"] = Value::Null;
    }
    assert_eq!(pages[0], json!(hers));

    // Only who manages is told which ones are without anyone.
    for (session, expected) in [(&of_ana, vec![stays.to_string()]), (&of_caio, vec![])] {
        let (_, listed) = get_as(&router, session, "/api/properties?without_captor=true").await;
        let listed = listed["data"].as_array().unwrap().iter();
        let listed: Vec<_> = listed.map(|one| one["id"].as_str().unwrap()).collect();
        assert_eq!(listed, expected);
    }

    // It would come back without a captor.
    let restore = format!("/api/properties/{removed}/restoration");
    let (status, answer) = call(&router, &of_ana, "POST", &restore, Value::Null).await;
    assert!(status == 404 || status == 409, "{status} {answer}");
    assert!(text(&pool, FATES).await.contains("4 t f t 2"));
    let still_removed =
        "SELECT count(*)::text FROM properties.properties WHERE deleted_at IS NOT NULL";
    assert_eq!(text(&pool, still_removed).await, "2");
}

#[sqlx::test(migrations = false)]
async fn who_captures_nothing_leaves_as_before(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let ana_id = member_of(&pool, &ana).await;
    let bia_id = member_of(&pool, &bia).await;
    let property = property_of(&pool, workspace_id, &[]).await;
    captured(&pool, property, "captor", ana_id).await;
    let mine = preview(&router, &of_bia, "").await;
    let none = json!({ "data": [], "total": 0 });
    assert_eq!(
        mine["properties"],
        json!({
            "goes": none, "held": none, "stays": none, "removed": 0, "leaves_private_notes": false,
        })
    );
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    assert_eq!(text(&pool, FATES).await, "1 f f t 1");
    let departed = "SELECT count(*)::text FROM properties.departure_properties";
    assert_eq!(text(&pool, departed).await, "0");
}

#[derive(Clone, Copy, Debug)]
enum Sent {
    Edit,
    Photo,
    File,
    /// By who leaves: nobody else chooses the owners of their own property.
    Owner,
    Rental,
    Correction,
    Ending,
    Signer,
}

/// Saved before the departure, it goes only after who leaves reads it. After the departure, nothing is saved.
async fn sent_meanwhile(pool: &PgPool, sent: Sent) {
    let app = app_role_pool(pool).await;
    let (router, storage) = open_to_agencies(&app);
    let (workspace_id, [ana, bia, caio]) = agency(pool).await;
    let of_ana = ana.sign_in(&router).await;
    for (leaver, leaves_first) in [(bia, true), (caio, false)] {
        let case = format!("{sent:?}, departure first: {leaves_first}");
        let session = leaver.sign_in(&router).await;
        let leaver_id = member_of(pool, &leaver).await;
        let rui = register(&router, &session, "Rui Inventado", Some("me")).await;
        let property = property_of(pool, workspace_id, &[rui]).await;
        captured(pool, property, "captor", leaver_id).await;
        let for_rent = "UPDATE properties.properties SET purpose = 'sale_and_rent' WHERE id = $1";
        run(pool, for_rent, property).await;
        let nina = register(&router, &session, "Nina Inventada", Some("me")).await;
        let one = format!("/api/properties/{property}");
        let terms = json!({
            "kind": "residential", "landlord_ids": [rui], "tenant_ids": [nina],
            "starts_on": "2026-01-01", "has_no_end": true, "rent_cents": 250_000, "due_day": 5,
        });
        let rents = async || {
            let uri = format!("{one}/rentals?action_id={}", Uuid::now_v7());
            let body = json!({ "property_version": 1, "terms": terms });
            call(&router, &of_ana, "POST", &uri, body).await
        };
        let mut rental = String::new();
        if let Sent::Correction | Sent::Ending = sent {
            let rented = rents().await;
            assert_eq!(rented.0, 201, "{case} {}", rented.1);
            let id = rented.1["data"]["id"].as_str().unwrap();
            rental = format!("{one}/rentals/{id}");
        }
        let trace = async || {
            let trace: (i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
                "SELECT (SELECT count(*) FROM properties.photos), \
                 (SELECT count(*) FROM properties.documents), \
                 (SELECT count(*) FROM properties.properties WHERE private_notes = 'Outra chave'), \
                 (SELECT count(*) FROM properties.owners), \
                 (SELECT count(*) FROM properties.rental_parties), \
                 (SELECT count(*) FROM properties.rentals WHERE due_day = 6), \
                 (SELECT count(*) FROM properties.rentals WHERE ended_on IS NOT NULL), \
                 (SELECT count(*) FROM properties.authorization_signers)",
            )
            .fetch_one(pool)
            .await
            .unwrap();
            let photos = storage.list(workspace_id, "property-photos").await.unwrap();
            let files = storage
                .list(workspace_id, "property-documents")
                .await
                .unwrap();
            let signed = storage.list(workspace_id, "property-authorizations");
            (
                trace,
                photos.len(),
                files.len(),
                signed.await.unwrap().len(),
            )
        };
        let before = trace().await;
        let mine = preview(&router, &session, "").await;
        let writes = async {
            let key = Uuid::now_v7();
            match sent {
                Sent::Edit => {
                    let body = json!({ "version": 1, "private_notes": "Outra chave" });
                    call(&router, &of_ana, "PATCH", &one, body).await
                }
                Sent::Photo => {
                    let uri = format!("{one}/photos?action_id={key}&batch_id={key}&place=1");
                    let sent = upload(&router, &of_ana, ("POST", &uri), JPG.to_vec()).await;
                    (sent.0, sent.1)
                }
                Sent::File => {
                    let uri = format!("{one}/documents?kind=other");
                    let sent = upload(&router, &of_ana, ("POST", &uri), PDF.to_vec()).await;
                    (sent.0, sent.1)
                }
                Sent::Owner => {
                    let body = json!({ "version": 1, "contact_ids": [rui, nina] });
                    call(&router, &session, "PUT", &format!("{one}/owners"), body).await
                }
                Sent::Rental => rents().await,
                Sent::Correction => {
                    let mut terms = terms.clone();
                    terms["due_day"] = json!(6);
                    let body = json!({ "version": 1, "terms": terms });
                    call(&router, &of_ana, "PUT", &rental, body).await
                }
                Sent::Ending => {
                    let body = json!({ "version": 1, "ended_on": "2026-03-01" });
                    call(&router, &of_ana, "POST", &format!("{rental}/ending"), body).await
                }
                Sent::Signer => {
                    let property = property.to_string();
                    try_to_give(&router, &of_ana, &property, &[&rui.to_string()]).await
                }
            }
        };
        let leaves = leave(&app, workspace_id, &leaver, leaver_id, version(&mine));
        if leaves_first {
            let (left, written) = one_behind_the_other(pool, leaves, writes).await;
            left.unwrap_or_else(|error| panic!("{case}: {error}"));
            let expected = match sent {
                Sent::Edit | Sent::Photo | Sent::File | Sent::Correction | Sent::Ending => 404,
                Sent::Owner => 403,
                // Its people come before the property, and are not there any more.
                Sent::Rental | Sent::Signer => 422,
            };
            assert_eq!(written.0, expected, "{case} {}", written.1);
            assert_eq!(trace().await, before, "{case}");
            continue;
        }
        let (written, left) = one_behind_the_other(pool, writes, leaves).await;
        assert!(written.0 < 300, "{case} {written:?}");
        assert!(
            matches!(left, Err(UseCaseError::Conflict(_))),
            "{case}: {left:?}"
        );
        assert_ne!(trace().await, before, "{case}");
        let saved = trace().await;
        let mine = preview(&router, &session, "").await;
        leave(&app, workspace_id, &leaver, leaver_id, version(&mine))
            .await
            .unwrap();
        assert_eq!(trace().await, saved, "it goes with what was saved: {case}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_an_edit_of_its_property_wait_for_each_other(pool: PgPool) {
    sent_meanwhile(&pool, Sent::Edit).await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_new_owner_of_its_property_wait_for_each_other(pool: PgPool) {
    sent_meanwhile(&pool, Sent::Owner).await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_rental_of_its_property_wait_for_each_other(pool: PgPool) {
    sent_meanwhile(&pool, Sent::Rental).await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_correction_of_a_rental_wait_for_each_other(pool: PgPool) {
    sent_meanwhile(&pool, Sent::Correction).await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_the_end_of_a_rental_wait_for_each_other(pool: PgPool) {
    sent_meanwhile(&pool, Sent::Ending).await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_new_authorization_wait_for_each_other(pool: PgPool) {
    sent_meanwhile(&pool, Sent::Signer).await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_photo_of_its_property_wait_for_each_other(pool: PgPool) {
    sent_meanwhile(&pool, Sent::Photo).await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_file_of_its_property_wait_for_each_other(pool: PgPool) {
    sent_meanwhile(&pool, Sent::File).await;
}

#[derive(Clone, Copy, Debug)]
enum Capturing {
    Registers,
    Receives,
    GivesUp,
}

/// Whoever leaves captures nothing afterwards, and leaves only after reading what they capture now.
async fn captured_meanwhile(pool: &PgPool, capturing: Capturing) {
    let app = app_role_pool(pool).await;
    let (router, _) = open_to_agencies(&app);
    let (workspace_id, [ana, bia, caio]) = agency(pool).await;
    let of_ana = ana.sign_in(&router).await;
    let ana_id = member_of(pool, &ana).await;
    for (leaver, leaves_first) in [(bia, true), (caio, false)] {
        let case = format!("{capturing:?}, departure first: {leaves_first}");
        let session = leaver.sign_in(&router).await;
        let leaver_id = member_of(pool, &leaver).await;
        let property = property_of(pool, workspace_id, &[]).await;
        let (before, after) = match capturing {
            Capturing::Registers => (ana_id, ana_id),
            Capturing::Receives => (ana_id, leaver_id),
            Capturing::GivesUp => (leaver_id, ana_id),
        };
        captured(pool, property, "agency", before).await;
        let captor = async || {
            let captor = "SELECT captor_member_id FROM properties.properties WHERE id = $1";
            let captor = sqlx::query_scalar::<_, Option<Uuid>>(captor).bind(property);
            captor.fetch_one(pool).await.unwrap()
        };
        let total = async || text(pool, "SELECT count(*)::text FROM properties.properties").await;
        let existing = total().await;
        // The version, the history and the audit.
        let marks = async || {
            let marks = "SELECT concat_ws(' ', version, \
                         (SELECT count(*) FROM properties.history WHERE property_id = $1), \
                         (SELECT count(*) FROM kernel.outbox WHERE payload::text LIKE '%' || $1::text || '%')) \
                         FROM properties.properties WHERE id = $1";
            let marks = sqlx::query_scalar::<_, String>(marks).bind(property);
            marks.fetch_one(pool).await.unwrap()
        };
        let unwritten = marks().await;
        let mine = preview(&router, &session, "").await;
        let writes = async {
            if let Capturing::Registers = capturing {
                let mut new = body();
                new["belongs_to"] = json!("captor");
                return call(&router, &session, "POST", "/api/properties", new).await;
            }
            let uri = format!("/api/properties/{property}/captor");
            let given = json!({ "version": 1, "member_id": after });
            call(&router, &of_ana, "PUT", &uri, given).await
        };
        let leaves = leave(&app, workspace_id, &leaver, leaver_id, version(&mine));
        if leaves_first {
            let (left, written) = one_behind_the_other(pool, leaves, writes).await;
            left.unwrap_or_else(|error| panic!("{case}: {error}"));
            let (status, holder) = match capturing {
                Capturing::Registers => (403, Some(ana_id)),
                Capturing::Receives => (409, Some(ana_id)),
                Capturing::GivesUp => (409, None),
            };
            assert_eq!(written.0, status, "{case} {}", written.1);
            assert_eq!(
                (total().await, captor().await),
                (existing, holder),
                "{case}"
            );
            if let Capturing::Receives = capturing {
                assert_eq!(written.1["error"]["code"], "conflict", "{case}");
                assert_eq!(marks().await, unwritten, "{case}");
            }
            continue;
        }
        let (written, left) = one_behind_the_other(pool, writes, leaves).await;
        assert!(written.0 < 300, "{case} {written:?}");
        assert!(
            matches!(left, Err(UseCaseError::Conflict(_))),
            "{case}: {left:?}"
        );
        assert_eq!(captor().await, Some(after), "{case}");
        let mine = preview(&router, &session, "").await;
        leave(&app, workspace_id, &leaver, leaver_id, version(&mine))
            .await
            .unwrap();
        let holder = Some(after).filter(|holder| *holder != leaver_id);
        assert_eq!(captor().await, holder, "{case}");
        let of_who_left = "SELECT count(*)::text FROM properties.properties p \
                           JOIN customers.departures d ON d.member_id = p.captor_member_id \
                           WHERE p.transferred_at IS NULL";
        assert_eq!(text(pool, of_who_left).await, "0", "{case}");
        let gone =
            "SELECT count(*)::text FROM properties.properties WHERE transferred_at IS NOT NULL";
        let expected = match capturing {
            Capturing::Registers => "1",
            Capturing::Receives | Capturing::GivesUp => "0",
        };
        assert_eq!(text(pool, gone).await, expected, "{case}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_registration_wait_for_each_other(pool: PgPool) {
    captured_meanwhile(&pool, Capturing::Registers).await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_property_given_to_who_leaves_wait_for_each_other(pool: PgPool) {
    captured_meanwhile(&pool, Capturing::Receives).await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_property_taken_from_who_leaves_wait_for_each_other(pool: PgPool) {
    captured_meanwhile(&pool, Capturing::GivesUp).await;
}

/// Who leaves asked, and who manages the agency accepts at that moment.
async fn changes_side_meanwhile(pool: PgPool, side: &str, to: &str) {
    let app = app_role_pool(&pool).await;
    let (router, _) = open_to_agencies(&app);
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    for (leaver, leaves_first) in [(bia, true), (caio, false)] {
        let case = format!("to {to}, departure first: {leaves_first}");
        let session = leaver.sign_in(&router).await;
        let leaver_id = member_of(&pool, &leaver).await;
        let property = property_of(&pool, workspace_id, &[]).await;
        captured(&pool, property, side, leaver_id).await;
        let uri = format!("/api/properties/{property}/side-requests");
        let asked = call(&router, &session, "POST", &uri, json!({ "belongs_to": to })).await;
        assert_eq!(asked.0, 201, "{case} {}", asked.1);
        let accept = format!("{uri}/{}/accept", asked.1["data"]["id"].as_str().unwrap());
        // The side, whether it left, and how the request ended.
        let result = async || -> String {
            let result = "SELECT concat_ws(' ', p.belongs_to, p.transferred_at IS NOT NULL, r.status) \
                          FROM properties.properties p JOIN properties.side_requests r ON r.property_id = p.id \
                          WHERE p.id = $1";
            let result = sqlx::query_scalar(result).bind(property);
            result.fetch_one(&pool).await.unwrap()
        };
        let left = |side: &str| if side == "captor" { "t" } else { "f" };
        let mine = preview(&router, &session, "").await;
        let accepts = call(&router, &of_ana, "POST", &accept, Value::Null);
        let leaves = leave(&app, workspace_id, &leaver, leaver_id, version(&mine));
        if leaves_first {
            let (gone, accepted) = one_behind_the_other(&pool, leaves, accepts).await;
            gone.unwrap_or_else(|error| panic!("{case}: {error}"));
            assert_eq!(accepted.0, 409, "{case} {}", accepted.1);
            let expected = format!("{side} {} cancelled", left(side));
            assert_eq!(result().await, expected, "{case}");
            continue;
        }
        let (accepted, gone) = one_behind_the_other(&pool, accepts, leaves).await;
        assert_eq!(accepted.0, 200, "{case} {}", accepted.1);
        assert!(
            matches!(gone, Err(UseCaseError::Conflict(_))),
            "{case}: {gone:?}"
        );
        assert_eq!(result().await, format!("{to} f accepted"), "{case}");
        let mine = preview(&router, &session, "").await;
        leave(&app, workspace_id, &leaver, leaver_id, version(&mine))
            .await
            .unwrap();
        let expected = format!("{to} {} accepted", left(to));
        assert_eq!(result().await, expected, "{case}");
    }
}

/// Who manages the agency asks at that moment: no request stays open about who left.
async fn asked_meanwhile(pool: PgPool, side: &str, to: &str, refused: u16) {
    let app = app_role_pool(&pool).await;
    let (router, _) = open_to_agencies(&app);
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    for (leaver, leaves_first) in [(bia, true), (caio, false)] {
        let case = format!("to {to}, departure first: {leaves_first}");
        let session = leaver.sign_in(&router).await;
        let leaver_id = member_of(&pool, &leaver).await;
        let property = property_of(&pool, workspace_id, &[]).await;
        captured(&pool, property, side, leaver_id).await;
        let mine = preview(&router, &session, "").await;
        let uri = format!("/api/properties/{property}/side-requests");
        let asks = call(&router, &of_ana, "POST", &uri, json!({ "belongs_to": to }));
        let leaves = leave(&app, workspace_id, &leaver, leaver_id, version(&mine));
        let (asked, left) = if leaves_first {
            let (left, asked) = one_behind_the_other(&pool, leaves, asks).await;
            (asked, left)
        } else {
            one_behind_the_other(&pool, asks, leaves).await
        };
        left.unwrap_or_else(|error| panic!("{case}: {error}"));
        let (status, expected) = if leaves_first {
            (refused, "")
        } else {
            (201, "cancelled")
        };
        assert_eq!(asked.0, status, "{case} {}", asked.1);
        let requests = "SELECT coalesce(string_agg(status, ' '), '') FROM properties.side_requests \
                        WHERE property_id = $1";
        let requests = sqlx::query_scalar::<_, String>(requests).bind(property);
        let requests = requests.fetch_one(&pool).await.unwrap();
        assert_eq!(requests, expected, "{case}");
    }
}

/// It left, so it does not exist any more.
#[sqlx::test(migrations = false)]
async fn a_departure_and_a_request_for_a_property_of_the_broker_wait_for_each_other(pool: PgPool) {
    asked_meanwhile(pool, "captor", "agency", 404).await;
}

/// It stays, without who captured it.
#[sqlx::test(migrations = false)]
async fn a_departure_and_a_request_for_a_property_of_the_agency_wait_for_each_other(pool: PgPool) {
    asked_meanwhile(pool, "agency", "captor", 409).await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_property_that_becomes_of_the_agency_wait_for_each_other(pool: PgPool) {
    changes_side_meanwhile(pool, "captor", "agency").await;
}

#[sqlx::test(migrations = false)]
async fn a_departure_and_a_property_that_becomes_of_the_broker_wait_for_each_other(pool: PgPool) {
    changes_side_meanwhile(pool, "agency", "captor").await;
}

/// Nobody has to confirm again because of a photo that was only waiting for the routine, and the one of a property
/// that already left is finished too.
#[sqlx::test(migrations = false)]
async fn a_photo_is_finished_before_and_after_the_departure(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let (router, storage) = open_to_agencies(&app);
    let (workspace_id, [_, bia, caio]) = agency(&pool).await;
    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let mut customers = customers_context(&app, &auth);
    customers.storage = storage;
    let finish = async || {
        let context = properties_context(app.clone(), &auth, &customers, roomy());
        let routine = tokio::spawn(::properties::prepare_photos(context));
        let waiting = "SELECT count(*)::text FROM properties.photos WHERE status = 'preparing'";
        for _ in 0..500 {
            if text(&pool, waiting).await == "0" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        routine.abort();
        assert_eq!(
            text(&pool, waiting).await,
            "0",
            "the photo was not finished"
        );
    };
    for (leaver, is_finished_first) in [(bia, true), (caio, false)] {
        let session = leaver.sign_in(&router).await;
        let leaver_id = member_of(&pool, &leaver).await;
        let property = property_of(&pool, workspace_id, &[]).await;
        captured(&pool, property, "captor", leaver_id).await;
        let key = Uuid::now_v7();
        let uri =
            format!("/api/properties/{property}/photos?action_id={key}&batch_id={key}&place=1");
        let sent = upload(&router, &session, ("POST", &uri), JPG.to_vec()).await;
        assert!(sent.0 < 300, "{sent:?}");
        let mine = preview(&router, &session, "").await;
        if is_finished_first {
            finish().await;
        }
        leave(&app, workspace_id, &leaver, leaver_id, version(&mine))
            .await
            .unwrap();
        if !is_finished_first {
            finish().await;
        }
    }
    let photos = "SELECT count(*)::text FROM properties.photos";
    assert_eq!(text(&pool, photos).await, "2");
}

/// One captures what a customer of the other owns, so each holds a property of both.
#[sqlx::test(migrations = false)]
async fn two_departures_that_share_properties_wait_for_each_other(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [_, bia, caio]) = agency(&pool).await;
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let rui = register(&router, &of_bia, "Rui Inventado", Some("me")).await;
    let lia = register(&router, &of_caio, "Lia Inventada", Some("me")).await;
    for (owner, captor) in [(lia, bia_id), (rui, caio_id)] {
        let property = property_of(&pool, workspace_id, &[owner]).await;
        captured(&pool, property, "captor", captor).await;
    }
    let one = preview(&router, &of_bia, "").await;
    let other = preview(&router, &of_caio, "").await;
    let (first, second) = one_behind_the_other(
        &pool,
        leave(&app, workspace_id, &bia, bia_id, version(&one)),
        leave(&app, workspace_id, &caio, caio_id, version(&other)),
    )
    .await;
    first.unwrap();
    second.unwrap();
    assert_eq!(text(&pool, FATES).await, "1 t t t 2, 2 t t t 2");
}

/// Bia left with one held customer in each sale, and with a property of hers that they own.
struct Waiting {
    pool: PgPool,
    app: PgPool,
    router: Router,
    workspace_id: Uuid,
    bia: Person,
    of_ana: String,
    owners: Vec<Uuid>,
    sales: Vec<Uuid>,
    property: Uuid,
}

impl Waiting {
    async fn begin(pool: PgPool, how_many: usize) -> Self {
        let app = app_role_pool(&pool).await;
        let router = router(app.clone());
        let (workspace_id, people) = agency(&pool).await;
        let of_bia = people[1].sign_in(&router).await;
        let (mut owners, mut sales) = (Vec::new(), Vec::new());
        for number in ["52998224725", "11144477735"].into_iter().take(how_many) {
            let owner = closing_questions::complete(&router, &of_bia, number).await;
            sales.push(closing_questions::sale_of(&router, &of_bia, owner).await);
            owners.push(owner);
        }
        // Nobody holds this one, and the property waits for the others.
        let free = register(&router, &of_bia, "Rui Livre", Some("me")).await;
        let property = property_of(&pool, workspace_id, &[&owners[..], &[free]].concat()).await;
        captured(
            &pool,
            property,
            "captor",
            member_of(&pool, &people[1]).await,
        )
        .await;
        let account = (workspace_id, &people);
        let of_ana = leave_holding(&pool, (&router, &app), account, &sales).await;
        assert_eq!(text(&pool, FATES).await, "1 t f t 2");
        let [_, bia, _] = people;
        Self {
            pool,
            app,
            router,
            workspace_id,
            bia,
            of_ana,
            owners,
            sales,
            property,
        }
    }

    async fn ends(&self, sale: Uuid, how: &str, confirms: bool) -> (u16, Value) {
        let uri = format!("/api/deals/{sale}");
        let mut body = match how {
            "close" => closed_in_time(),
            "lose" => json!({ "reason": "gave_up" }),
            _ => json!({}),
        };
        body["confirms_customer_leaves"] = json!(true);
        body["confirms_deal_leaves"] = json!(true);
        body["confirms_property_leaves"] = json!(confirms);
        let body = with_version(&self.router, &self.of_ana, &uri, body).await;
        call(
            &self.router,
            &self.of_ana,
            "POST",
            &format!("{uri}/{how}"),
            body,
        )
        .await
    }

    async fn told(&self, sale: Uuid) -> Value {
        let (_, read) = get_as(&self.router, &self.of_ana, &format!("/api/deals/{sale}")).await;
        read["data"]["hold"]["property_leaves"].clone()
    }

    /// The last end takes the property, and nothing is saved before the reader confirms it.
    async fn takes_the_property(&self, sale: Uuid, how: &str) {
        assert_eq!(self.told(sale).await, json!(true));
        let before = snapshot(&self.pool).await;
        let (status, answer) = self.ends(sale, how, false).await;
        assert_eq!(
            (status, &answer["error"]["field"]),
            (422, &json!("confirms_property_leaves")),
            "{answer}"
        );
        assert!(!answer.to_string().contains("Casa Inventada"), "{answer}");
        assert_eq!(snapshot(&self.pool).await, before);
        assert_eq!(text(&self.pool, FATES).await, "1 t f t 2");
        let (status, answer) = self.ends(sale, how, true).await;
        assert!(status < 300, "{how} {answer}");
        assert_eq!(text(&self.pool, FATES).await, "1 t t t 3");
    }

    async fn sells(&self, sale: Uuid, property: Uuid) {
        let sold = sqlx::query("UPDATE customers.deals SET property_id = $1 WHERE id = $2");
        let sold = sold.bind(property).bind(sale).execute(&self.pool);
        assert_eq!(sold.await.unwrap().rows_affected(), 1);
    }

    async fn recorded(&self) -> String {
        let recorded = "SELECT count(*)::text FROM customers.closing_owners";
        text(&self.pool, recorded).await
    }

    async fn page(&self) -> Value {
        let departure = text(&self.pool, "SELECT id::text FROM customers.departures").await;
        let session = self.bia.sign_in(&self.router).await;
        let (_, page) = get_as(
            &self.router,
            &session,
            &format!("/api/departures/{departure}"),
        )
        .await;
        page["properties"].clone()
    }
}

async fn waits_for_the_last_owner(pool: PgPool, how: &str) {
    let waiting = Waiting::begin(pool, 2).await;
    let [one, last] = waiting.sales[..] else {
        panic!("two sales")
    };
    assert_eq!(waiting.told(one).await, json!(false));
    let (status, answer) = waiting.ends(one, how, false).await;
    assert!(status < 300, "{how} {answer}");
    assert_eq!(text(&waiting.pool, FATES).await, "1 t f t 2");
    assert_eq!(waiting.page().await[0]["has_left"], false);
    waiting.takes_the_property(last, how).await;
    assert_eq!(waiting.page().await[0]["has_left"], true);
    let audited = "SELECT count(*)::text FROM kernel.outbox \
        WHERE payload ->> 'entity' = 'property' AND payload::text LIKE '%\"left\"%'";
    assert_eq!(text(&waiting.pool, audited).await, "1");
}

#[sqlx::test(migrations = false)]
async fn a_property_leaves_when_the_last_of_its_held_owners_closes(pool: PgPool) {
    waits_for_the_last_owner(pool, "close").await;
}

#[sqlx::test(migrations = false)]
async fn a_property_leaves_when_the_last_of_its_held_owners_loses(pool: PgPool) {
    waits_for_the_last_owner(pool, "lose").await;
}

#[sqlx::test(migrations = false)]
async fn a_property_leaves_when_the_last_of_its_held_owners_is_released(pool: PgPool) {
    waits_for_the_last_owner(pool, "release").await;
}

/// Nobody is there to confirm, and the two terms end in the same run.
#[sqlx::test(migrations = false)]
async fn a_property_leaves_with_the_end_of_the_term(pool: PgPool) {
    let waiting = Waiting::begin(pool, 2).await;
    let departure = "SELECT id::text FROM customers.departures";
    let departure = text(&waiting.pool, departure).await.parse().unwrap();
    let auth = auth_context(waiting.app.clone(), Arc::default(), Arc::default());
    let holds = customers::departure_holds(&customers_context(&waiting.app, &auth));
    let tomorrow = clock::now() + Duration::from_secs(24 * 3600);
    for (sale, expected) in waiting.sales.iter().zip(["1 t f t 2", "1 t t t 3"]) {
        hold_until(&waiting.pool, departure, *sale, 0).await;
        holds.handle(tomorrow).await.unwrap();
        assert_eq!(text(&waiting.pool, FATES).await, expected);
    }
}

/// Erased while the property waited, the only one held is nobody who could leave: the property still goes.
#[sqlx::test(migrations = false)]
async fn a_property_whose_only_held_owner_was_erased_still_leaves(pool: PgPool) {
    let waiting = Waiting::begin(pool, 1).await;
    let erase =
        "UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() WHERE id = $1";
    run(&waiting.pool, erase, waiting.owners[0]).await;
    waiting
        .takes_the_property(waiting.sales[0], "release")
        .await;
    let left = "SELECT count(left_at)::text FROM customers.departure_contacts WHERE contact_id IN \
        (SELECT id FROM customers.contacts WHERE anonymized_at IS NOT NULL)";
    assert_eq!(text(&waiting.pool, left).await, "0", "and no customer did");
}

/// Emptied, it has nobody in it, and would wait for ever.
#[sqlx::test(migrations = false)]
async fn a_property_emptied_while_it_waited_leaves_too(pool: PgPool) {
    let waiting = Waiting::begin(pool, 1).await;
    for sql in [
        "DELETE FROM properties.owners WHERE property_id = $1 AND contact_id IN \
         (SELECT contact_id FROM customers.departure_contacts WHERE left_at IS NOT NULL)",
        "DELETE FROM properties.owners WHERE property_id = $1",
    ] {
        run(&waiting.pool, sql, waiting.property).await;
    }
    waiting
        .takes_the_property(waiting.sales[0], "release")
        .await;
}

/// The owners are recorded for the 5 years, and then it goes. Of one that already left there is nobody to record.
#[sqlx::test(migrations = false)]
async fn a_sale_of_the_property_that_waits_records_its_owners_and_then_it_leaves(pool: PgPool) {
    let waiting = Waiting::begin(pool, 1).await;
    waiting.sells(waiting.sales[0], waiting.property).await;
    waiting.takes_the_property(waiting.sales[0], "close").await;
    assert_eq!(waiting.recorded().await, "2");

    let Waiting { router, of_ana, .. } = &waiting;
    let buyer = buyer(router, of_ana, "39053344705").await;
    let later = closing_questions::sale_of(router, of_ana, buyer).await;
    waiting.sells(later, waiting.property).await;
    closing_questions::close(router, of_ana, later).await;
    assert_eq!(waiting.recorded().await, "2");
}

/// The request, whether it asks about a closing, until when the data is kept, and whether its customer left.
const REQUEST: &str = "SELECT concat_ws(' ', status, question_since IS NOT NULL, \
    coalesce(retained_until::text, '-'), departed_at IS NOT NULL) FROM customers.erasure_requests";

/// The second owner is only in the second sale, and the first one sells the property.
async fn asks_about_an_owner_who_leaves(pool: PgPool, keeps_data: bool) {
    let waiting = Waiting::begin(pool, 2).await;
    let Waiting {
        pool,
        app,
        router,
        of_ana,
        ..
    } = &waiting;
    let ([_, owner], [first, second]) = (&waiting.owners[..], &waiting.sales[..]) else {
        panic!("two owners and two sales")
    };
    waiting.sells(*first, waiting.property).await;
    let request = closing_questions::ask(router, of_ana, *owner).await;
    assert_eq!(text(pool, REQUEST).await, "open f - f");

    let (status, closed) = waiting.ends(*first, "close", false).await;
    assert_eq!(status, 200, "{closed}");
    for id in [&request, owner] {
        assert!(!closed.to_string().contains(&id.to_string()), "{closed}");
    }
    assert_eq!(waiting.recorded().await, "3");
    assert_eq!(text(pool, REQUEST).await, "open t - f");
    assert_eq!(text(pool, FATES).await, "1 t f t 2");
    waiting.takes_the_property(*second, "lose").await;
    assert_eq!(text(pool, REQUEST).await, "open t - t");

    // The customers have their copy, and what still holds the request is the property.
    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let context = customers_context(app, &auth);
    let copies = customers::departure_copies(&context);
    copies.handle(clock::now()).await.unwrap();
    let copied = "SELECT count(*)::text FROM customers.departure_packages";
    assert_eq!(text(pool, copied).await, "3");
    // The first run only reminds who answers.
    for days in [40, 41] {
        days_later(app, days).await;
        assert_eq!(text(pool, REQUEST).await, "open t - t", "{days}");
    }
    assert!(!closing_questions::is_erased(pool, *owner).await);

    let asked = closing_questions::read(router, of_ana).await;
    let mut body = json!({
        "keeps_data": keeps_data, "closing_ids": closing_questions::unanswered(&asked),
    });
    if !keeps_data {
        body["current_password"] = json!(PASSWORD);
    }
    let answered = closing_questions::answer(router, of_ana, request, body).await;
    assert_eq!(answered.0, 204, "{}", answered.1);
    let expected = match keeps_data {
        true => "open f 2031-01-10 t",
        false => "open f - t",
    };
    // At once, also before the last day to contest: who left contests nothing.
    let ahead = "SELECT (contest_until > current_date)::text FROM customers.erasure_requests";
    assert_eq!(text(pool, ahead).await, "true");
    assert_eq!(text(pool, REQUEST).await, expected);
    days_later(app, 42).await;
    assert_eq!(text(pool, REQUEST).await, expected);
    assert!(!closing_questions::is_erased(pool, *owner).await);

    let copies = customers::departure_property_copies(&context);
    copies.handle(clock::now()).await.unwrap();
    let copied = "SELECT count(*)::text FROM properties.departure_packages";
    assert_eq!(text(pool, copied).await, "1");
    if keeps_data {
        // Now only the yes holds it.
        days_later(app, 43).await;
        assert_eq!(text(pool, REQUEST).await, expected);
        assert!(!closing_questions::is_erased(pool, *owner).await);

        closing_questions::reopen(router, of_ana, *first).await;
        assert_eq!(text(pool, REQUEST).await, "open f - t");
        closing_questions::close(router, of_ana, *first).await;
        assert_eq!(waiting.recorded().await, "3");
        assert_eq!(text(pool, REQUEST).await, "open f - t");
    }
    let left = "SELECT count(transferred_at)::text FROM customers.contacts";
    assert_eq!(text(pool, left).await, "3");
    assert_eq!(text(pool, FATES).await, "1 t t t 3");

    days_later(app, 44).await;
    assert_eq!(text(pool, REQUEST).await, "applied f - t");
    assert!(closing_questions::is_erased(pool, *owner).await);
}

#[sqlx::test(migrations = false)]
async fn a_sale_asks_about_an_owner_who_then_leaves_with_the_property(pool: PgPool) {
    asks_about_an_owner_who_leaves(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn a_no_about_an_owner_who_left_still_waits_for_the_copy_of_the_property(pool: PgPool) {
    asks_about_an_owner_who_leaves(pool, false).await;
}

/// In two statements it would hold one that waits and then ask for the one it sells, which comes before.
#[sqlx::test(migrations = false)]
async fn a_closing_locks_the_one_it_sells_and_the_ones_that_wait_at_once_and_by_id(pool: PgPool) {
    let waiting = Waiting::begin(pool, 1).await;
    let Waiting { pool, .. } = &waiting;
    let sold = property_of(pool, waiting.workspace_id, &[]).await;
    waiting.sells(waiting.sales[0], sold).await;
    let last = property_of(pool, waiting.workspace_id, &[waiting.owners[0]]).await;
    let bia_id = member_of(pool, &waiting.bia).await;
    captured(pool, last, "captor", bia_id).await;
    for sql in [
        "UPDATE properties.properties SET leaving_since = now() WHERE id = $1",
        "INSERT INTO properties.departure_properties SELECT p.workspace_id, e.id, p.id, NULL \
         FROM properties.properties p, customers.departures e WHERE p.id = $1",
    ] {
        run(pool, sql, last).await;
    }
    let all = [waiting.property, sold, last];
    for (place, property) in all.iter().enumerate() {
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM properties.properties WHERE id = $1 FOR UPDATE")
            .bind(property)
            .execute(&mut *held)
            .await
            .unwrap();
        let look = async {
            wait_for_a_lock(pool).await;
            let free = free(pool).await;
            held.commit().await.unwrap();
            free
        };
        // Without the confirmation nothing is saved, so the next place finds the same.
        let (ended, free) = tokio::join!(waiting.ends(waiting.sales[0], "close", false), look);
        assert_eq!(ended.0, 422, "{}", ended.1);
        assert_eq!(free, all[place + 1..], "{place}");
    }
}

/// Each one held an owner of the property, and neither leaves it to the other.
#[sqlx::test(migrations = false)]
async fn a_property_leaves_when_the_deals_of_its_two_held_owners_end_at_once(pool: PgPool) {
    let waiting = Waiting::begin(pool, 2).await;
    let [one, other] = waiting.sales[..] else {
        panic!("two sales")
    };
    let (first, second) = one_behind_the_other(
        &waiting.pool,
        waiting.ends(one, "release", true),
        waiting.ends(other, "release", true),
    )
    .await;
    assert_eq!((first.0, second.0), (204, 204), "{} {}", first.1, second.1);
    assert_eq!(text(&waiting.pool, FATES).await, "1 t t t 3");
}

/// Bia and Caio left. The deal that holds the owner of a property of one sells the property of the other.
#[sqlx::test(migrations = false)]
async fn two_closings_that_sell_what_the_other_lets_go_wait_for_each_other(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_ana = people[0].sign_in(&router).await;
    let (mut sales, mut properties) = (Vec::new(), Vec::new());
    for (person, number) in people[1..].iter().zip(["52998224725", "11144477735"]) {
        let session = person.sign_in(&router).await;
        let owner = closing_questions::complete(&router, &session, number).await;
        let sale = closing_questions::sale_of(&router, &session, owner).await;
        let proposal = json!({
            "deal_id": sale, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z", "text": "x",
        });
        create(&router, &session, "/api/activities", proposal).await;
        let property = property_of(&pool, workspace_id, &[owner]).await;
        let member_id = member_of(&pool, person).await;
        captured(&pool, property, "captor", member_id).await;
        let mine = preview(&router, &session, "").await;
        leave(&app, workspace_id, person, member_id, version(&mine))
            .await
            .unwrap();
        sales.push(sale);
        properties.push(property);
    }
    for (sale, property) in sales.iter().zip(properties.iter().rev()) {
        sqlx::query("UPDATE customers.deals SET property_id = $1 WHERE id = $2")
            .bind(property)
            .bind(sale)
            .execute(&pool)
            .await
            .unwrap();
    }
    let close = async |sale: Uuid| {
        let uri = format!("/api/deals/{sale}");
        let mut body = closed_in_time();
        body["confirms_property_leaves"] = json!(true);
        let body = with_version(&router, &of_ana, &uri, body).await;
        call(&router, &of_ana, "POST", &format!("{uri}/close"), body).await
    };
    let (first, second) = one_behind_the_other(&pool, close(sales[0]), close(sales[1])).await;
    assert_eq!(first.0, 200, "{}", first.1);
    // The property it sells left with the first one, after it had read who owned it.
    assert_eq!(second.0, 409, "{}", second.1);
    let (status, answer) = close(sales[1]).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(text(&pool, FATES).await, "1 t t t 3, 2 t t t 3");
}
