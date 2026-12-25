//! Who is erased from the copies of properties on the way, and what else an arrival never breaks.

use sqlx::Row;

use super::super::owned_properties::{both_lists, who_waits};
use super::super::property_copies::SENT_PHOTO;
use super::*;
use crate::tests::property_owners::{anonymize, shown_to_go};
use crate::tests::restore::{command_between, keep_from, run};

/// The rental of the property ended when nothing keeps its people any more, and 4 years ago.
const RENTED_LONG_AGO: &str = "UPDATE properties.rentals SET starts_on = '2010-01-01', term_started_on = '2010-01-01', \
    ended_on = current_date - interval '6 years'";
const RENTED_LATELY: &str = "UPDATE properties.rentals SET starts_on = '2010-01-01', term_started_on = '2010-01-01', \
    ended_on = current_date - interval '4 years'";
/// Of Rui, whole, and without an answer. The page only shows an open one that has a name.
const ASKED: &str = "INSERT INTO customers.departure_requests (id, customer_name, workspace_id, departure_id, \
    contact_id, kind, recorded_by_member_id, recorded_by_user_id, created_at, answer_until) \
    SELECT $1, $2, l.workspace_id, l.departure_id, l.contact_id, 'erasure', l.contact_id, l.contact_id, now(), \
    current_date + 10 FROM customers.departure_contacts l";
/// The agency said yes to what Bia recorded for Rui while he was held.
const AGREED: &str = "INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, broker_member_id, \
    requested_by_member_id, requested_by_user_id, status, created_at, contest_until, closed_at, agreed_at) \
    SELECT uuidv7(), l.workspace_id, l.contact_id, 'contact', e.member_id, l.contact_id, l.contact_id, 'applied', now(), \
    current_date, now(), now() FROM customers.departure_contacts l JOIN customers.departures e ON e.id = l.departure_id";
const RUI: &str = "Cliente Inventada";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// Of Bia.
    Yes,
    Silence,
    /// Bia did not answer, and the agency had said yes.
    AgencyAgreed,
}

fn done() -> Value {
    json!({ "answer": "done", "current_password": PASSWORD })
}

impl Asked {
    async fn asks(&self) {
        let id = Uuid::now_v7();
        let context = format!("customers.departure_request:{id}");
        let name = encryption().encrypt(&context, RUI).unwrap();
        let asked = sqlx::query(ASKED).bind(id).bind(name);
        assert_eq!(asked.execute(&self.pool).await.unwrap().rows_affected(), 1);
    }

    async fn rented(pool: PgPool, rental: &'static str) -> Self {
        let asked = Self::with_a_whole_property(pool).await;
        asked.run(rental).await;
        asked
    }

    /// Lia owns it with Rui, and left in the same departure.
    pub(in super::super) async fn with_lia(&self) -> Uuid {
        let name = "Lia Inventada";
        let lia = register(&self.router, &self.of_ana, name, Some("agency")).await;
        for sql in [
            "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = e.member_id, transferred_at = now() \
             FROM customers.departures e WHERE customers.contacts.id = $1",
            "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) \
             SELECT workspace_id, id, $1, now() FROM customers.departures",
            "INSERT INTO properties.owners SELECT workspace_id, id, $1, id, now() FROM properties.properties",
        ] {
            let added = sqlx::query(sql).bind(lia).execute(&self.pool).await;
            assert_eq!(added.unwrap().rows_affected(), 1);
        }
        lia
    }

    async fn reaches_the_account(&self) {
        self.open_account(&self.people[1]).await;
        self.arrive().await;
    }

    /// The first who arrived, in the account of Bia.
    async fn arrived(&self) -> String {
        let id = "SELECT contact_id::text FROM customers.arrivals";
        text(&self.pool, id).await
    }

    async fn erases_waiting_files(&self, session: &str, contact: &str) -> Value {
        let uri = format!("/api/contacts/{contact}/anonymize");
        let (status, preview) = get_as(&self.router, session, &uri).await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        preview["data"]["erases_waiting_files"].clone()
    }

