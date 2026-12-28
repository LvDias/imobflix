//! The property in the individual account of the broker who left (ADR 0004).
mod erased;

use super::property_copies::encryption;
use super::*;
use crate::tests::property_owners::property;
use crate::tests::restore::keep_from;

/// What the individual account has.
const THERE: &str = "WITH w AS (SELECT id FROM auth.workspaces WHERE kind = 'individual' AND name = 'Conta Inventada') \
    SELECT concat_ws(', ', \
    (SELECT 'properties ' || count(*) FROM properties.properties WHERE workspace_id = w.id), \
    (SELECT 'owners ' || count(*) FROM properties.owners WHERE workspace_id = w.id), \
    (SELECT 'authorizations ' || count(*) FROM properties.authorizations WHERE workspace_id = w.id), \
    (SELECT 'rentals ' || count(*) || ' lost ' || coalesce(sum(anonymized_parties), 0) \
     FROM properties.rentals WHERE workspace_id = w.id), \
    (SELECT 'files ' || (SELECT count(*) FROM properties.documents WHERE workspace_id = w.id) \
     + (SELECT count(*) FROM properties.rental_files WHERE workspace_id = w.id) \
     + (SELECT count(storage_key) FROM properties.authorizations WHERE workspace_id = w.id)), \
    (SELECT 'photos ' || count(*) FROM properties.photos WHERE workspace_id = w.id)) FROM w";
const ALL: &str = "properties 1, owners 1, authorizations 1, rentals 1 lost 0, files 3, photos 1";
const NOTHING: &str =
    "properties 0, owners 0, authorizations 0, rentals 0 lost 0, files 0, photos 0";
const NEW_ACCOUNT: &str =
    "SELECT id::text FROM auth.workspaces WHERE kind = 'individual' AND name = 'Conta Inventada'";
/// Rui is the only customer who arrived.
const REMOVE_RUI: &str = "UPDATE customers.contacts SET deleted_at = now() \
    WHERE id = (SELECT contact_id FROM customers.arrivals)";
const ERASE_RUI: &str = "UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() \
    WHERE id = (SELECT contact_id FROM customers.arrivals)";

impl Asked {
    /// Copied, and Rui, who owns it, is in the individual account of Bia.
    pub(super) async fn about_to_arrive(pool: PgPool) -> Self {
        let asked = Self::with_a_whole_property(pool).await;
        asked.copy().await;
        asked.copy_properties().await;
        asked.open_account(&asked.people[1]).await;
        asked.arrive().await;
        asked
    }

    pub(super) async fn arrive_properties(&self) {
        let arrivals = customers::departure_property_arrivals(&self.context);
        arrivals.handle(clock::now()).await.unwrap();
    }

    pub(super) async fn there(&self) -> String {
        text(&self.pool, THERE).await
    }

    async fn new_account(&self) -> Uuid {
        text(&self.pool, NEW_ACCOUNT).await.parse().unwrap()
    }

    /// In the storage of the individual account.
    pub(super) async fn stored_there(&self) -> usize {
        let account = self.new_account().await;
        let mut stored = 0;
        for folder in [
            "property-documents",
            "property-authorizations",
            "property-rentals",
            "property-photos",
        ] {
            let files = self.context.storage.list(account, folder).await;
            stored += files.unwrap().len();
        }
        stored
    }

    pub(super) fn with_space(&mut self, account_bytes: i64) {
        self.context.properties = Arc::new(PropertiesOfCustomers {
            encryption: encryption(),
            photo_space: Some(PhotoSpace {
                account_bytes,
                ..roomy()
            }),
        });
    }
}

