//! The operation goes on without a file of a property that left with its broker.
use time::{Duration, OffsetDateTime};

use super::lost_files::{decision, refusal};
use super::*;
use crate::lost_files;
use crate::lost_property_files::LostFilesOfProperties;

/// The decisions that did not end, and all of them.
const LOSSES: &str = "SELECT format('%s of %s', count(*) FILTER (WHERE ended_at IS NULL), count(*)) \
    FROM properties.departure_losses";

impl Asked {
    pub(super) async fn property_command(
        &self,
        args: &str,
        now: OffsetDateTime,
    ) -> Result<String, String> {
        let files = customers::LostPropertyFilesUseCase {
            files: Arc::new(LostFilesOfProperties(self.app.clone())),
            mailer: Arc::new(self.mailer()),
            storage: self.context.storage.clone(),
        };
        let args: Vec<String> = args.split(' ').map(str::to_owned).collect();
        lost_files::run_of_property(&args, &files, now).await
    }

    /// The departure and the property, as the command asks for them.
    pub(super) async fn left_property(&self) -> String {
        let of =
            "SELECT concat_ws(' ', departure_id, property_id) FROM properties.departure_properties";
        text(&self.pool, of).await
    }
}

#[sqlx::test(migrations = false)]
async fn a_property_is_copied_without_a_file_24_hours_after_the_decision(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let of = asked.left_property().await;
    let (agency, now) = (asked.agency().await, clock::now());
    let document = text(&asked.pool, "SELECT id::text FROM properties.documents").await;
    let signed = text(
        &asked.pool,
        "SELECT id::text FROM properties.authorizations",
    )
    .await;
    let lost = |id: &str| format!("accept {of} --decided-by Luan --reason lost --file {id}");
    let whole = asked.property_command(&lost(&document), now).await;
    assert!(refusal(whole).contains("there and whole"));

    let key = "property-documents/iptu.pdf";
    asked.context.storage.delete(agency, key).await.unwrap();
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "0 0 0");
    let shown = asked.property_command(&format!("show {of}"), now).await;
    let shown = shown.unwrap();
    let line = format!("{document} document outside not copied yet, original missing");
    assert!(shown.contains(&line), "{shown}");
    assert!(!shown.contains("iptu"), "{shown}");
    let id = Uuid::now_v7();
    for wrong in [
        lost(&signed),
        lost(&id.to_string()),
        format!("{} --file {document}", lost(&document)),
        format!("accept {of} --decided-by Luan --reason lost --arrived 1"),
        format!("accept {id} {id} --decided-by Luan --reason lost --file {document}"),
        format!("undo {id}"),
    ] {
        assert!(
            asked.property_command(&wrong, now).await.is_err(),
            "{wrong}"
        );
    }

    let recent = now - Duration::hours(23);
    let accepted = asked.property_command(&lost(&document), recent).await;
    let accepted = accepted.unwrap();
    let again = asked.property_command(&lost(&document), recent).await;
    assert!(refusal(again).contains("already decided"));
    let sent = asked.emails.sent();
    let told = &sent.last().unwrap().text;
    let property = of.split(' ').next_back().unwrap();
    assert!(told.contains(&format!("Imóvel: {property}")), "{told}");
    assert!(told.contains(decision(&accepted)), "{told}");
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "0 0 0");
    let undo = format!("undo {}", decision(&accepted));
    asked.property_command(&undo, now).await.unwrap();
    assert!(asked.property_command(&undo, now).await.is_err());

    let held = now - Duration::hours(25);
    asked
        .property_command(&lost(&document), held)
        .await
        .unwrap();
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 5 1 landlord,owner,signer");
    assert_eq!(text(&asked.pool, LOSSES).await, "0 of 2");

    asked.copy().await;
    asked.open_account(&asked.people[1]).await;
    asked.arrive().await;
    asked.arrive_properties().await;
    assert_eq!(
        asked.there().await,
        "properties 1, owners 1, authorizations 1, rentals 1 lost 0, files 2, photos 1"
    );
    let missing = "SELECT missing_files::text FROM properties.arrivals";
    assert_eq!(text(&asked.pool, missing).await, "{other}");
}

/// Nobody had the file, and it is in the agency again when the term comes.
#[sqlx::test(migrations = false)]
async fn a_property_stays_when_the_file_nobody_had_is_there_again(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let (of, agency) = (asked.left_property().await, asked.agency().await);
    let key = "property-documents/iptu.pdf";
    let document = text(&asked.pool, "SELECT id::text FROM properties.documents").await;
    let storage = &asked.context.storage;
    storage.delete(agency, key).await.unwrap();
    let lost = format!("accept {of} --decided-by Luan --reason lost --file {document}");
    let held = clock::now() - Duration::hours(25);
    asked.property_command(&lost, held).await.unwrap();
    asked.copy().await;
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 5 1 landlord,owner,signer");
    let found = storage.put(agency, key, b"iptu".to_vec(), "application/pdf");
    found.await.unwrap();
    let told = asked.emails.sent().len();
    asked.originals(31).await;
    assert_eq!(asked.property().await, super::owned_properties::WHOLE);
    assert_eq!(asked.emails.sent().len(), told + 1);
    storage.delete(agency, key).await.unwrap();
    asked.originals(32).await;
    assert_eq!(asked.property().await, super::owned_properties::EMPTIED);
}

