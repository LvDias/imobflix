//! The term of the original of a property that left with its broker (ADR 0004).
use super::owned_properties::{EMPTIED, WHOLE, leaves_with_bia};
use super::property_copies::EMPTY;
use super::*;
use crate::property_members::properties_context;

const PACKED: &str = "1 6 0 landlord,owner,signer";
/// Of every property that left: what the agency still has of it, and whether the term marked it.
const ROWS: &str = "SELECT concat_ws(' ', (SELECT count(*) FROM properties.owners), \
    (SELECT count(*) FROM properties.rentals), (SELECT count(*) FROM properties.rental_files), \
    (SELECT count(*) FROM properties.documents), (SELECT count(*) FROM properties.photos), \
    (SELECT count(original_erased_at) FROM properties.departure_properties))";
const ERASED: &str = "SELECT count(*)::text FROM kernel.outbox \
    WHERE payload #> '{changes,copy_of_who_left_erased}' IS NOT NULL AND payload::text LIKE '%property%'";

impl Asked {
    /// Of the property, in the folders of the agency.
    async fn property_files(&self) -> usize {
        let (agency, mut files) = (self.agency().await, 0);
        for folder in [
            "property-documents",
            "property-authorizations",
            "property-rentals",
            "property-photos",
        ] {
            let listed = self.context.storage.list(agency, folder).await;
            files += listed.unwrap().len();
        }
        files
    }

    async fn whole_and_copied(pool: PgPool) -> Self {
        let asked = Self::with_a_whole_property(pool).await;
        asked.copy().await;
        asked.copy_properties().await;
        assert_eq!(asked.packaged().await, PACKED);
        asked
    }
}

#[sqlx::test(migrations = false)]
async fn a_property_and_its_owner_leave_the_agency_on_the_same_day_and_still_arrive(pool: PgPool) {
    let asked = Asked::whole_and_copied(pool).await;
    asked.originals(30).await;
    assert_eq!(asked.property().await, WHOLE);
    assert_eq!(text(&asked.pool, ROWS).await, "1 1 1 1 1 0");
    assert_eq!(asked.property_files().await, 6);

    for _ in 0..2 {
        asked.originals(31).await;
        assert_eq!(asked.property().await, EMPTIED);
        assert_eq!(text(&asked.pool, ROWS).await, "0 0 0 0 0 1");
        assert_eq!(asked.property_files().await, 0);
        assert_eq!(asked.copies().await, "agency false, waits 1");
        assert_eq!(asked.packaged().await, PACKED);
        assert_eq!(text(&asked.pool, ERASED).await, "1");
    }
    let private = "SELECT num_nonnulls(street, private_notes, description, registry_number)::text FROM properties.properties";
    assert_eq!(text(&asked.pool, private).await, "0");

    asked.open_account(&asked.people[1]).await;
    asked.arrive().await;
    asked.arrive_properties().await;
    assert_eq!(
        asked.there().await,
        "properties 1, owners 1, authorizations 1, rentals 1 lost 0, files 3, photos 1"
    );
}

#[sqlx::test(migrations = false)]
async fn a_property_stays_while_its_copy_is_missing_or_too_new(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    asked.copy().await;
    asked.originals(40).await;
    assert_eq!(asked.property().await, WHOLE, "without a copy");
    asked.copy_properties().await;
    asked
        .run("UPDATE properties.departure_packages SET checked_at = now() + interval '25 days'")
        .await;
    asked.originals(31).await;
    assert_eq!(asked.property().await, WHOLE, "checked 6 days ago");
    asked.originals(33).await;
    assert_eq!(asked.property().await, EMPTIED);
}

#[sqlx::test(migrations = false)]
async fn a_property_whose_copy_was_changed_stays_and_the_operation_is_told(pool: PgPool) {
    let asked = Asked::whole_and_copied(pool).await;
    let packed = "SELECT concat_ws(' ', k.departure_id, f.storage_key) FROM properties.departure_package_files f \
                  JOIN properties.departure_packages k ON k.id = f.package_id WHERE f.kind = 'document'";
    let packed = text(&asked.pool, packed).await;
    let (departure, key) = packed.split_once(' ').unwrap();
    let departure = departure.parse().unwrap();
    let storage = &asked.context.storage;
    let copied = storage.read(departure, key).await.unwrap().unwrap();
    let put = async |bytes: Vec<u8>| {
        let put = storage.put(departure, key, bytes, "application/octet-stream");
        put.await.unwrap();
    };
    put(b"outro".to_vec()).await;
    let told = asked.emails.sent().len();
    asked.originals(31).await;
    assert_eq!(asked.property().await, WHOLE);
    assert_eq!(asked.property_files().await, 6);
    assert_eq!(asked.copies().await, "agency true, waits 1");
    let sent = asked.emails.sent();
    assert_eq!(sent.len(), told + 1);
    assert!(sent[told].text.contains("um imóvel"), "{}", sent[told].text);
    put(copied).await;
    asked.originals(32).await;
    assert_eq!(asked.property().await, EMPTIED);
}