#[sqlx::test(migrations = false)]
async fn a_property_arrives_once_and_whole_after_its_people(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    asked.copy().await;
    asked.copy_properties().await;
    // Without an account, and then before Rui is there.
    asked.arrive_properties().await;
    asked.open_account(&asked.people[1]).await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, NOTHING);
    assert_eq!(asked.files().await, 6);

    asked.arrive().await;
    asked.run("DELETE FROM kernel.outbox").await;
    let account = asked.new_account().await;
    for _ in 0..2 {
        asked.arrive_properties().await;
        assert_eq!(asked.there().await, ALL);
        assert_eq!((asked.stored_there().await, asked.files().await), (6, 0));
    }
    let kept = "SELECT concat_ws(' ', count(*), count(content), count(arrived_as)) FROM properties.departure_packages";
    assert_eq!(text(&asked.pool, kept).await, "1 0 1");

    // Everything the account says of it was written there: no id of where it was, in the rows, the keys or the audit.
    let origin = "SELECT string_agg(id::text, ' ') FROM (SELECT workspace_id AS id FROM customers.departures \
                  UNION SELECT id FROM customers.departures UNION SELECT contact_id FROM customers.departure_contacts \
                  UNION SELECT m.id FROM auth.members m JOIN customers.departures d ON d.workspace_id = m.workspace_id \
                  UNION SELECT p.id FROM properties.properties p JOIN customers.departures d ON d.workspace_id = p.workspace_id \
                  UNION SELECT r.id FROM properties.rentals r JOIN customers.departures d ON d.workspace_id = r.workspace_id) AS one";
    let mut said = text(
        &asked.pool,
        "SELECT string_agg(o::text, ' ') FROM kernel.outbox o",
    )
    .await;
    for table in [
        "properties",
        "owners",
        "history",
        "price_changes",
        "documents",
        "photos",
        "authorizations",
        "authorization_signers",
        "authorization_events",
        "rentals",
        "rental_parties",
        "rental_files",
    ] {
        let rows = format!(
            "SELECT coalesce(string_agg(to_jsonb(t)::text, ' '), '') FROM properties.{table} t \
             WHERE workspace_id = '{account}'"
        );
        let rows = sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(rows));
        said += &rows.fetch_one(&asked.pool).await.unwrap();
    }
    for id in text(&asked.pool, origin).await.split(' ') {
        assert!(!said.contains(id), "{id}: {said}");
    }
    // One event, in the account it arrived in, and none of a new property, price or rental.
    let events =
        "SELECT string_agg(concat_ws(' ', event_type, workspace_id), ', ') FROM kernel.outbox";
    let events = text(&asked.pool, events).await;
    assert_eq!(events.split(", ").count(), 1, "{events}");
    assert!(events.contains(&account.to_string()), "{events}");

    let history = "SELECT string_agg(kind, ',' ORDER BY changed_at DESC, id DESC) FROM properties.history \
                   WHERE has_arrived AND changed_by_member_id IS NULL";
    let history = text(&asked.pool, history).await;
    assert!(history.starts_with("arrived,"), "{history}");
}

#[sqlx::test(migrations = false)]
async fn a_photo_with_the_logo_of_the_agency_arrives_as_its_original(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    asked
        .run("UPDATE properties.photos SET logo_version = 3, logo_started = 3, logo_ended = 3")
        .await;
    asked.copy().await;
    asked.copy_properties().await;
    // Without the two versions, which have the logo drawn.
    assert!(asked.packaged().await.starts_with("1 4 0 "));
    assert_eq!(asked.files().await, 4);
    asked.open_account(&asked.people[1]).await;
    asked.arrive().await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, ALL);
    assert_eq!((asked.stored_there().await, asked.files().await), (4, 0));
    let account = asked.new_account().await;
    let photo = "SELECT concat_ws(' ', status, cardinality(version_widths), logo_version, logo_started, logo_ended, \
                 next_attempt_at <= now()) FROM properties.photos WHERE workspace_id = $1";
    let photo: String = sqlx::query_scalar(photo)
        .bind(account)
        .fetch_one(&asked.pool)
        .await
        .unwrap();
    assert_eq!(
        photo, "preparing 0 0 0 0 t",
        "prepared there, with the logo of that account"
    );
}