    /// Writes other bytes over a file of the copy.
    async fn swaps(&self, key: &'static str) {
        let departure = "SELECT id::text FROM customers.departures LIMIT 1";
        let departure = text(&self.pool, departure).await.parse().unwrap();
        let key = text(&self.pool, key).await;
        let other = b"de outra pessoa".to_vec();
        let storage = &self.context.storage;
        let swapped = storage.put(departure, &key, other, "application/pdf");
        swapped.await.unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_yes_erases_the_only_owner_and_the_property_that_waits(pool: PgPool) {
    let asked = Asked::rented(pool, RENTED_LONG_AGO).await;
    asked.copy().await;
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");
    asked.asks().await;
    let bia = &asked.people[1];
    let answered = asked.answer(bia, done()).await;
    let expected = json!({ "data": { "kept_until": null, "waits_for_rental": false } });
    assert_eq!(answered, (200, expected));
    assert_eq!(asked.packaged().await, "1 0 0");
    asked.clean_up().await;
    assert_eq!(asked.files().await, 0);

    asked.reaches_the_account().await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, NOTHING);
}

#[sqlx::test(migrations = false)]
async fn who_a_rental_keeps_waits_only_until_the_property_is_copied(pool: PgPool) {
    let asked = Asked::rented(pool, RENTED_LATELY).await;
    asked.copy().await;
    asked.asks().await;
    let before = both_lists(&asked).await;
    assert_eq!(who_waits(&asked).await.len(), 1);
    asked.is_erased_by_who_left().await;
    assert_eq!(both_lists(&asked).await, before);
    asked.settle(0).await;
    assert_eq!(both_lists(&asked).await, before);

    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");
    assert_eq!(who_waits(&asked).await, Vec::<Value>::new());
    assert_eq!(asked.copies().await, "agency true, waits 1");
}

/// The same term as in the agency, and it did not begin again.
#[sqlx::test(migrations = false)]
async fn a_rental_of_4_years_ago_keeps_the_customer_and_the_property_until_the_day(pool: PgPool) {
    let asked = Asked::rented(pool, RENTED_LATELY).await;
    asked.copy().await;
    asked.copy_properties().await;
    asked.asks().await;
    let day = "SELECT ((current_date - interval '4 years') + interval '5 years')::date::text";
    let day = json!(text(&asked.pool, day).await);
    let bia = &asked.people[1];
    let (status, answer) = asked.answer(bia, done()).await;
    assert_eq!((status, &answer["data"]["kept_until"]), (200, &day));
    let read = asked.read(bia).await;
    assert_eq!(
        (&read["answer"], &read["kept_until"]),
        (&json!("done"), &day)
    );

    // They asked to be erased: neither they nor their property arrive meanwhile.
    asked.reaches_the_account().await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, NOTHING);
    let arrived = "SELECT count(*)::text FROM customers.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "0");
    let waits = "SELECT count(content)::text FROM customers.departure_packages";
    asked.settle(300).await;
    assert_eq!(text(&asked.pool, waits).await, "1");
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");

    asked.settle(370).await;
    assert_eq!(text(&asked.pool, waits).await, "0");
    assert_eq!(asked.packaged().await, "1 0 0");
    assert_eq!(asked.read(bia).await["kept_until"], Value::Null);
}

/// Nobody said yes for them: the property that they own alone stays, and they still do not arrive.
#[sqlx::test(migrations = false)]
async fn who_never_answered_erases_the_customer_and_not_the_property(pool: PgPool) {
    let asked = Asked::rented(pool, RENTED_LONG_AGO).await;
    asked.copy().await;
    asked.copy_properties().await;
    asked.asks().await;
    asked.settle(0).await;
    asked.settle(40).await;
    assert_eq!(asked.read(&asked.people[1]).await["answer"], "expired");
    let waits = "SELECT count(content)::text FROM customers.departure_packages";
    assert_eq!(text(&asked.pool, waits).await, "0");
    asked.open_account(&asked.people[1]).await;
    for _ in 0..2 {
        asked.arrive().await;
        asked.arrive_properties().await;
        assert_eq!(asked.there().await, NOTHING);
        assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");
    }

    // Written by a restore, for who was erased in the individual account before the silence.
    asked
        .run("UPDATE customers.departure_packages SET erased_at = erased_at - interval '1 day'")
        .await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, NOTHING);
    assert_eq!(asked.packaged().await, "1 0 0");
}

impl Asked {
    /// With the files that both databases point to.
    async fn restored(&self) -> Asked {
        let mut restored = self.backup().await;
        restored.context.storage = self.context.storage.clone();
        restored
    }