/// The property goes, and who is also in one that stayed does not.
#[sqlx::test(migrations = false)]
async fn who_is_also_in_a_property_that_stayed_is_kept(pool: PgPool) {
    let asked = Asked::whole_and_copied(pool).await;
    let owner = asked.who_left().await;
    let stays = erasure_requests::property_of(&asked.pool, asked.agency().await, &[owner]).await;
    let other = erasure_requests::property_of(&asked.pool, Uuid::now_v7(), &[]).await;
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    let whole = "SELECT string_agg(id::text, ' ' ORDER BY id) FROM properties.properties WHERE anonymized_at IS NULL";
    assert_eq!(
        text(&asked.pool, whole).await,
        format!("{stays} {other}"),
        "the one of the agency and the one of another account"
    );
    assert_eq!(text(&asked.pool, ROWS).await, "1 0 0 0 0 1");
}

#[sqlx::test(migrations = false)]
async fn the_original_is_never_held_by_another_account(pool: PgPool) {
    let asked = Asked::whole_and_copied(pool).await;
    let ids: (Uuid, Uuid, Uuid) = sqlx::query_as(
        "SELECT workspace_id, departure_id, property_id FROM properties.departure_properties",
    )
    .fetch_one(&asked.pool)
    .await
    .unwrap();
    let mut tx = asked.app.begin().await.unwrap();
    let later = clock::now() + time::Duration::DAY;
    for (workspace_id, is_due) in [(Uuid::now_v7(), false), (ids.0, true)] {
        let property = ::properties::PropertyToCopy {
            workspace_id,
            departure_id: ids.1,
            property_id: ids.2,
            has_rental_in_force: false,
        };
        let day = clock::business_date(later);
        let held = ::properties::hold_original(&mut tx, &property, day, later);
        assert_eq!(held.await.unwrap(), is_due);
    }
}

#[sqlx::test(migrations = false)]
async fn a_property_with_a_rental_in_force_waits_for_its_end(pool: PgPool) {
    let asked = Asked::whole_and_copied(pool).await;
    asked
        .run("UPDATE properties.rentals SET ended_on = NULL, ending_reason = NULL")
        .await;
    asked.originals(31).await;
    assert_eq!(asked.property().await, WHOLE);
    erasure_requests::rental_ended(&asked.pool, Some(0)).await;
    asked.originals(31).await;
    assert_eq!(asked.property().await, EMPTIED);
}

/// The ended rental keeps a request for 5 years, and who asked never stays longer than who did not.
#[sqlx::test(migrations = false)]
async fn a_request_to_erase_does_not_hold_the_term_of_the_property(pool: PgPool) {
    let asked = Asked::whole_and_copied(pool).await;
    let uri = asked.found(CPFS[0]).await;
    let contact = uri.split('/').nth(5).unwrap();
    let body = json!({ "kind": "erasure", "current_password": PASSWORD });
    let body = asked.with_shown(contact, body).await;
    let ask = call(&asked.router, &asked.of_ana, "POST", &uri, body);
    let ((status, answer), ()) = one_behind_the_other(&asked.pool, ask, asked.originals(31)).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.settle(0).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.packaged().await, PACKED);
}

#[sqlx::test(migrations = false)]
async fn a_request_to_erase_behind_the_term_finds_the_property_empty(pool: PgPool) {
    let asked = Asked::whole_and_copied(pool).await;
    let uri = asked.found(CPFS[0]).await;
    let contact = uri.split('/').nth(5).unwrap();
    let body = json!({ "kind": "erasure", "current_password": PASSWORD });
    let body = asked.with_shown(contact, body).await;
    let ask = call(&asked.router, &asked.of_ana, "POST", &uri, body);
    let ((), (status, answer)) = one_behind_the_other(&asked.pool, asked.originals(31), ask).await;
    // Only more than the page had shown would refuse it, and now less goes.
    assert_eq!(status, 204, "{answer}");
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.packaged().await, PACKED);
}