#[sqlx::test(migrations = false)]
async fn a_property_never_arrives_when_its_only_owner_was_erased_there(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    // A rental that ended less than 5 years ago would keep the copy.
    asked
        .run("UPDATE properties.departure_package_rentals SET ended_on = current_date - interval '6 years'")
        .await;
    asked.run(ERASE_RUI).await;
    for _ in 0..2 {
        asked.arrive_properties().await;
        assert_eq!(asked.there().await, NOTHING);
        assert_eq!((asked.stored_there().await, asked.files().await), (0, 0));
    }
    let left = "SELECT concat_ws(' ', count(*), count(content), count(erased_at), \
                (SELECT count(*) FROM properties.departure_package_people), \
                (SELECT count(*) FROM properties.departure_package_files)) FROM properties.departure_packages";
    assert_eq!(text(&asked.pool, left).await, "1 0 1 0 0");
}

/// He asked for nothing: the property is of the broker, and says that it has no owner.
#[sqlx::test(migrations = false)]
async fn a_property_arrives_without_who_was_removed_there(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    asked.run(REMOVE_RUI).await;
    asked.arrive_properties().await;
    assert_eq!(
        asked.there().await,
        "properties 1, owners 0, authorizations 0, rentals 1 lost 1, files 1, photos 1"
    );
    // The document of the property and the 3 of the photo. Nothing is left of the other two.
    assert_eq!((asked.stored_there().await, asked.files().await), (4, 0));
    let arrival = "SELECT concat_ws(' ', missing_files::text, has_rental_without_party, \
                   (SELECT count(ending_reason) FROM properties.rentals WHERE workspace_id = a.workspace_id)) \
                   FROM properties.arrivals a";
    assert_eq!(text(&asked.pool, arrival).await, "{contract} t 0");
}

/// The full restore keeps the package of the property, and may lose him and the property in the agency.
#[sqlx::test(migrations = false)]
async fn a_property_arrives_after_a_restore_that_lost_its_owner(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    let mut tx = asked.pool.begin().await.unwrap();
    for sql in [
        "SET LOCAL session_replication_role = replica",
        "DELETE FROM customers.arrivals",
        "DELETE FROM customers.contacts WHERE id IN (SELECT contact_id FROM customers.departure_packages)",
    ] {
        sqlx::query(sql).execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();
    asked.arrive_properties().await;
    assert_eq!(
        asked.there().await,
        "properties 1, owners 0, authorizations 0, rentals 1 lost 1, files 1, photos 1"
    );
    assert_eq!((asked.stored_there().await, asked.files().await), (4, 0));
}

/// Rui arrived after the backup and was erased in the individual account. The property still waited in the agency, for
/// its rental to end, and is only copied after the full restore.
async fn restored_after_rui_was_erased(asked: &Asked) -> Asked {
    asked
        .run("UPDATE properties.rentals SET ended_on = NULL, ending_reason = NULL")
        .await;
    asked.copy().await;
    asked.open_account(&asked.people[1]).await;
    let mut restored = asked.backup().await;
    restored.context.storage = asked.context.storage.clone();
    asked.arrive().await;
    let erased = "UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() WHERE id = \
         (SELECT a.contact_id FROM customers.arrivals a JOIN customers.departure_packages k ON k.id = a.package_id \
         JOIN customers.contacts c ON c.id = k.contact_id WHERE c.name = 'Cliente Inventada')";
    let erased = sqlx::query(erased).execute(&asked.pool).await.unwrap();
    assert_eq!(erased.rows_affected(), 1);
    keep_from(&asked.pool, &restored.pool).await;
    // Long ago: a rental that ended less than 5 years ago would keep the copy.
    restored
        .run(
            "UPDATE properties.rentals SET starts_on = '2010-01-01', term_started_on = '2010-01-01', \
             ended_on = current_date - interval '6 years', ending_reason = 'Fim'",
        )
        .await;
    restored.copy_properties().await;
    let waits = "SELECT count(content)::text FROM properties.departure_packages";
    assert_eq!(text(&restored.pool, waits).await, "1");
    restored
}

const ERASED_PACKAGES: &str =
    "SELECT concat(count(erased_at), ' of ', count(*)) FROM properties.departure_packages";

#[sqlx::test(migrations = false)]
async fn a_property_copied_after_a_restore_does_not_bring_the_address_of_who_was_erased(
    pool: PgPool,
) {
    let asked = Asked::with_a_whole_property(pool).await;
    let restored = restored_after_rui_was_erased(&asked).await;
    restored.arrive_properties().await;
    assert_eq!(restored.there().await, NOTHING);
    assert_eq!(text(&restored.pool, ERASED_PACKAGES).await, "1 of 1");
    restored.dropped(&asked).await;
}

/// Lia owns it with Rui and is only erased after the restore, while she waits.
#[sqlx::test(migrations = false)]
async fn a_restore_between_the_two_owners_who_were_erased_changes_nothing(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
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
    let restored = restored_after_rui_was_erased(&asked).await;
    restored.arrive_properties().await;
    assert_eq!(text(&restored.pool, ERASED_PACKAGES).await, "0 of 1");
    let erased = "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, checked_at, erased_at) \
         SELECT gen_random_uuid(), workspace_id, id, $1, now(), now() FROM customers.departures \
         ON CONFLICT (departure_id, contact_id) DO UPDATE SET content = NULL, erased_at = now()";
    let erased = sqlx::query(erased).bind(lia).execute(&restored.pool).await;
    assert_eq!(erased.unwrap().rows_affected(), 1);
    restored.arrive_properties().await;
    assert_eq!(restored.there().await, NOTHING);
    assert_eq!(text(&restored.pool, ERASED_PACKAGES).await, "1 of 1");
    restored.dropped(&asked).await;
}

/// Only the package says when it left, and the authorization of the agency still ends.
#[sqlx::test(migrations = false)]
async fn a_property_that_a_restore_lost_in_the_agency_arrives_from_its_package(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    asked
        .run("DELETE FROM properties.departure_properties")
        .await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, ALL);
    let ended = "SELECT coalesce((SELECT a.ended_on = greatest((k.checked_at AT TIME ZONE 'America/Sao_Paulo')::date, a.starts_on) \
                 FROM properties.authorizations a JOIN properties.arrivals r ON r.workspace_id = a.workspace_id \
                 JOIN properties.departure_packages k ON k.id = r.package_id), false)::text";
    assert_eq!(text(&asked.pool, ended).await, "true");
}