    /// Rui is erased while he waits.
    async fn ends_the_request(&self, ending: Ending) {
        if ending == Ending::Yes {
            let (status, answer) = self.answer(&self.people[1], done()).await;
            assert_eq!(status, 200, "{answer}");
        } else {
            self.settle(40).await;
            assert_eq!(self.read(&self.people[1]).await["answer"], "expired");
        }
        let erased = "SELECT count(erased_at)::text FROM customers.departure_packages";
        assert_eq!(text(&self.pool, erased).await, "1");
        if ending == Ending::AgencyAgreed {
            self.run(AGREED).await;
        }
    }

    /// How many customers the first command of step 4 shows as `asked after the copy`.
    async fn asked_after_the_copy(&self, current: &Asked) -> usize {
        let command = command_between("SELECT format('SELECT ''asked after the copy''", "\" \\");
        let mut shown = 0;
        for line in run(&current.pool, command).await {
            shown += run(&self.pool, &line.get::<String, _>(0)).await.len();
        }
        shown
    }
}

/// Also in the first command: the property of who never answered is not asked for again.
#[sqlx::test(migrations = false)]
async fn who_never_answered_is_not_shown_as_asked_after_the_copy(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    asked
        .run("UPDATE customers.departure_contacts SET original_erased_at = now()")
        .await;
    let restored = asked.restored().await;
    asked.asks().await;
    assert_eq!(restored.asked_after_the_copy(&asked).await, 1, "still open");
    asked.ends_the_request(Ending::Silence).await;
    assert_eq!(restored.asked_after_the_copy(&asked).await, 0);
    asked.run(AGREED).await;
    assert_eq!(restored.asked_after_the_copy(&asked).await, 1, "a yes");
    restored.dropped(&asked).await;
}

/// The package of the property is from before the backup, and Rui was erased after it.
async fn a_full_restore(pool: PgPool, ending: Ending, expected: &str) {
    let asked = Asked::rented(pool, RENTED_LONG_AGO).await;
    asked.copy().await;
    asked.copy_properties().await;
    asked.open_account(&asked.people[1]).await;
    let restored = asked.restored().await;
    asked.asks().await;
    asked.ends_the_request(ending).await;

    keep_from(&asked.pool, &restored.pool).await;
    assert_eq!(restored.packaged().await, expected);
    restored.arrive_properties().await;
    assert_eq!(restored.there().await, NOTHING);
    assert_eq!(restored.packaged().await, expected);
    restored.dropped(&asked).await;
}

#[sqlx::test(migrations = false)]
async fn a_full_restore_keeps_the_property_of_who_never_answered(pool: PgPool) {
    a_full_restore(pool, Ending::Silence, "1 6 0 landlord,owner,signer").await;
}

#[sqlx::test(migrations = false)]
async fn a_full_restore_erases_the_property_of_who_said_yes(pool: PgPool) {
    a_full_restore(pool, Ending::Yes, "1 0 0").await;
}

#[sqlx::test(migrations = false)]
async fn a_full_restore_erases_the_property_when_the_agency_agreed(pool: PgPool) {
    a_full_restore(pool, Ending::AgencyAgreed, "1 0 0").await;
}

/// The plain restore stops when a property was copied, so it is copied after it. In the backup the request is still
/// open, or was not made yet.
async fn a_plain_restore(pool: PgPool, is_in_the_backup: bool, ending: Ending, expected: &str) {
    let asked = Asked::rented(pool, RENTED_LONG_AGO).await;
    asked.copy().await;
    asked.open_account(&asked.people[1]).await;
    if is_in_the_backup {
        asked.asks().await;
    }
    let restored = asked.restored().await;
    if !is_in_the_backup {
        asked.asks().await;
    }
    asked.ends_the_request(ending).await;

    // Twice, as who runs the command of the guide again.
    for _ in 0..2 {
        let shown = restored.checks_who_left(&asked).await;
        assert_eq!(shown.last().unwrap(), "CHECKED");
    }
    let same_time = "SELECT concat_ws(' ', r.answer, r.answered_at = k.erased_at) \
                     FROM customers.departure_packages k LEFT JOIN customers.departure_requests r \
                     ON r.departure_id = k.departure_id AND r.contact_id = k.contact_id";
    let brought = match ending {
        Ending::Silence => "expired t",
        Ending::Yes | Ending::AgencyAgreed => "",
    };
    assert_eq!(text(&restored.pool, same_time).await, brought);
    // The routine answers what is still open, later than the erasure.
    restored.settle(40).await;
    restored.copy_properties().await;
    assert_eq!(restored.packaged().await, "1 6 0 landlord,owner,signer");
    restored.arrive_properties().await;
    assert_eq!(restored.there().await, NOTHING);
    assert_eq!(restored.packaged().await, expected);
    restored.dropped(&asked).await;
}