/// What has no copy outside waits for a rule of its own, and is counted.
#[sqlx::test(migrations = false)]
async fn a_property_without_a_copy_is_kept_and_counted(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let (agency, tenant) = (asked.agency().await, asked.who_left().await);
    erasure_requests::rental_of(&asked.pool, agency, tenant).await;
    erasure_requests::rental_ended(&asked.pool, Some(1)).await;
    leaves_with_bia(&asked, false).await;
    asked.run(EMPTY).await;
    let removed = erasure_requests::property_of(&asked.pool, agency, &[]).await;
    let sql = "UPDATE properties.properties SET belongs_to = 'captor', captor_member_id = e.member_id, \
               leaving_since = now(), deleted_at = now(), removed_by_member_id = e.member_id \
               FROM customers.departures e WHERE properties.properties.id = $1";
    let left = sqlx::query(sql).bind(removed).execute(&asked.pool).await;
    assert_eq!(left.unwrap().rows_affected(), 1);
    asked.copy().await;
    asked.copy_properties().await;
    let kept = "SELECT concat_ws(' ', (SELECT count(*) FROM properties.rental_parties), \
                (SELECT count(*) FROM properties.properties WHERE anonymized_at IS NULL))";
    asked.originals(40).await;
    assert_eq!(text(&asked.pool, kept).await, "1 1");
    assert_eq!(asked.copies().await, "agency true, waits 1");

    let mut conn = asked.app.acquire().await.unwrap();
    let today = clock::business_date(clock::now());
    for (day, count) in [(today, 0), (today.next_day().unwrap(), 1)] {
        let counted = ::properties::count_kept_originals(&mut conn, day).await;
        let counted = counted.unwrap();
        let counted = (counted.removed, counted.emptied, counted.whole);
        assert_eq!(counted, (count, count, 0));
    }
}

/// There is no copy outside to count on any more.
#[sqlx::test(migrations = false)]
async fn a_property_whose_package_was_erased_is_kept_and_counted(pool: PgPool) {
    let asked = Asked::whole_and_copied(pool).await;
    let tomorrow = clock::business_date(clock::now()).next_day().unwrap();
    let counted = async || {
        let mut conn = asked.app.acquire().await.unwrap();
        let kept = ::properties::count_kept_originals(&mut conn, tomorrow).await;
        let kept = kept.unwrap();
        (kept.removed, kept.emptied, kept.whole)
    };
    assert_eq!(counted().await, (0, 0, 0));
    asked
        .run("UPDATE properties.departure_packages SET content = NULL, erased_at = now()")
        .await;
    asked.originals(40).await;
    assert_eq!(asked.property().await, WHOLE);
    assert_eq!(counted().await, (0, 0, 1));
}

/// A deal of the agency linked to the property closes as the term reaches it. A property that left has no owner
/// for the closing to record, so both go on, one after the other.
async fn a_deal_closes_during_the_term(pool: PgPool, closes_first: bool) {
    let asked = Asked::whole_and_copied(pool).await;
    let buyer = closing_questions::complete(&asked.router, &asked.of_ana, CPFS[1]).await;
    let deal = closing_questions::sale_of(&asked.router, &asked.of_ana, buyer).await;
    let link = "UPDATE customers.deals SET property_id = p.id FROM properties.properties p WHERE deals.id = $1";
    let linked = sqlx::query(link).bind(deal).execute(&asked.pool).await;
    assert_eq!(linked.unwrap().rows_affected(), 1);

    let uri = format!("/api/deals/{deal}");
    let body = json!({
        "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-01-10", "erasure_request_ids": [],
    });
    let body = with_version(&asked.router, &asked.of_ana, &uri, body).await;
    let uri = format!("{uri}/close");
    let close = call(&asked.router, &asked.of_ana, "POST", &uri, body);
    let term = asked.originals(31);
    let (status, answer) = if closes_first {
        one_behind_the_other(&asked.pool, close, term).await.0
    } else {
        one_behind_the_other(&asked.pool, term, close).await.1
    };
    assert_eq!(status, 200, "{answer}");
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.packaged().await, PACKED);
    let closed = "SELECT concat_ws(' ', count(d.closing_id), count(p.id), \
                  (SELECT count(*) FROM customers.closing_owners)) \
                  FROM customers.deals d JOIN properties.properties p ON p.id = d.property_id";
    assert_eq!(text(&asked.pool, closed).await, "1 1 0");
}

