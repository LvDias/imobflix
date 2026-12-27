//! The full restore after the term erased the original of a property, by the routines and not by SQL.
use std::collections::HashMap;

use sqlx::Row;
use sqlx::postgres::PgRow;

use super::property_copies::EXPIRED;
use super::*;
use crate::tests::restore::{command_between, keep_from, run};

const ALL: &str = "properties 1, owners 1, authorizations 1, rentals 1 lost 0, files 3, photos 1";
/// Of the property in the agency: emptied, marked by the term, and its owners.
const ORIGINAL: &str = "SELECT concat_ws(' ', p.anonymized_at IS NOT NULL, d.original_erased_at IS NOT NULL, \
    (SELECT count(*) FROM properties.owners o WHERE o.property_id = p.id)) \
    FROM properties.departure_properties d JOIN properties.properties p ON p.id = d.property_id";
const ERASED: &str = "t t 0";
const THERE_IS_ONE: &str = "f f 1";
const NOWHERE: &str = "property that arrived in an individual account and has nowhere to come from";
const BEFORE_TERM: &str =
    include_str!("../../../../../../../docs/conventions/customers-ownership.md");

/// The files of the backup, by the path that the guide shows.
type Bucket = HashMap<String, (Uuid, String, Vec<u8>)>;

impl Asked {
    async fn original(&self) -> String {
        text(&self.pool, ORIGINAL).await
    }

    async fn bucket(&self) -> Bucket {
        let departure = "SELECT id::text FROM customers.departures LIMIT 1";
        let departure: Uuid = text(&self.pool, departure).await.parse().unwrap();
        let agency = self.agency().await;
        let mut bucket = Bucket::new();
        for (owner, folder) in [
            (agency, "contact-documents"),
            (agency, "property-documents"),
            (agency, "property-authorizations"),
            (agency, "property-rentals"),
            (agency, "property-photos"),
            (departure, "departure-packages"),
            (departure, "departure-property-packages"),
        ] {
            let storage = &self.context.storage;
            for key in storage.list(owner, folder).await.unwrap() {
                let bytes = storage.read(owner, &key).await.unwrap().unwrap();
                bucket.insert(format!("{owner}/{key}"), (owner, key, bytes));
            }
        }
        bucket
    }

    /// The database goes back, and the bucket stays as it is now.
    async fn goes_back_to(&self, restored: &mut Asked) -> Vec<PgRow> {
        restored.context.storage = self.context.storage.clone();
        keep_from(&self.pool, &restored.pool).await
    }

    /// Only what the commands of the guide ask for. Returns how many.
    async fn puts_back(&self, lists: &[PgRow], bucket: &Bucket) -> usize {
        let mut put_back = 0;
        for (line, from) in [
            (
                "file of a customer who arrives again, to put back",
                "SELECT p.departure_id",
            ),
            (
                "file of a property that arrives again, to put back",
                "SELECT k.departure_id",
            ),
        ] {
            let ids = listed(lists, line);
            if ids.is_empty() {
                continue;
            }
            let start = format!(
                "WITH listed (id) AS (VALUES ('<id>'::uuid), ('<id>'))\n   {from} || '/' || f.storage_key"
            );
            let command = with_ids(command_between(&start, "\n   SQL"), &ids);
            for row in run(&self.pool, &command).await {
                let path: String = row.get(0);
                let found = bucket.get(&path);
                let (owner, key, bytes) =
                    found.unwrap_or_else(|| panic!("not in the copy: {path}"));
                let storage = &self.context.storage;
                let put = storage.put(*owner, key, bytes.clone(), "application/pdf");
                put.await.unwrap();
                put_back += 1;
            }
        }
        put_back
    }

    /// The hourly routines, in their order.
    async fn delivers(&self) {
        self.copy().await;
        self.copy_properties().await;
        self.arrive().await;
        self.arrive_properties().await;
    }
}

