//! The copy of a property that left with its broker, outside the agency (ADR 0004).
use super::owned_properties::{EMPTIED, WHOLE, leaves_with_bia, with_the_only_copy};
use super::*;

const FOLDER: &str = "departure-property-packages";
/// Packages, files with a copy, files without one, and people by role.
const PACKAGED: &str = "SELECT concat_ws(' ', (SELECT count(*) FROM properties.departure_packages), \
    (SELECT count(storage_key) FROM properties.departure_package_files), \
    (SELECT count(*) - count(storage_key) FROM properties.departure_package_files), \
    (SELECT string_agg(role, ',' ORDER BY role) FROM properties.departure_package_people))";

/// What a property of who left may have, besides what `with_a_property` gives. The storage has all the files.
const REST: &str = "WITH p AS (SELECT * FROM properties.properties), photo AS ( \
    INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, batch_id, \
    batch_place, position, status, caption, content_type, sha256, size_bytes, versions_bytes, version_widths, \
    version_heights, attempts, next_attempt_at, created_at, updated_at) SELECT uuidv7(), workspace_id, id, uuidv7(), \
    uuidv7(), id, uuidv7(), 1, 1, 'ready', 'Legenda-Sala', 'image/jpeg', decode(repeat('ab', 32), 'hex'), 4, 4, \
    '{480,960}', '{320,640}', 1, now(), now(), now() FROM p), document AS ( \
    INSERT INTO properties.documents (id, workspace_id, property_id, kind, file_name, storage_key, content_type, \
    size_bytes, sent_by_member_id, created_at) SELECT uuidv7(), workspace_id, id, 'other', 'iptu-inventado.pdf', \
    'property-documents/iptu.pdf', 'application/pdf', 4, id, now() FROM p), rental AS ( \
    INSERT INTO properties.rentals (id, workspace_id, property_id, action_id, kind, starts_on, term_started_on, \
    rent_cents, due_day, ending_reason, ended_on, registered_by_member_id, created_at) SELECT uuidv7(), workspace_id, \
    id, id, 'residential', '2024-01-01', '2024-01-01', 250000, 5, 'Motivo-do-fim', '2025-01-01', id, now() FROM p \
    RETURNING id, workspace_id), party AS ( \
    INSERT INTO properties.rental_parties SELECT r.workspace_id, r.id, o.contact_id, 'landlord' \
    FROM rental r, properties.owners o) \
    INSERT INTO properties.rental_files (id, workspace_id, rental_id, kind, file_name, storage_key, content_type, \
    size_bytes, sent_by_member_id, created_at) SELECT uuidv7(), workspace_id, id, 'contract', 'contrato-inventado.pdf', \
    'property-rentals/contrato.pdf', 'application/pdf', 4, id, now() FROM rental";

pub(super) const SENT_PHOTO: &str = "UPDATE properties.photos \
    SET sha256 = sha256(convert_to(concat('property-photos/', file_id, '/original'), 'UTF8'))";

struct SmallDisk;

impl Disk for SmallDisk {
    fn space(&self) -> Result<DiskSpace, UseCaseError> {
        Ok(DiskSpace {
            total_bytes: 100_000_000_000,
            free_bytes: 20_000_000_010,
        })
    }
}

pub(super) fn encryption() -> Encryption {
    Encryption::from_hex(&"01".repeat(32)).unwrap()
}

impl Asked {
    /// Left with Bia, with everything a property may have.
    pub(super) async fn with_a_whole_property(pool: PgPool) -> Self {
        let asked = Self::with_a_property(pool).await;
        leaves_with_bia(&asked, false).await;
        asked.run(REST).await;
        let keys = "SELECT concat_ws(' ', 'property-documents/iptu.pdf property-rentals/contrato.pdf', \
                    (SELECT storage_key FROM properties.authorizations), (SELECT string_agg(concat('property-photos/', \
                    file_id, '/', name), ' ') FROM properties.photos, unnest(ARRAY['original', '480.webp', '960.webp']) AS name))";
        for key in text(&asked.pool, keys).await.split(' ') {
            let kept = asked.context.storage.put(
                asked.agency().await,
                key,
                key.as_bytes().to_vec(),
                "application/pdf",
            );
            kept.await.unwrap();
        }
        asked.run(SENT_PHOTO).await;
        asked
    }