/// He holds the record there: whoever removes him waits, and then the property already names him.
#[sqlx::test(migrations = false)]
async fn who_is_removed_during_the_arrival_waits_for_it(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    let arrive = asked.arrive_properties();
    one_behind_the_other_at(
        &asked.pool,
        "properties.arrivals",
        arrive,
        asked.run(REMOVE_RUI),
    )
    .await;
    assert_eq!(asked.there().await, ALL);
}

#[sqlx::test(migrations = false)]
async fn two_arrivals_at_once_deliver_one_property(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    tokio::join!(asked.arrive_properties(), asked.arrive_properties());
    // Each may have found the photo in the hands of the other.
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, ALL);
    assert_eq!((asked.stored_there().await, asked.files().await), (6, 0));
}

#[sqlx::test(migrations = false)]
async fn photos_wait_for_room_and_the_property_does_not(pool: PgPool) {
    let mut asked = Asked::about_to_arrive(pool).await;
    asked.with_space(1);
    asked.arrive_properties().await;
    assert_eq!(
        asked.there().await,
        ALL.replace("photos 1", "photos 0"),
        "the property does not wait"
    );
    assert_eq!(
        (asked.stored_there().await, asked.files().await),
        (3, 3),
        "nothing is copied without room"
    );
    asked.with_space(1_000_000_000);
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, ALL);
    assert_eq!((asked.stored_there().await, asked.files().await), (6, 0));
}