fn listed(lists: &[PgRow], line: &str) -> Vec<Uuid> {
    let of_line = lists.iter().filter(|row| {
        row.try_get::<String, _>("lost")
            .is_ok_and(|lost| lost == line)
    });
    of_line.map(|row| row.get("id")).collect()
}

fn with_ids(command: &str, ids: &[Uuid]) -> String {
    let ids: Vec<String> = ids.iter().map(|id| format!("('{id}'::uuid)")).collect();
    let example = "('<id>'::uuid), ('<id>')";
    assert!(command.contains(example), "{command}");
    command.replace(example, &ids.join(", "))
}

/// Bia already has her individual account, and nothing was copied yet.
async fn left(pool: PgPool) -> Asked {
    let asked = Asked::with_a_whole_property(pool).await;
    asked.open_account(&asked.people[1]).await;
    asked
}

#[sqlx::test(migrations = false)]
async fn an_original_erased_after_the_backup_stays_erased_and_its_package_arrives(pool: PgPool) {
    let asked = left(pool).await;
    asked.copy().await;
    asked.copy_properties().await;
    let mut restored = asked.backup().await;
    assert_eq!(restored.original().await, THERE_IS_ONE);
    asked.originals(31).await;
    assert_eq!(asked.original().await, ERASED);

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.puts_back(&lists, &Bucket::new()).await, 0);
    for _ in 0..2 {
        assert_eq!(restored.original().await, ERASED);
        assert_eq!(restored.files().await, 6);
        restored.originals(32).await;
    }
    restored.delivers().await;
    assert_eq!(restored.there().await, ALL);
    restored.dropped(&asked).await;
}

/// The backup has neither the package nor that the original was erased.
#[sqlx::test(migrations = false)]
async fn a_package_made_after_the_backup_is_not_lost_with_the_original(pool: PgPool) {
    let asked = left(pool).await;
    let mut restored = asked.backup().await;
    asked.copy().await;
    asked.copy_properties().await;
    asked.originals(31).await;
    assert_eq!(asked.original().await, ERASED);

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.puts_back(&lists, &Bucket::new()).await, 0);
    assert_eq!(restored.original().await, ERASED);
    restored.delivers().await;
    assert_eq!(restored.there().await, ALL);
    restored.dropped(&asked).await;
}

/// The arrival is lost with the restore, and the original does not exist any more: the package of the backup does.
#[sqlx::test(migrations = false)]
async fn a_property_whose_arrival_was_lost_comes_from_the_package_of_the_backup(pool: PgPool) {
    let asked = left(pool).await;
    asked.copy().await;
    asked.copy_properties().await;
    let mut restored = asked.backup().await;
    let bucket = asked.bucket().await;
    asked.delivers().await;
    asked.originals(31).await;
    assert_eq!(asked.original().await, ERASED);
    assert_eq!((asked.there().await, asked.files().await), (ALL.into(), 0));

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.puts_back(&lists, &bucket).await, 6);
    assert_eq!(restored.original().await, ERASED);
    restored.delivers().await;
    assert_eq!(restored.there().await, ALL);
    restored.dropped(&asked).await;
}

/// The backup is from before the copy: only the original there has the property.
#[sqlx::test(migrations = false)]
async fn a_property_whose_package_was_lost_comes_from_the_original_of_the_backup(pool: PgPool) {
    let asked = left(pool).await;
    let mut restored = asked.backup().await;
    let bucket = asked.bucket().await;
    asked.delivers().await;
    asked.originals(31).await;
    assert_eq!(asked.original().await, ERASED);
    assert_eq!(asked.there().await, ALL);

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.puts_back(&lists, &bucket).await, 6);
    assert_eq!(restored.original().await, THERE_IS_ONE);
    // Without a copy outside, the term does not reach it.
    restored.originals(40).await;
    assert_eq!(restored.original().await, THERE_IS_ONE);
    restored.delivers().await;
    assert_eq!(restored.there().await, ALL);
    restored.originals(31).await;
    assert_eq!(restored.original().await, ERASED);
    assert_eq!(restored.there().await, ALL);
    restored.dropped(&asked).await;
}