#[sqlx::test(migrations = false)]
async fn a_plain_restore_keeps_the_property_when_the_backup_has_the_open_request(pool: PgPool) {
    a_plain_restore(pool, true, Ending::Silence, "1 6 0 landlord,owner,signer").await;
}

#[sqlx::test(migrations = false)]
async fn a_plain_restore_brings_a_request_that_nobody_answered_after_the_backup(pool: PgPool) {
    a_plain_restore(pool, false, Ending::Silence, "1 6 0 landlord,owner,signer").await;
}

#[sqlx::test(migrations = false)]
async fn a_plain_restore_erases_the_property_of_who_said_yes(pool: PgPool) {
    a_plain_restore(pool, true, Ending::Yes, "1 0 0").await;
}

#[sqlx::test(migrations = false)]
async fn a_plain_restore_erases_the_property_when_the_agency_agreed(pool: PgPool) {
    a_plain_restore(pool, true, Ending::AgencyAgreed, "1 0 0").await;
}

/// Nobody knows when it ends, so nothing is erased and no day is said.
#[sqlx::test(migrations = false)]
async fn a_rental_in_force_keeps_the_customer_without_a_day(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    asked
        .run("UPDATE properties.rentals SET ended_on = NULL, ending_reason = NULL")
        .await;
    asked.copy().await;
    asked.asks().await;
    let bia = &asked.people[1];
    let expected = json!({ "data": { "kept_until": null, "waits_for_rental": true } });
    assert_eq!(asked.answer(bia, done()).await, (200, expected));
    assert_eq!(asked.read(bia).await["waits_for_rental"], true);
    asked.reaches_the_account().await;
    asked.settle(400).await;
    let waits = "SELECT concat_ws(' ', count(content), (SELECT count(*) FROM customers.arrivals)) \
                 FROM customers.departure_packages";
    assert_eq!(text(&asked.pool, waits).await, "1 0");

    asked
        .run(
            "UPDATE properties.rentals SET starts_on = '2010-01-01', term_started_on = '2010-01-01', \
             ended_on = current_date - interval '6 years', ending_reason = 'Fim'",
        )
        .await;
    asked.settle(0).await;
    assert_eq!(text(&asked.pool, waits).await, "0 0");
    assert_eq!(asked.read(bia).await["waits_for_rental"], false);
}

/// The only owner asks in the new account, before the property is there.
async fn erased_there_before_the_property(pool: PgPool, rental: &'static str) -> (Asked, u16) {
    let asked = Asked::rented(pool, rental).await;
    asked.copy().await;
    asked.copy_properties().await;
    asked.reaches_the_account().await;
    let session = asked.people[1].sign_in(&asked.router).await;
    let rui = asked.arrived().await;
    let status = anonymize(&asked.router, &session, &rui, RUI).await;
    (asked, status)
}

#[sqlx::test(migrations = false)]
async fn a_rental_of_4_years_ago_on_the_way_keeps_who_arrived(pool: PgPool) {
    let (asked, status) = erased_there_before_the_property(pool, RENTED_LATELY).await;
    assert_eq!(status, 409);
    let session = asked.people[1].sign_in(&asked.router).await;
    let rui = asked.arrived().await;
    let uri = format!("/api/contacts/{rui}/anonymize");
    let (_, preview) = get_as(&asked.router, &session, &uri).await;
    let day = "SELECT ((current_date - interval '4 years') + interval '5 years')::date::text";
    let day = json!(text(&asked.pool, day).await);
    let said = &preview["data"];
    assert_eq!(
        (&said["kept_until"], &said["waits_for_rental"]),
        (&day, &json!(false))
    );

    // Erased all the same, as a restore may write it: the property waits for the day.
    asked.run(ERASE_RUI).await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, NOTHING);
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");
    asked
        .run("UPDATE properties.departure_package_rentals SET ended_on = current_date - interval '6 years'")
        .await;
    asked.arrive_properties().await;
    assert_eq!(asked.packaged().await, "1 0 0");
}