    pub(super) async fn agency(&self) -> Uuid {
        let agency = "SELECT workspace_id::text FROM customers.departures LIMIT 1";
        text(&self.pool, agency).await.parse().unwrap()
    }

    pub(super) async fn copy_properties(&self) {
        self.copy_properties_on(0).await;
    }

    async fn copy_properties_on(&self, day: i64) {
        let copies = customers::departure_property_copies(&self.context);
        let now = clock::now() + time::Duration::days(day);
        copies.handle(now).await.unwrap();
    }

    /// The days on which who left was told that the documents of the customer go, and the one on which they went.
    async fn documents_wait(&self, days: std::ops::RangeInclusive<i64>) -> (Vec<i64>, Option<i64>) {
        let mailer = EmailWaitingMailer {
            pool: self.app.clone(),
            email_gateway: self.emails.clone(),
            web_url: "https://imobflix.example".into(),
            alert_email: Some(ALERTS.into()),
        };
        let waits = customers::departure_waits(&self.context, Arc::new(mailer));
        let sent =
            "SELECT count(*)::text FROM customers.departure_wait_emails WHERE sent_at IS NOT NULL";
        let erased = "SELECT count(documents_erased_on)::text FROM customers.departure_packages";
        let mut told = Vec::new();
        for day in days {
            let before = text(&self.pool, sent).await;
            // Nobody is told at night.
            let now = clock::business_time(clock::now() + time::Duration::days(day));
            let noon = now.replace_time(time::Time::from_hms(12, 0, 0).unwrap());
            waits.handle(noon).await.unwrap();
            if text(&self.pool, sent).await != before {
                told.push(day);
            }
            if text(&self.pool, erased).await != "0" {
                return (told, Some(day));
            }
        }
        (told, None)
    }

    pub(super) async fn packaged(&self) -> String {
        text(&self.pool, PACKAGED).await
    }

    /// The content of the only package and of its files, open.
    pub(super) async fn opened(&self) -> String {
        let (id, content): (Uuid, Vec<u8>) =
            sqlx::query_as("SELECT id, content FROM properties.departure_packages")
                .fetch_one(&self.pool)
                .await
                .unwrap();
        let context = format!("properties.departure_package:{id}");
        let mut open = encryption().decrypt(&context, &content).unwrap();
        let files: Vec<(Uuid, Vec<u8>)> =
            sqlx::query_as("SELECT id, details FROM properties.departure_package_files")
                .fetch_all(&self.pool)
                .await
                .unwrap();
        for (id, details) in files {
            let context = format!("properties.departure_package_file:{id}");
            open += &encryption().decrypt(&context, &details).unwrap();
        }
        open
    }

    /// In the folder of the copies.
    pub(super) async fn files(&self) -> usize {
        let departure = "SELECT id::text FROM customers.departures LIMIT 1";
        let departure = text(&self.pool, departure).await.parse().unwrap();
        let files = self.context.storage.list(departure, FOLDER).await;
        files.unwrap().len()
    }