/// The backup is from before the customer and the property were registered, and the term erased both originals: the
/// packages are the only copy there is, and nothing in the agency points to them.
#[sqlx::test(migrations = false)]
async fn a_property_registered_after_the_backup_arrives_from_the_only_copy(pool: PgPool) {
    let asked = left(pool).await;
    let mut restored = asked.backup().await;
    run(
        &restored.pool,
        "TRUNCATE customers.contacts, properties.properties CASCADE",
    )
    .await;
    asked.copy().await;
    asked.copy_properties().await;
    asked.originals(31).await;
    assert_eq!(asked.original().await, ERASED);
    assert_eq!(asked.copies().await, "agency false, waits 1");

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.puts_back(&lists, &Bucket::new()).await, 0);
    let in_the_agency = "SELECT concat_ws(' ', (SELECT count(*) FROM customers.contacts), \
        (SELECT count(*) FROM properties.properties))";
    assert_eq!(text(&restored.pool, in_the_agency).await, "0 0");
    restored.clean_up().await;
    restored.originals(32).await;
    assert_eq!(restored.files().await, 6);
    restored.delivers().await;
    assert_eq!(restored.there().await, ALL);
    restored.dropped(&asked).await;
}

/// Rui arrived before the backup, and Lia and the property after it. Nothing is left in the agency.
#[sqlx::test(migrations = false)]
async fn a_property_waits_again_for_the_owner_whose_arrival_was_lost(pool: PgPool) {
    let asked = left(pool).await;
    asked.copy().await;
    asked.arrive().await;
    asked.with_lia().await;
    asked.copy().await;
    asked.copy_properties().await;
    let mut restored = asked.backup().await;
    let bucket = asked.bucket().await;
    asked.delivers().await;
    let of_both = ALL.replace("owners 1", "owners 2");
    assert_eq!(asked.there().await, of_both);
    asked.originals(31).await;
    assert_eq!(asked.original().await, ERASED);

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.puts_back(&lists, &bucket).await, 6);
    assert_eq!(restored.original().await, ERASED);
    restored.arrive_properties().await;
    assert!(restored.there().await.starts_with("properties 0,"));
    assert_eq!(restored.files().await, 6);
    restored.delivers().await;
    assert_eq!(restored.there().await, of_both);
    restored.dropped(&asked).await;
}

/// The backup is from before the departure. Nothing delivers the property by itself, and a person is told.
#[sqlx::test(migrations = false)]
async fn a_property_with_nowhere_to_come_from_is_listed(pool: PgPool) {
    let asked = left(pool).await;
    let mut restored = asked.backup().await;
    restored
        .run("DELETE FROM properties.departure_properties")
        .await;
    asked.delivers().await;
    asked.originals(31).await;
    assert_eq!(asked.there().await, ALL);

    let lists = asked.goes_back_to(&mut restored).await;
    let property = "SELECT property_id::text FROM properties.departure_properties";
    let property: Uuid = text(&asked.pool, property).await.parse().unwrap();
    assert_eq!(listed(&lists, NOWHERE), [property]);
    assert_eq!(restored.original().await, ERASED);
    restored.dropped(&asked).await;
}

/// The guide keeps the term off until the files are back. When it runs before that, the only original there is stays.
#[sqlx::test(migrations = false)]
async fn the_term_before_the_files_are_back_keeps_the_original_of_the_backup(pool: PgPool) {
    let asked = left(pool).await;
    let mut restored = asked.backup().await;
    let bucket = asked.bucket().await;
    asked.delivers().await;
    asked.originals(31).await;
    assert_eq!(asked.original().await, ERASED);

    let lists = asked.goes_back_to(&mut restored).await;
    restored.delivers().await;
    restored.originals(40).await;
    assert_eq!(restored.packaged().await, "0 0 0");
    assert_eq!(restored.original().await, THERE_IS_ONE);
    assert_eq!(restored.puts_back(&lists, &bucket).await, 6);
    restored.delivers().await;
    assert_eq!(restored.there().await, ALL);
    restored.originals(31).await;
    assert_eq!(restored.original().await, ERASED);
    assert_eq!(restored.there().await, ALL);
    restored.dropped(&asked).await;
}

