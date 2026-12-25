//! The property in the individual account of the broker who left (ADR 0004).
use super::property_copies::encryption;
use super::*;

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
    async fn about_to_arrive(pool: PgPool) -> Self {
        let asked = Self::with_a_whole_property(pool).await;
        asked.copy().await;
        asked.copy_properties().await;
        asked.open_account(&asked.people[1]).await;
        asked.arrive().await;
        asked
    }

    async fn arrive_properties(&self) {
        let arrivals = customers::departure_property_arrivals(&self.context);
        arrivals.handle(clock::now()).await.unwrap();
    }

    async fn there(&self) -> String {
        text(&self.pool, THERE).await
    }

    async fn new_account(&self) -> Uuid {
        text(&self.pool, NEW_ACCOUNT).await.parse().unwrap()
    }

    /// In the storage of the individual account.
    async fn stored_there(&self) -> usize {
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

    fn with_space(&mut self, account_bytes: i64) {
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
async fn a_property_never_arrives_when_its_only_owner_was_erased_there(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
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
    for never in ["arrived", "waiting", "is_late", "documents_until", id] {
        assert!(!said.contains(never), "{never}: {said}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_page_says_the_day_of_the_documents_only_while_the_term_runs(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    let auth = auth_context(asked.app.clone(), Arc::default(), Arc::default());
    let mut context = customers_context(&asked.app, &auth);
    context.departures.waits = true;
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
    asked.open_account(&asked.people[1]).await;
    assert_eq!(until(&with_term).await, json!([null, 0]), "it arrives");
}