#[sqlx::test(migrations = false)]
async fn a_rental_of_6_years_ago_on_the_way_keeps_nobody(pool: PgPool) {
    let (asked, status) = erased_there_before_the_property(pool, RENTED_LONG_AGO).await;
    assert_eq!(status, 204);
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, NOTHING);
    assert_eq!(asked.packaged().await, "1 0 0");
}

#[sqlx::test(migrations = false)]
async fn a_yes_takes_one_of_two_owners_out_of_the_copy(pool: PgPool) {
    let asked = Asked::rented(pool, RENTED_LONG_AGO).await;
    asked.asks().await;
    let lia = asked.with_lia().await;
    asked.copy().await;
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,owner,signer");
    let (status, answer) = asked.answer(&asked.people[1], done()).await;
    assert_eq!(status, 200, "{answer}");

    // The authorization was only of Rui, and the contract may name him.
    assert_eq!(asked.packaged().await, "1 4 1 owner");
    let people = "SELECT contact_id::text FROM properties.departure_package_people";
    assert_eq!(text(&asked.pool, people).await, lia.to_string());
    let open = asked.opened().await;
    for gone in ["contrato-inventado.pdf", "Motivo-do-fim"] {
        assert!(!open.contains(gone), "{gone}: {open}");
    }
    for kept in [
        "\"authorizations\": []",
        "\"anonymized_parties\": 1",
        "\"rent_cents\": 250000",
    ] {
        assert!(open.contains(kept), "{kept}: {open}");
    }
    asked.clean_up().await;
    assert_eq!(asked.files().await, 4);

    asked.reaches_the_account().await;
    asked.arrive_properties().await;
    assert_eq!(
        asked.there().await,
        "properties 1, owners 1, authorizations 0, rentals 1 lost 1, files 1, photos 1"
    );
}

/// Behind the copy, the answer finds the package written.
#[sqlx::test(migrations = false)]
async fn a_yes_during_the_copy_waits_and_erases_it(pool: PgPool) {
    let asked = Asked::rented(pool, RENTED_LONG_AGO).await;
    asked.copy().await;
    asked.asks().await;
    let packages = "properties.departure_packages";
    let answer = asked.answer(&asked.people[1], done());
    let ((), (status, answer)) =
        one_behind_the_other_at(&asked.pool, packages, asked.copy_properties(), answer).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(asked.packaged().await, "1 0 0");
}

/// Rui arrived and was erased there. Lia is still on the way, and the property waits for her without him.
#[sqlx::test(migrations = false)]
async fn who_was_erased_there_leaves_a_copy_that_still_waits(pool: PgPool) {
    let asked = Asked::rented(pool, RENTED_LONG_AGO).await;
    asked.copy().await;
    asked.with_lia().await;
    asked.copy_properties().await;
    asked.reaches_the_account().await;
    asked.arrive_properties().await;
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,owner,signer");
    asked.run(ERASE_RUI).await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, NOTHING);
    assert_eq!(asked.packaged().await, "1 4 1 owner");
}

#[sqlx::test(migrations = false)]
async fn a_property_arrives_with_the_owner_who_was_not_erased_there(pool: PgPool) {
    let asked = Asked::rented(pool, RENTED_LONG_AGO).await;
    asked.copy().await;
    asked.open_account(&asked.people[1]).await;
    asked.arrive().await;
    asked.run(ERASE_RUI).await;
    asked.with_lia().await;
    asked.copy().await;
    asked.arrive().await;
    asked.copy_properties().await;
    asked.arrive_properties().await;
    assert_eq!(
        asked.there().await,
        "properties 1, owners 1, authorizations 0, rentals 1 lost 1, files 1, photos 1"
    );
}

/// The property arrived and is emptied there, with the photo still on the way. The package of one that arrived keeps
/// its people, as ids of the agency only: `last_copies` still reads them.
#[sqlx::test(migrations = false)]
async fn anonymizing_there_erases_also_the_photos_that_still_wait(pool: PgPool) {
    let mut asked = Asked::rented(pool, RENTED_LONG_AGO).await;
    asked.copy().await;
    asked.copy_properties().await;
    asked.reaches_the_account().await;
    let session = asked.people[1].sign_in(&asked.router).await;
    let rui = asked.arrived().await;
    assert_eq!(asked.erases_waiting_files(&session, &rui).await, true);
    asked.with_space(1);
    asked.arrive_properties().await;
    assert_eq!(asked.packaged().await, "1 3 0 landlord,owner,signer");
    assert_eq!(asked.erases_waiting_files(&session, &rui).await, true);

    let status = anonymize(&asked.router, &session, &rui, RUI).await;
    assert_eq!(status, 204);
    assert_eq!(asked.packaged().await, "1 0 0 landlord,owner,signer");
    asked.clean_up().await;
    assert_eq!(asked.files().await, 0);
    asked.with_space(1_000_000_000);
    asked.arrive_properties().await;
    assert!(asked.there().await.ends_with("photos 0"));
}