/// The restore erases the original again, so the package of the backup is the only copy.
#[sqlx::test(migrations = false)]
async fn a_delivery_before_the_files_are_back_keeps_the_package_of_the_backup(pool: PgPool) {
    let asked = left(pool).await;
    asked.copy().await;
    asked.copy_properties().await;
    let packed = asked.packaged().await;
    let mut restored = asked.backup().await;
    let bucket = asked.bucket().await;
    asked.delivers().await;
    asked.originals(31).await;
    assert_eq!(asked.original().await, ERASED);

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.original().await, ERASED);
    restored.delivers().await;
    assert!(restored.there().await.starts_with("properties 0,"));
    assert_eq!(restored.packaged().await, packed);
    assert_eq!(restored.puts_back(&lists, &bucket).await, 6);
    restored.delivers().await;
    assert_eq!(restored.there().await, ALL);
    restored.dropped(&asked).await;
}

/// The property arrived after the backup and its photo did not: only the other files left the bucket.
#[sqlx::test(migrations = false)]
async fn a_photo_on_its_way_arrives_with_the_property_that_arrives_again(pool: PgPool) {
    let mut asked = left(pool).await;
    asked.copy().await;
    asked.copy_properties().await;
    let mut restored = asked.backup().await;
    let bucket = asked.bucket().await;
    asked.with_space(1);
    asked.delivers().await;
    assert_eq!(asked.there().await, ALL.replace("photos 1", "photos 0"));
    asked.originals(31).await;
    assert_eq!(asked.original().await, ERASED);

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.files().await, 3);
    assert_eq!(restored.puts_back(&lists, &bucket).await, 3);
    restored.delivers().await;
    assert_eq!(restored.there().await, ALL);
    assert_eq!(restored.files().await, 0);
    restored.dropped(&asked).await;
}

/// The backup already has the property in the individual account, and its photo on the way.
async fn a_photo_arrives_once(pool: PgPool, before_the_restore: bool) {
    let mut asked = left(pool).await;
    asked.copy().await;
    asked.copy_properties().await;
    asked.with_space(1);
    asked.delivers().await;
    assert_eq!(asked.there().await, ALL.replace("photos 1", "photos 0"));
    let mut restored = asked.backup().await;
    if before_the_restore {
        asked.with_space(1_000_000_000);
        asked.arrive_properties().await;
        assert_eq!(asked.there().await, ALL);
    }
    let stored = asked.stored_there().await;
    let of_the_photo = if before_the_restore { 0 } else { 3 };

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.puts_back(&lists, &Bucket::new()).await, 0);
    restored.originals(31).await;
    assert_eq!(restored.original().await, ERASED);
    for _ in 0..2 {
        restored.arrive_properties().await;
        assert_eq!(restored.there().await, ALL);
        assert_eq!(restored.files().await, 0);
        assert_eq!(restored.stored_there().await, stored + of_the_photo);
    }
    restored.dropped(&asked).await;
}

#[sqlx::test(migrations = false)]
async fn a_photo_on_its_way_at_the_restore_arrives_after_it(pool: PgPool) {
    a_photo_arrives_once(pool, false).await;
}

#[sqlx::test(migrations = false)]
async fn a_photo_that_arrived_since_the_backup_does_not_repeat(pool: PgPool) {
    a_photo_arrives_once(pool, true).await;
}