    pub(super) async fn clean_up(&self) {
        let leftovers = customers::departure_leftovers(&self.context);
        let later = clock::now() + time::Duration::days(3);
        leftovers.handle(later).await.unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_property_that_left_is_copied_once_and_whole_and_the_agency_never_knows(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    asked.run("DELETE FROM kernel.outbox").await;
    let before = text(&asked.pool, "SELECT p::text FROM properties.properties p").await;
    for _ in 0..2 {
        asked.copy_properties().await;
        assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");
    }

    let open = asked.opened().await;
    for goes in [
        "Goiânia",
        "Legenda-Sala",
        "iptu-inventado.pdf",
        "contrato-inventado.pdf",
        "Motivo-do-fim",
    ] {
        assert!(open.contains(goes), "{goes}: {open}");
    }
    let content: Value = serde_json::from_str(&open[..=open.find("}{").unwrap()]).unwrap();
    assert_eq!(content["property"]["rentals"][0]["anonymized_parties"], 0);
    // Neither who is in it nor where it was: they are in tables, where an erasure finds them.
    let ids = "SELECT string_agg(id::text, ' ') FROM (SELECT id FROM properties.properties \
               UNION ALL SELECT contact_id FROM customers.departure_contacts \
               UNION ALL SELECT workspace_id FROM customers.departures) AS one";
    for stays in text(&asked.pool, ids).await.split(' ') {
        assert!(!open.contains(stays), "{open}");
    }

    let copied: Vec<(Uuid, String, Vec<u8>, i64)> = sqlx::query_as(
        "SELECT k.departure_id, f.storage_key, f.sha256, f.size_bytes FROM properties.departure_package_files f \
         JOIN properties.departure_packages k ON k.id = f.package_id",
    )
    .fetch_all(&asked.pool)
    .await
    .unwrap();
    asked.clean_up().await;
    assert_eq!(asked.files().await, 6);
    for (departure, key, sha256, size_bytes) in copied {
        let read = asked.context.storage.read(departure, &key).await.unwrap();
        let read = read.expect("the cleanup keeps what a package uses");
        assert_eq!(i64::try_from(read.len()).unwrap(), size_bytes);
        assert_eq!(
            aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, &read).as_ref(),
            sha256
        );
    }
    let after = text(&asked.pool, "SELECT p::text FROM properties.properties p").await;
    assert_eq!(after, before);
    let recorded = "SELECT count(*)::text FROM kernel.outbox";
    assert_eq!(text(&asked.pool, recorded).await, "0");
}

/// Lia is not a customer of Bia: she owns it, signed the authorization and rented it.
#[sqlx::test(migrations = false)]
async fn who_does_not_leave_is_only_counted_and_no_file_of_theirs_goes(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let lia = register(
        &asked.router,
        &asked.of_ana,
        "Lia Inventada",
        Some("agency"),
    )
    .await;
    for sql in [
        "INSERT INTO properties.owners SELECT workspace_id, id, $1, id, now() FROM properties.properties",
        "INSERT INTO properties.authorization_signers SELECT workspace_id, id, $1 FROM properties.authorizations",
        "INSERT INTO properties.rental_parties SELECT workspace_id, id, $1, 'tenant' FROM properties.rentals",
    ] {
        let added = sqlx::query(sql).bind(lia).execute(&asked.pool).await;
        added.unwrap();
    }
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 4 2 landlord,owner,signer");
    assert_eq!(asked.files().await, 4);
    let open = asked.opened().await;
    for stays in [&*lia.to_string(), "contrato-inventado.pdf", "Motivo-do-fim"] {
        assert!(!open.contains(stays), "{stays}: {open}");
    }
    for counted in ["\"anonymized_signers\": 1", "\"anonymized_parties\": 1"] {
        assert!(open.contains(counted), "{counted}: {open}");
    }
}

#[sqlx::test(migrations = false)]
async fn what_is_not_ready_or_never_goes_has_no_package(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    for (waits, goes_on) in [
        (
            "UPDATE properties.photos SET status = 'preparing', version_widths = '{}', version_heights = '{}'",
            "UPDATE properties.photos SET status = 'ready', version_widths = '{480,960}', version_heights = '{320,640}'",
        ),
        (
            "UPDATE properties.rentals SET ended_on = NULL, ending_reason = NULL",
            "UPDATE properties.rentals SET ended_on = '2025-01-01', ending_reason = 'Motivo-do-fim'",
        ),
        (
            "UPDATE properties.departure_properties SET left_at = NULL",
            "UPDATE properties.departure_properties SET left_at = now()",
        ),
        // As the one that was already removed when the broker left.
        (
            "DELETE FROM properties.departure_properties",
            "INSERT INTO properties.departure_properties SELECT p.workspace_id, e.id, p.id, p.transferred_at \
             FROM properties.properties p, customers.departures e",
        ),
    ] {
        asked.run(waits).await;
        asked.copy_properties().await;
        assert_eq!(asked.packaged().await, "0 0 0", "{waits}");
        assert_eq!(asked.files().await, 0, "{waits}");
        asked.run(goes_on).await;
    }
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");
}

#[sqlx::test(migrations = false)]
async fn without_a_file_or_room_for_all_of_them_the_property_waits_whole(pool: PgPool) {
    let mut asked = Asked::with_a_whole_property(pool).await;
    let properties = asked.context.properties.clone();
    asked.context.properties = Arc::new(PropertiesOfCustomers {
        encryption: encryption(),
        photo_space: Some(PhotoSpace {
            disk: Arc::new(SmallDisk),
            ..roomy()
        }),
    });
    asked.copy_properties().await;
    assert_eq!(
        asked.files().await,
        0,
        "nothing is copied without room for all"
    );
    asked.context.properties = properties;

    let (agency, key) = (asked.agency().await, "property-documents/iptu.pdf");
    asked.context.storage.delete(agency, key).await.unwrap();
    for _ in 0..2 {
        asked.copy_properties().await;
        assert_eq!(asked.packaged().await, "0 0 0");
        assert_eq!(asked.files().await, 0, "nothing waits for the cleanup");
    }

    let again = asked
        .context
        .storage
        .put(agency, key, b"iptu".to_vec(), "application/pdf");
    again.await.unwrap();
    asked
        .run("UPDATE properties.photos SET sha256 = decode(repeat('ab', 32), 'hex')")
        .await;
    asked.copy_properties().await;
    assert_eq!(
        (asked.packaged().await, asked.files().await),
        ("0 0 0".into(), 0),
        "the photo is not the one that was sent"
    );
    asked.run(SENT_PHOTO).await;
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");
}

/// The files were read, and one more came, or one went, before the package was written.
#[sqlx::test(migrations = false)]
async fn a_change_during_the_copy_leaves_no_half_package(pool: PgPool) {
    let mut asked = Asked::with_a_property(pool).await;
    leaves_with_bia(&asked, false).await;
    let storage = Arc::new(PausingStorage::default());
    let (agency, key) = (
        asked.agency().await,
        text(
            &asked.pool,
            "SELECT storage_key FROM properties.authorizations",
        )
        .await,
    );
    let kept = storage.put(agency, &key, b"assinada".to_vec(), "application/pdf");
    kept.await.unwrap();
    asked.context.storage = storage.clone();
    let change = async {
        storage.is_copying.notified().await;
        asked
            .run(
                "INSERT INTO properties.documents (id, workspace_id, property_id, kind, file_name, storage_key, \
                 content_type, size_bytes, sent_by_member_id, created_at) SELECT uuidv7(), workspace_id, id, 'other', \
                 'novo.pdf', 'property-documents/novo.pdf', 'application/pdf', 4, id, now() FROM properties.properties",
            )
            .await;
        storage.go_on.notify_one();
    };
    let both = async { tokio::join!(asked.copy_properties(), change) };
    let both = tokio::time::timeout(Duration::from_secs(30), both).await;
    both.expect("the property has a file to copy");
    assert_eq!(asked.packaged().await, "0 0 0");
    assert_eq!(asked.files().await, 0);
    // What a run that stopped in the middle left.
    let departure = "SELECT id::text FROM customers.departures LIMIT 1";
    let departure = text(&asked.pool, departure).await.parse().unwrap();
    let key = format!("{FOLDER}/{}.pdf", Uuid::now_v7());
    storage.go_on.notify_one();
    let left = storage.put(departure, &key, b"sobra".to_vec(), "application/pdf");
    left.await.unwrap();
    asked.clean_up().await;
    assert_eq!(asked.files().await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_yes_that_waited_for_the_copy_ends_and_the_package_stays_whole(pool: PgPool) {
    let asked = with_the_only_copy(pool, false).await;
    asked.settle(0).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    assert_eq!(asked.property().await, WHOLE);
    asked.copy_properties().await;
    let open = asked.opened().await;
    let packaged = "1 1 0 owner,signer";
    assert_eq!(asked.packaged().await, packaged);

    asked.settle(0).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.property().await, EMPTIED);
    asked.clean_up().await;
    assert_eq!(asked.packaged().await, packaged);
    assert_eq!(asked.opened().await, open);
    assert_eq!(asked.files().await, 1);
}

/// While the routine did not take them out of the agency yet, and also behind the answer.
#[sqlx::test(migrations = false)]
async fn a_property_of_who_was_erased_by_the_broker_is_never_copied(pool: PgPool) {
    let asked = with_the_only_copy(pool, false).await;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let answer = asked.answer(&asked.people[1], done);
    let requests = "customers.departure_requests";
    let copies = asked.copy_properties();
    let ((status, answer), ()) =
        one_behind_the_other_at(&asked.pool, requests, answer, copies).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(asked.packaged().await, "0 0 0");
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "0 0 0");
    asked.settle(0).await;
    assert_eq!(asked.property().await, EMPTIED);
    asked.copy_properties().await;
    asked.clean_up().await;
    assert_eq!(
        (asked.packaged().await, asked.files().await),
        ("0 0 0".into(), 0)
    );
}

pub(super) const EXPIRED: &str = "INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, \
    recorded_by_member_id, recorded_by_user_id, created_at, answer_until, answer, answered_at) \
    SELECT uuidv7(), workspace_id, departure_id, contact_id, 'erasure', contact_id, contact_id, now(), current_date, \
    'expired', now() FROM customers.departure_contacts WHERE contact_id = $1";

/// Rui owns it, signed the authorization and rented it. Lia left in the same departure.
#[sqlx::test(migrations = false)]
async fn whose_request_ended_without_an_answer_only_goes_as_the_last_owner(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let rui = asked.who_left().await;
    let expired = sqlx::query(EXPIRED).bind(rui).execute(&asked.pool).await;
    assert_eq!(expired.unwrap().rows_affected(), 1);
    asked
        .run(
            "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, checked_at, erased_at) \
             SELECT uuidv7(), workspace_id, departure_id, contact_id, now(), now() FROM customers.departure_contacts",
        )
        .await;
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");

    for sql in [
        "DELETE FROM properties.departure_package_files",
        "DELETE FROM properties.departure_package_people",
        "DELETE FROM properties.departure_package_rentals",
        "DELETE FROM properties.departure_packages",
    ] {
        asked.run(sql).await;
    }
    asked.clean_up().await;
    let lia = register(
        &asked.router,
        &asked.of_ana,
        "Lia Inventada",
        Some("agency"),
    )
    .await;
    for sql in [
        "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) \
         SELECT workspace_id, id, $1, now() FROM customers.departures",
        "INSERT INTO properties.owners SELECT workspace_id, id, $1, id, now() FROM properties.properties",
    ] {
        let added = sqlx::query(sql).bind(lia).execute(&asked.pool).await;
        assert_eq!(added.unwrap().rows_affected(), 1);
    }
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 4 1 owner");
    assert_eq!(asked.files().await, 4);
    let people = "SELECT contact_id::text FROM properties.departure_package_people";
    assert_eq!(text(&asked.pool, people).await, lia.to_string());
}

/// With everything on, the document of the customer stays in the package of the customer until 90 days after the
/// copy of the last property that names them.
#[sqlx::test(migrations = false)]
async fn the_90_days_of_a_customer_count_from_the_copy_of_their_property(pool: PgPool) {
    let asked = Asked::with_a_property(pool).await;
    // It still waits for another owner, held in the agency.
    leaves_with_bia(&asked, true).await;
    asked
        .run("UPDATE properties.departure_properties SET left_at = NULL")
        .await;
    asked.copy().await;
    assert_eq!(asked.documents_wait(80..=93).await, (vec![], None));
    for sql in [
        "UPDATE properties.properties SET transferred_at = now()",
        "UPDATE properties.departure_properties SET left_at = now()",
    ] {
        asked.run(sql).await;
    }
    assert_eq!(asked.documents_wait(94..=97).await, (vec![], None));
    asked.copy_properties_on(100).await;
    // Emptied in the agency, it still counts: who went is in the package.
    asked
        .run("DELETE FROM properties.authorization_signers")
        .await;
    asked.run("DELETE FROM properties.owners").await;
    asked.run(EMPTY).await;
    let copied = asked.opened().await;
    let ends = asked.documents_wait(158..=195).await;
    assert_eq!(ends, (vec![160, 183, 189], Some(191)));

    // The package of the property has no term.
    asked.documents_wait(1000..=1000).await;
    asked.clean_up().await;
    assert_eq!(asked.packaged().await, "1 1 0 owner,signer");
    assert_eq!((asked.opened().await, asked.files().await), (copied, 1));
}

pub(super) const EMPTY: &str = "UPDATE properties.properties SET anonymized_at = now(), status = 'off_market', \
                     title_is_manual = false, registry_number = NULL";

/// Its owner was erased, and it never gets a copy. Who rented it has their own 90 days.
#[sqlx::test(migrations = false)]
async fn a_property_emptied_before_its_copy_holds_the_term_of_nobody(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let (agency, tenant) = (asked.agency().await, asked.who_left().await);
    erasure_requests::rental_of(&asked.pool, agency, tenant).await;
    erasure_requests::rental_ended(&asked.pool, Some(1)).await;
    leaves_with_bia(&asked, false).await;
    asked.copy().await;
    asked.run(EMPTY).await;
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "0 0 0");
    let ends = asked.documents_wait(58..=95).await;
    assert_eq!(ends, (vec![60, 83, 89], Some(91)));
}