/// The other sizes still open: decided as `lost`, they would keep the property in the agency for good.
#[sqlx::test(migrations = false)]
async fn a_photo_that_lost_one_size_is_only_given_by_hand(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let (of, agency) = (asked.left_property().await, asked.agency().await);
    let photo = text(&asked.pool, "SELECT id::text FROM properties.photos").await;
    let size = "SELECT concat('property-photos/', file_id, '/480.webp') FROM properties.photos";
    let size = text(&asked.pool, size).await;
    asked.context.storage.delete(agency, &size).await.unwrap();
    let accept =
        |reason: &str| format!("accept {of} --decided-by Luan --reason {reason} --file {photo}");
    let held = clock::now() - Duration::hours(25);
    let lost = asked.property_command(&accept("lost"), held).await;
    assert!(refusal(lost).contains("another size of the photo"));
    asked
        .property_command(&accept("by-hand"), held)
        .await
        .unwrap();
    asked.copy().await;
    asked.copy_properties().await;
    let told = asked.emails.sent().len();
    asked.originals(31).await;
    assert_eq!(asked.property().await, super::owned_properties::EMPTIED);
    assert_eq!(asked.emails.sent().len(), told);
}

/// The file is found after the decision, and goes as always. Lost again outside, it is decided again.
#[sqlx::test(migrations = false)]
async fn a_decided_file_that_is_there_after_all_is_copied(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let (of, agency) = (asked.left_property().await, asked.agency().await);
    let key = "property-documents/iptu.pdf";
    let document = text(&asked.pool, "SELECT id::text FROM properties.documents").await;
    asked.context.storage.delete(agency, key).await.unwrap();
    let lost = format!("accept {of} --decided-by Luan --reason lost --file {document}");
    let held = clock::now() - Duration::hours(25);
    asked.property_command(&lost, held).await.unwrap();
    let found = b"iptu".to_vec();
    let storage = &asked.context.storage;
    let kept = storage.put(agency, key, found, "application/pdf");
    kept.await.unwrap();
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, "1 6 0 landlord,owner,signer");
    assert_eq!(text(&asked.pool, LOSSES).await, "0 of 1");

    asked.copy().await;
    asked.open_account(&asked.people[1]).await;
    asked.arrive().await;
    let packed =
        "SELECT storage_key FROM properties.departure_package_files WHERE kind = 'document'";
    let outside = text(&asked.pool, packed).await;
    let departure = of.split(' ').next().unwrap().parse().unwrap();
    storage.delete(departure, &outside).await.unwrap();
    for _ in 0..2 {
        asked.arrive_properties().await;
        let nothing = asked.there().await;
        assert!(nothing.starts_with("properties 0,"), "{nothing}");
        assert_eq!(text(&asked.pool, packed).await, outside, "it still waits");
    }
}

#[sqlx::test(migrations = false)]
async fn a_property_arrives_without_what_its_package_lost(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    let of = asked.left_property().await;
    let departure: Uuid = of.split(' ').next().unwrap().parse().unwrap();
    let packed = |column: &'static str, kind: &'static str| {
        let sql = format!(
            "SELECT {column}::text FROM properties.departure_package_files WHERE kind = '{kind}' ORDER BY width LIMIT 1"
        );
        let pool = &asked.pool;
        async move {
            let found = sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(sql));
            found.fetch_one(pool).await.unwrap()
        }
    };
    let (document, photo) = (
        packed("of_id", "document").await,
        packed("of_id", "photo").await,
    );
    let changed = packed("storage_key", "document").await;
    let missing = packed("storage_key", "photo_version").await;
    let storage = &asked.context.storage;
    let other = storage.put(departure, &changed, b"outro".to_vec(), "application/pdf");
    other.await.unwrap();
    storage.delete(departure, &missing).await.unwrap();
    asked.arrive_properties().await;
    let nothing = asked.there().await;
    assert!(nothing.starts_with("properties 0,"), "{nothing}");

    let now = clock::now();
    let shown = asked.property_command(&format!("show {of}"), now).await;
    let shown = shown.unwrap();
    for line in [
        format!("{document} document outside changed, original ok"),
        format!("{photo} photo_version 480 outside missing, original ok"),
        format!("{photo} photo outside ok, original ok"),
    ] {
        assert!(shown.contains(&line), "{line}: {shown}");
    }
    let accept = |reason: &str| {
        format!("accept {of} --decided-by Luan --reason {reason} --file {document} --file {photo}")
    };
    let held = now - Duration::hours(25);
    let lost = asked.property_command(&accept("lost"), held).await;
    assert!(refusal(lost).contains("still has the original"));
    asked
        .property_command(&accept("by-hand"), held)
        .await
        .unwrap();

    // Each round gives up what it does not find, and the next one goes on without it.
    for _ in 0..4 {
        asked.arrive_properties().await;
    }
    assert_eq!(
        asked.there().await,
        "properties 1, owners 1, authorizations 1, rentals 1 lost 0, files 2, photos 0"
    );
    let missing = "SELECT missing_files::text FROM properties.arrivals";
    assert_eq!(text(&asked.pool, missing).await, "{other,photo}");
    assert_eq!(text(&asked.pool, LOSSES).await, "0 of 2");
    // Of the package, only the changed one, which nothing points to: the cleanup erases it.
    assert_eq!((asked.stored_there().await, asked.files().await), (2, 1));
}