/// Decided and copied after the backup, which knows of neither.
#[sqlx::test(migrations = false)]
async fn a_file_decided_as_lost_before_the_restore_still_counts_for_the_term(pool: PgPool) {
    let asked = left(pool).await;
    let mut restored = asked.backup().await;
    let (of, agency) = (asked.left_property().await, asked.agency().await);
    let key = "property-documents/iptu.pdf";
    let document = text(&asked.pool, "SELECT id::text FROM properties.documents").await;
    let storage = &asked.context.storage;
    storage.delete(agency, key).await.unwrap();
    let lost = format!("accept {of} --decided-by Luan --reason lost --file {document}");
    let held = clock::now() - time::Duration::hours(25);
    asked.property_command(&lost, held).await.unwrap();
    asked.copy().await;
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 5 1 landlord,owner,signer");

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.puts_back(&lists, &Bucket::new()).await, 0);
    // The one nobody had is there again: it may be the only one.
    let found = storage.put(agency, key, b"iptu".to_vec(), "application/pdf");
    found.await.unwrap();
    restored.originals(31).await;
    assert_eq!(restored.original().await, THERE_IS_ONE);
    storage.delete(agency, key).await.unwrap();
    restored.originals(32).await;
    assert_eq!(restored.original().await, ERASED);
    restored.delivers().await;
    assert_eq!(restored.there().await, ALL.replace("files 3", "files 2"));
    restored.dropped(&asked).await;
}

/// The file was lost outside, and the broker got the one of the agency by hand.
#[sqlx::test(migrations = false)]
async fn a_file_given_by_hand_before_the_restore_does_not_hold_the_term(pool: PgPool) {
    let asked = left(pool).await;
    asked.copy().await;
    asked.copy_properties().await;
    let mut restored = asked.backup().await;
    let of = asked.left_property().await;
    let packed = "SELECT concat_ws(' ', of_id, storage_key) FROM properties.departure_package_files WHERE kind = 'document'";
    let packed = text(&asked.pool, packed).await;
    let (document, outside) = packed.split_once(' ').unwrap();
    let departure = of.split(' ').next().unwrap().parse().unwrap();
    let storage = &asked.context.storage;
    storage.delete(departure, outside).await.unwrap();
    asked.originals(31).await;
    assert_eq!(asked.original().await, THERE_IS_ONE, "nobody decided");
    let by_hand = format!("accept {of} --decided-by Luan --reason by-hand --file {document}");
    let held = clock::now() - time::Duration::hours(25);
    asked.property_command(&by_hand, held).await.unwrap();

    let lists = asked.goes_back_to(&mut restored).await;
    assert_eq!(restored.puts_back(&lists, &Bucket::new()).await, 0);
    restored.originals(31).await;
    assert_eq!(restored.original().await, ERASED);
    // One round gives up the file, and the next one goes on without it.
    for _ in 0..2 {
        restored.delivers().await;
    }
    assert_eq!(restored.there().await, ALL.replace("files 3", "files 2"));
    restored.dropped(&asked).await;
}

/// The command to run before turning the term on: how many properties go, and how many files have no copy.
async fn before_the_term(asked: &Asked) -> (i64, i64) {
    let start = BEFORE_TERM.find("WITH due AS (").unwrap();
    let end = start + BEFORE_TERM[start..].find("\nSQL").unwrap();
    let rows = run(&asked.pool, &BEFORE_TERM[start..end]).await;
    (
        rows[0].get("properties_that_go"),
        rows[0].get("property_files_only_here"),
    )
}

async fn left_long_ago(asked: &Asked) {
    for sql in [
        "UPDATE properties.departure_properties SET left_at = now() - interval '40 days'",
        "UPDATE properties.departure_packages SET checked_at = now() - interval '10 days'",
    ] {
        asked.run(sql).await;
    }
}