/// Both hold the property of the new account first.
async fn a_photo_and_an_erasure(pool: PgPool, is_photo_first: bool) {
    let mut asked = Asked::rented(pool, RENTED_LONG_AGO).await;
    asked.copy().await;
    asked.copy_properties().await;
    asked.reaches_the_account().await;
    asked.with_space(1);
    asked.arrive_properties().await;
    asked.with_space(1_000_000_000);
    let session = asked.people[1].sign_in(&asked.router).await;
    let rui = asked.arrived().await;
    let body = shown_to_go(&asked.router, &session, &rui, RUI).await;
    let uri = format!("/api/contacts/{rui}/anonymize");
    let erase = call(&asked.router, &session, "POST", &uri, body);
    let photo = asked.arrive_properties();
    let (status, answer) = if is_photo_first {
        let photos = "properties.photos";
        let ((), erased) = one_behind_the_other_at(&asked.pool, photos, photo, erase).await;
        erased
    } else {
        one_behind_the_other(&asked.pool, erase, photo).await.0
    };
    assert_eq!(status, 204, "{answer}");
    assert!(asked.there().await.ends_with("photos 0"));
    assert_eq!(asked.packaged().await, "1 0 0 landlord,owner,signer");
}

#[sqlx::test(migrations = false)]
async fn a_photo_that_arrives_before_the_erasure_goes_with_it(pool: PgPool) {
    a_photo_and_an_erasure(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn a_photo_does_not_arrive_after_the_erasure(pool: PgPool) {
    a_photo_and_an_erasure(pool, false).await;
}

#[sqlx::test(migrations = false)]
async fn a_property_arrives_with_the_record_that_its_owner_was_merged_into(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    let session = asked.people[1].sign_in(&asked.router).await;
    let other = register(&asked.router, &session, "Cadastro Que Fica", None).await;
    let merged = "UPDATE customers.contacts SET merged_into_id = $1, deleted_at = now() \
                  WHERE id = (SELECT contact_id FROM customers.arrivals)";
    let merged = sqlx::query(merged).bind(other).execute(&asked.pool).await;
    assert_eq!(merged.unwrap().rows_affected(), 1);
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, ALL);
    let owner = "SELECT o.contact_id::text FROM properties.owners o JOIN properties.arrivals a \
                 ON a.workspace_id = o.workspace_id";
    assert_eq!(text(&asked.pool, owner).await, other.to_string());
    assert_eq!(
        asked
            .erases_waiting_files(&session, &other.to_string())
            .await,
        false,
        "everything arrived"
    );
}

/// The one of the agency ends the day the broker left. The one given to the broker goes on.
async fn the_authorization_in_force(pool: PgPool, given_to: &'static str, expected: &str) {
    let asked = Asked::with_a_whole_property(pool).await;
    asked
        .run(
            "UPDATE properties.authorizations SET starts_on = '2024-01-01', ends_on = NULL, ended_on = NULL, \
             exclusive_until = NULL",
        )
        .await;
    asked.run(given_to).await;
    asked.copy().await;
    asked.copy_properties().await;
    asked.reaches_the_account().await;
    asked.arrive_properties().await;
    let there = "SELECT concat_ws(' ', a.authorization_state, given.ended_on IS NULL) FROM properties.arrivals a \
                 JOIN properties.authorizations given ON given.workspace_id = a.workspace_id";
    assert_eq!(text(&asked.pool, there).await, expected);
}

#[sqlx::test(migrations = false)]
async fn an_authorization_given_to_the_agency_ends_with_the_departure(pool: PgPool) {
    let agency = "UPDATE properties.authorizations SET given_to = 'Imobiliária Inventada'";
    the_authorization_in_force(pool, agency, "ended_with_departure f").await;
}

#[sqlx::test(migrations = false)]
async fn an_authorization_given_to_the_broker_goes_on(pool: PgPool) {
    let broker = "UPDATE properties.authorizations SET given_to = (SELECT u.name FROM auth.users u \
                  JOIN customers.departures d ON d.user_id = u.id)";
    the_authorization_in_force(pool, broker, "given_to_captor t").await;
}

#[sqlx::test(migrations = false)]
async fn a_file_that_is_not_the_one_that_was_checked_never_arrives(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    asked
        .swaps("SELECT storage_key FROM properties.departure_package_files WHERE kind = 'document'")
        .await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, NOTHING);
    assert_eq!((asked.stored_there().await, asked.files().await), (0, 6));
}