#[sqlx::test(migrations = false)]
async fn the_term_waits_for_a_deal_that_closes(pool: PgPool) {
    a_deal_closes_during_the_term(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn a_deal_that_closes_waits_for_the_term(pool: PgPool) {
    a_deal_closes_during_the_term(pool, false).await;
}

#[sqlx::test(migrations = false)]
async fn a_property_that_arrived_leaves_the_agency_too(pool: PgPool) {
    let asked = Asked::about_to_arrive(pool).await;
    for _ in 0..3 {
        asked.arrive_properties().await;
    }
    let there = (asked.there().await, asked.stored_there().await);
    assert!(there.0.starts_with("properties 1,"), "{}", there.0);
    asked.originals(31).await;
    let of_the_agency = "SELECT count(*)::text FROM properties.departure_properties WHERE original_erased_at IS NOT NULL";
    assert_eq!(text(&asked.pool, of_the_agency).await, "1");
    assert_eq!(asked.property_files().await, 0);
    assert_eq!((asked.there().await, asked.stored_there().await), there);
}

/// What `erase_original` answers is deleted after the commit, and a storage that fails leaves it in the folders.
#[sqlx::test(migrations = false)]
async fn the_cleanup_takes_the_files_that_an_emptied_property_left_behind(pool: PgPool) {
    let asked = Asked::whole_and_copied(pool).await;
    asked.originals(31).await;
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(asked.property_files().await, 0);
    let old = text(&asked.pool, "SELECT uuidv7(interval '-2 hours')::text").await;
    for key in [
        format!("property-documents/{old}.pdf"),
        format!("property-authorizations/{old}.pdf"),
        format!("property-rentals/{old}.pdf"),
        format!("property-photos/{old}/original"),
        format!("property-photos/{old}/480.webp"),
    ] {
        let storage = &asked.context.storage;
        let left = storage.put(asked.agency().await, &key, vec![1], "application/pdf");
        left.await.unwrap();
    }
    assert_eq!(asked.property_files().await, 5);

    let auth = auth_context(asked.app.clone(), Arc::default(), Arc::default());
    let context = properties_context(asked.app.clone(), &auth, &asked.context, roomy());
    let photos = tokio::spawn(::properties::clean_up_photos(context.clone()));
    let documents = tokio::spawn(::properties::clean_up_documents(context));
    for _ in 0..500 {
        if asked.property_files().await == 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    photos.abort();
    documents.abort();
    assert_eq!(asked.property_files().await, 0);
}

/// Who referred it stays with the agency, whose copy then goes with the rest at the term.
#[sqlx::test(migrations = false)]
async fn who_referred_a_property_never_goes_with_its_broker(pool: PgPool) {
    let asked = Asked::with_a_whole_property(pool).await;
    for referred in [
        "INSERT INTO properties.referrals (workspace_id, property_id, referrer_id, note, recorded_at, recorded_by_member_id) \
         SELECT workspace_id, id, uuidv7(), 'Texto-da-nota', now(), id FROM properties.properties",
        "INSERT INTO properties.history (id, workspace_id, property_id, kind, sections, changed_by_member_id, changed_at, \
         referral_reason, referrer_ids) SELECT uuidv7(), workspace_id, id, 'updated', '{referral}', id, now(), \
         'Texto-da-troca', ARRAY[uuidv7()] FROM properties.properties",
    ] {
        asked.run(referred).await;
    }
    asked.copy().await;
    asked.copy_properties().await;
    assert_eq!(asked.packaged().await, PACKED);
    let open = asked.opened().await;
    for stays in ["Texto-", "referral", "referrer"] {
        assert!(!open.contains(stays), "{stays}: {open}");
    }

    let left = "SELECT concat_ws(' ', (SELECT count(*) FROM properties.referrals), \
                (SELECT count(referral_reason) FROM properties.history))";
    assert_eq!(text(&asked.pool, left).await, "1 1");
    asked.originals(31).await;
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(text(&asked.pool, left).await, "0 0");
}