#[sqlx::test(migrations = false)]
async fn a_property_with_a_copy_of_every_file_has_none_only_in_the_agency(pool: PgPool) {
    let asked = left(pool).await;
    asked.copy().await;
    asked.copy_properties().await;
    assert_eq!(before_the_term(&asked).await, (0, 0), "still in the term");
    left_long_ago(&asked).await;
    assert_eq!(before_the_term(&asked).await, (1, 0));
    asked.arrive().await;
    asked.arrive_properties().await;
    assert_eq!(asked.there().await, ALL);
    assert_eq!(before_the_term(&asked).await, (1, 0), "arrived");
}

/// Lia stayed: the paper she signed and the contract that names her are not copied, and the term would erase them.
#[sqlx::test(migrations = false)]
async fn the_files_that_name_who_stayed_are_counted_before_and_after_the_arrival(pool: PgPool) {
    let asked = left(pool).await;
    let lia = register(
        &asked.router,
        &asked.of_ana,
        "Lia Inventada",
        Some("agency"),
    )
    .await;
    for sql in [
        "INSERT INTO properties.authorization_signers (workspace_id, authorization_id, contact_id) \
         SELECT workspace_id, id, $1 FROM properties.authorizations",
        "INSERT INTO properties.rental_parties (workspace_id, rental_id, contact_id, role) \
         SELECT workspace_id, id, $1, 'tenant' FROM properties.rentals",
    ] {
        let named = sqlx::query(sql).bind(lia).execute(&asked.pool).await;
        assert_eq!(named.unwrap().rows_affected(), 1);
    }
    asked.copy().await;
    asked.copy_properties().await;
    left_long_ago(&asked).await;
    assert_eq!(before_the_term(&asked).await, (1, 2));
    asked.arrive().await;
    asked.arrive_properties().await;
    assert_eq!(before_the_term(&asked).await, (1, 2), "arrived");
}

/// Nobody who signed it goes, so the package does not have even its line.
#[sqlx::test(migrations = false)]
async fn an_authorization_that_nobody_who_left_gave_is_counted(pool: PgPool) {
    let asked = left(pool).await;
    let lia = register(
        &asked.router,
        &asked.of_ana,
        "Lia Inventada",
        Some("agency"),
    )
    .await;
    let signed = sqlx::query("UPDATE properties.authorization_signers SET contact_id = $1");
    let signed = signed.bind(lia).execute(&asked.pool).await;
    assert_eq!(signed.unwrap().rows_affected(), 1);
    asked.copy().await;
    asked.copy_properties().await;
    left_long_ago(&asked).await;
    assert_eq!(before_the_term(&asked).await, (1, 1));
}

/// Lia left too, and her package was erased: the contract that names her does not go, and once the property
/// arrives nothing of the package says so.
#[sqlx::test(migrations = false)]
async fn the_files_that_name_who_was_erased_outside_are_counted_after_the_arrival(pool: PgPool) {
    let asked = left(pool).await;
    asked.copy().await;
    let lia = register(
        &asked.router,
        &asked.of_ana,
        "Lia Inventada",
        Some("agency"),
    )
    .await;
    for sql in [
        "INSERT INTO properties.rental_parties (workspace_id, rental_id, contact_id, role) \
         SELECT workspace_id, id, $1, 'tenant' FROM properties.rentals",
        "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) \
         SELECT workspace_id, id, $1, now() FROM customers.departures",
        "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, checked_at, erased_at) \
         SELECT uuidv7(), workspace_id, id, $1, now(), now() FROM customers.departures",
        EXPIRED,
    ] {
        let added = sqlx::query(sql).bind(lia).execute(&asked.pool).await;
        assert_eq!(added.unwrap().rows_affected(), 1);
    }
    asked.copy_properties().await;
    left_long_ago(&asked).await;
    assert_eq!(before_the_term(&asked).await, (1, 1));
    asked.arrive().await;
    asked.arrive_properties().await;
    let arrived = "SELECT count(*)::text FROM properties.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "1");
    assert_eq!(before_the_term(&asked).await, (1, 1), "arrived");
}