#[sqlx::test(migrations = false)]
async fn a_photo_that_is_not_the_one_that_was_checked_never_arrives(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    asked
        .swaps("SELECT storage_key FROM properties.departure_package_files WHERE kind = 'photo'")
        .await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, ALL.replace("photos 1", "photos 0"));
    assert_eq!((asked.stored_there().await, asked.files().await), (3, 3));
}

#[sqlx::test(migrations = false)]
async fn the_photos_arrive_in_the_order_of_the_album(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    // The last one sent comes before the other.
    asked
        .run(
            "INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, \
             batch_id, batch_place, position, status, caption, content_type, sha256, size_bytes, versions_bytes, \
             version_widths, version_heights, attempts, next_attempt_at, created_at, updated_at) \
             SELECT uuidv7(), workspace_id, property_id, uuidv7(), uuidv7(), sent_by_member_id, batch_id, n, 5 - n, \
             status, 'Foto-' || n, content_type, sha256(n::text::bytea), size_bytes, versions_bytes, version_widths, version_heights, \
             attempts, next_attempt_at, created_at, updated_at FROM properties.photos, generate_series(2, 3) AS n",
        )
        .await;
    let keys = "SELECT string_agg(concat('property-photos/', file_id, '/', name), ' ') FROM properties.photos, \
                unnest(ARRAY['original', '480.webp', '960.webp']) AS name WHERE caption LIKE 'Foto-%'";
    let agency = asked.agency().await;
    for key in text(&asked.pool, keys).await.split(' ') {
        let bytes = key.as_bytes().to_vec();
        let kept = asked.context.storage.put(agency, key, bytes, "image/jpeg");
        kept.await.unwrap();
    }
    asked.run(SENT_PHOTO).await;
    let order = "SELECT string_agg(caption, ' ' ORDER BY position) FROM properties.photos";
    let before = text(&asked.pool, order).await;
    assert_eq!(before, "Legenda-Sala Foto-3 Foto-2");

    asked.copy().await;
    asked.copy_properties().await;
    asked.reaches_the_account().await;
    asked.arrive_properties().await;
    let there = "SELECT string_agg(p.caption, ' ' ORDER BY p.position) FROM properties.photos p \
                 JOIN properties.arrivals a ON a.workspace_id = p.workspace_id AND a.property_id = p.property_id";
    assert_eq!(text(&asked.pool, there).await, before);
}

/// The broker had already registered it in their own account.
#[sqlx::test(migrations = false)]
async fn a_repeated_registry_number_does_not_stop_an_arrival(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let id = "SELECT id::text FROM properties.properties";
    let id = text(&asked.pool, id).await;
    let number = "98.765.432";
    let sealed = encryption().encrypt(&format!("properties.registry_number:{id}"), number);
    let set = sqlx::query(
        "UPDATE properties.properties SET registry_number = $1, registry_number_hash = '\\x01'",
    );
    let set = set.bind(sealed.unwrap()).execute(&asked.pool).await;
    assert_eq!(set.unwrap().rows_affected(), 1);
    asked.copy().await;
    asked.copy_properties().await;
    asked.reaches_the_account().await;
    let session = asked.people[1].sign_in(&asked.router).await;
    let own = property(&asked.router, &session, json!({})).await;
    let uri = format!("/api/properties/{own}/registry-number");
    let body = json!({ "version": 1, "registry_number": number });
    let (status, answer) = call(&asked.router, &session, "PUT", &uri, body).await;
    assert_eq!(status, 200, "{answer}");

    asked.arrive_properties().await;
    assert!(asked.there().await.starts_with("properties 2, owners 1"));
    let repeated = "SELECT concat_ws(' ', count(*), count(DISTINCT registry_number_hash)) FROM properties.properties \
                    WHERE workspace_id = (SELECT workspace_id FROM properties.arrivals)";
    assert_eq!(text(&asked.pool, repeated).await, "2 1");
}