#[sqlx::test(migrations = false)]
async fn a_photo_that_the_broker_sent_again_does_not_repeat(pool: PgPool) {
    let mut asked = Asked::about_to_arrive(pool).await;
    asked.with_space(1);
    asked.arrive_properties().await;
    // The same one, sent while the package waited for room.
    asked
        .run(
            "INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, \
             batch_id, batch_place, position, status, content_type, sha256, size_bytes, versions_bytes, version_widths, \
             version_heights, attempts, next_attempt_at, created_at, updated_at) SELECT uuidv7(), a.workspace_id, \
             a.property_id, uuidv7(), uuidv7(), uuidv7(), uuidv7(), 1, 1, 'ready', 'image/jpeg', f.sha256, 1, 1, \
             '{480}', '{320}', 1, now(), now(), now() FROM properties.arrivals a \
             JOIN properties.departure_package_files f ON f.package_id = a.package_id AND f.kind = 'photo'",
        )
        .await;
    asked.with_space(1_000_000_000);
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, ALL);
    assert_eq!((asked.stored_there().await, asked.files().await), (3, 0));
}

#[sqlx::test(migrations = false)]
async fn the_broker_checks_what_arrived_once(pool: PgPool) {
    let mut asked = Asked::about_to_arrive(pool).await;
    asked.run(REMOVE_RUI).await;
    // The photo waits, for the album to say so.
    asked.with_space(1);
    asked.arrive_properties().await;
    let session = asked.people[1].sign_in(&asked.router).await;
    let read = async |uri: &str| {
        let (status, answer) = get_as(&asked.router, &session, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri} {answer}");
        answer
    };
    let own = property(&asked.router, &session, json!({})).await;
    let of_own = read(&format!("/api/properties/{own}/arrival")).await;
    assert_eq!(of_own["data"], Value::Null, "it did not arrive");

    let pending = "/api/properties?arrival=pending";
    let listed = read(pending).await;
    assert_eq!(listed["meta"]["total"], 1, "{listed}");
    let id = listed["data"][0]["id"].as_str().unwrap().to_owned();
    let new = async || {
        let listed = read("/api/properties?status=all").await;
        let lines = listed["data"].as_array().unwrap().iter();
        let new = lines.filter(|line| line["is_new_arrival"] == true);
        new.map(|line| line["id"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(new().await, [json!(id)]);

    let uri = format!("/api/properties/{id}/arrival");
    let card = read(&uri).await["data"].clone();
    assert!(card["arrived_at"].is_string(), "{card}");
    assert_eq!(card["reviewed_at"], Value::Null);
    assert_eq!(card["missing_files_count"], 1);
    assert_eq!(card["missing_files"], json!(["contract"]));
    assert_eq!(card["has_rental_without_party"], true);
    let said = card.as_object().unwrap().len();
    assert_eq!(said, 6, "never a name or where it came from: {card}");

    asked.run("DELETE FROM kernel.outbox").await;
    let reviewed = format!("{uri}/reviewed");
    for _ in 0..2 {
        let (status, answer) = call(&asked.router, &session, "POST", &reviewed, json!({})).await;
        assert_eq!(status, 204, "{answer}");
    }
    let audited = "SELECT count(*)::text FROM kernel.outbox";
    assert_eq!(
        text(&asked.pool, audited).await,
        "1",
        "the first time stays"
    );
    assert!(read(&uri).await["data"]["reviewed_at"].is_string());
    assert_eq!(read(pending).await["meta"]["total"], 0);
    assert_eq!(new().await, Vec::<Value>::new());
    let of_own = format!("/api/properties/{own}/arrival/reviewed");
    let (status, _) = call(&asked.router, &session, "POST", &of_own, json!({})).await;
    assert_eq!(status, 404, "it did not arrive");
}

#[sqlx::test(migrations = false)]
async fn the_album_says_why_a_photo_has_not_arrived(pool: PgPool) {
    let mut asked = Asked::about_to_arrive(pool).await;
    asked.with_space(1);
    asked.arrive_properties().await;
    let session = asked.people[1].sign_in(&asked.router).await;
    let served = |account_bytes, packages| {
        let auth = auth_context(asked.app.clone(), asked.emails.clone(), Arc::default());
        let router = http::router(
            asked.app.clone(),
            auth,
            CustomersContext {
                departures: customers::DepartureSwitches {
                    packages,
                    ..customers::DepartureSwitches::default()
                },
                ..asked.context.clone()
            },
            assistant_on(),
            PhotoSpace {
                account_bytes,
                ..roomy()
            },
            UploadLimits::default(),
            BodyLimits::default(),
        );
        showing_the_active_account(router)
    };
    let id = "SELECT property_id::text FROM properties.arrivals";
    let uri = format!("/api/properties/{}/photos", text(&asked.pool, id).await);
    let waiting = async |router: &Router| {
        let (status, album) = get_as(router, &session, &uri).await;
        assert_eq!(status, StatusCode::OK, "{album}");
        album["meta"]["photos_waiting"].clone()
    };
    let says = |reason: &str| json!({ "count": 1, "reason": reason });
    let ample = roomy().account_bytes;
    assert_eq!(waiting(&served(ample, true)).await, says("arriving"));
    assert_eq!(waiting(&served(ample, false)).await, says("paused"));
    for is_on in [true, false] {
        let full = served(1, is_on);
        assert_eq!(waiting(&full).await, says("no_space"), "{is_on}");
    }
    let full = served(1, false);
    // 40 there already: what the person can act on, also without space.
    asked
        .run(
            "INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, \
             batch_id, batch_place, position, status, content_type, sha256, size_bytes, versions_bytes, version_widths, \
             version_heights, attempts, next_attempt_at, created_at, updated_at) SELECT uuidv7(), a.workspace_id, \
             a.property_id, uuidv7(), uuidv7(), uuidv7(), uuidv7(), n, n, 'preparing', 'image/jpeg', \
             sha256(n::text::bytea), 1, 0, '{}', '{}', 1, now(), now(), now() \
             FROM properties.arrivals a, generate_series(1, 40) AS n",
        )
        .await;
    assert_eq!(waiting(&full).await, says("too_many"));
    asked.run("DELETE FROM properties.photos").await;
    asked.with_space(1_000_000_000);
    asked.arrive_properties().await;
    assert_eq!(waiting(&asked.router).await, Value::Null);
}

/// What the list says of what is on the way: customers, properties, late, and the term of the documents.
async fn on_the_way(asked: &Asked, router: &Router) -> Value {
    let session = asked.people[1].sign_in(router).await;
    let (status, listed) = get_as(router, &session, "/api/departures").await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let one = &listed["data"][0];
    let says = |field: &str| one[field].clone();
    json!([
        [says("customers_waiting"), says("customers_arrived")],
        [says("properties_total"), says("properties_arrived")],
        says("is_late"),
        [says("documents_until"), says("documents_until_customers")],
    ])
}

#[sqlx::test(migrations = false)]
async fn who_left_reads_what_waits_and_what_arrived_and_the_agency_does_not(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let page = async || {
        let session = asked.people[1].sign_in(&asked.router).await;
        let uri = asked.departure_of(&asked.people[1]).await;
        let uri = uri.trim_end_matches("/requests");
        let (_, page) = get_as(&asked.router, &session, uri).await;
        page["properties"][0]["arrived_as"].clone()
    };
    let says = async || on_the_way(&asked, &asked.router).await;
    let waits = json!([[1, 0], [1, 0], false, [null, 0]]);
    assert_eq!(says().await, waits, "not copied yet");
    asked.copy().await;
    asked.copy_properties().await;
    // Nothing is late while there is nowhere to arrive.
    asked
        .run("UPDATE customers.departure_packages SET checked_at = now() - interval '2 days'")
        .await;
    asked
        .run("UPDATE properties.departure_packages SET checked_at = now() - interval '2 days'")
        .await;
    assert_eq!(says().await, waits);
    asked.open_account(&asked.people[1]).await;
    assert_eq!(says().await, waits);
    asked
        .run("UPDATE auth.members SET created_at = now() - interval '2 days' WHERE kind = 'individual'")
        .await;
    assert_eq!(says().await, json!([[1, 0], [1, 0], true, [null, 0]]));
    asked.arrive().await;
    assert_eq!(
        says().await,
        json!([[0, 1], [1, 0], true, [null, 0]]),
        "the property is still late"
    );
    assert_eq!(page().await, Value::Null);

    asked.arrive_properties().await;
    assert_eq!(says().await, json!([[0, 1], [1, 1], false, [null, 0]]));
    let there = "SELECT concat(id, ' IM-', lpad(code_number::text, 4, '0')) FROM properties.properties p \
                 WHERE EXISTS (SELECT FROM properties.arrivals a WHERE a.property_id = p.id)";
    let there = text(&asked.pool, there).await;
    let (id, code) = there.split_once(' ').unwrap();
    assert_eq!(page().await, json!({ "property_id": id, "code": code }));

    let uri = asked.departure_of(&asked.people[1]).await;
    let uri = uri.replace("/departures/", "/member-departures/");
    let uri = uri.trim_end_matches("/requests");
    let (status, of_agency) = get_as(&asked.router, &asked.of_ana, uri).await;
    assert_eq!(status, StatusCode::OK, "{of_agency}");
    let said = of_agency.to_string();
    for never in [
        "arrived",
        "waiting",
        "is_late",
        "documents_until",
        "paused",
        id,
    ] {
        assert!(!said.contains(never), "{never}: {said}");
    }
}

#[sqlx::test(migrations = false)]
async fn who_left_reads_that_nothing_is_delivered_for_now(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let uri = asked.departure_of(&asked.people[1]).await;
    let uri = uri.trim_end_matches("/requests");
    for packages in [true, false] {
        let auth = auth_context(asked.app.clone(), Arc::default(), Arc::default());
        let mut context = customers_context(&asked.app, &auth);
        context.departures.packages = packages;
        let router = http::router(
            asked.app.clone(),
            auth,
            context,
            assistant_on(),
            roomy(),
            UploadLimits::default(),
            BodyLimits::default(),
        );
        let router = showing_the_active_account(router);
        let session = asked.people[1].sign_in(&router).await;
        let (_, listed) = get_as(&router, &session, "/api/departures").await;
        let (_, page) = get_as(&router, &session, uri).await;
        for shown in [&listed["data"][0], &page["data"]] {
            assert_eq!(shown["is_delivery_paused"], !packages, "{shown}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_page_says_the_day_of_the_documents_only_while_the_term_runs(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let auth = auth_context(asked.app.clone(), Arc::default(), Arc::default());
    let mut context = customers_context(&asked.app, &auth);
    context.departures = customers::DepartureSwitches {
        packages: true,
        originals: true,
        waits: true,
    };
    let with_term = http::router(
        asked.app.clone(),
        auth,
        context,
        assistant_on(),
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    );
    let with_term = showing_the_active_account(with_term);
    let until = async |router: &Router| on_the_way(&asked, router).await[3].clone();
    asked.copy().await;
    assert_eq!(
        until(&with_term).await,
        json!([null, 0]),
        "the property has no copy yet"
    );
    asked.copy_properties().await;
    let day = clock::business_date(clock::now()) + time::Duration::days(90);
    assert_eq!(until(&with_term).await, json!([day.to_string(), 1]));
    assert_eq!(until(&asked.router).await, json!([null, 0]), "off");
    let erased = async || {
        let session = asked.people[1].sign_in(&asked.router).await;
        let (_, listed) = get_as(&asked.router, &session, "/api/departures").await;
        listed["data"][0]["documents_erased_customers"].clone()
    };
    assert_eq!(erased().await, 0);
    asked
        .run("UPDATE customers.departure_packages SET documents_erased_on = current_date, erased_blocks = '{}'")
        .await;
    assert_eq!(erased().await, 1);
    asked
        .run("UPDATE customers.departure_packages SET documents_erased_on = NULL, erased_blocks = NULL")
        .await;
    asked.open_account(&asked.people[1]).await;
    assert_eq!(until(&with_term).await, json!([null, 0]), "it arrives");
}