/// The agency finds by the document who asks, for as long as the term counts.
#[sqlx::test(migrations = false)]
async fn who_waits_since_the_copy_of_a_property_is_found_by_the_document(pool: PgPool) {
    let asked = Asked::with_a_property(pool).await;
    leaves_with_bia(&asked, false).await;
    asked.copy().await;
    asked.copy_properties().await;
    for sql in [
        "DELETE FROM properties.authorization_signers",
        "DELETE FROM properties.owners",
        EMPTY,
    ] {
        asked.run(sql).await;
    }
    let left_long_ago =
        "UPDATE customers.departure_contacts SET left_at = left_at - interval '95 days'";
    asked.run(left_long_ago).await;
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    let hash = "SELECT count(document_hash)::text FROM customers.departure_contacts";
    asked.settle(0).await;
    assert_eq!(text(&asked.pool, hash).await, "1");
    let found = asked.found(CPFS[0]).await;
    assert!(!found.is_empty());

    let out = "UPDATE properties.departure_packages SET checked_at = now() - interval '91 days'";
    asked.run(out).await;
    let (status, answer) = asked.search(&asked.of_ana, CPFS[0]).await;
    assert_eq!((status, &answer["data"]), (200, &json!([])));
    asked.settle(0).await;
    assert_eq!(text(&asked.pool, hash).await, "0");
}
