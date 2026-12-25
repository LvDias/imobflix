use super::by_the_broker::{SENT, erasure, yes};
use super::*;
use crate::tests::customer_ownership::erasure_requests::{rental_ended, rental_of};

const KEPT: &str = "agency true, waits 1";
const ERASED: &str = "agency false, waits 1";

/// Who went with Bia is in a rental of the agency, and the package was checked. An agency has no page of
/// rentals yet, so what is stored here comes by SQL.
async fn rented(pool: PgPool) -> (Asked, Uuid) {
    let asked = Asked::begin(pool, 1).await;
    let contact = asked.who_left().await;
    let agency = "SELECT workspace_id::text FROM customers.departures LIMIT 1";
    let agency = text(&asked.pool, agency).await.parse().unwrap();
    rental_of(&asked.pool, agency, contact).await;
    asked.copy().await;
    (asked, contact)
}

async fn waits_for_the_rental(asked: &Asked, tries: impl AsyncFn()) {
    for (years_ago, copies) in [(None, KEPT), (Some(4), KEPT), (Some(5), ERASED)] {
        rental_ended(&asked.pool, years_ago).await;
        tries().await;
        assert_eq!(asked.copies().await, copies, "{years_ago:?}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_request_of_the_agency_waits_for_the_rental_and_5_years_more(pool: PgPool) {
    let (asked, _) = rented(pool).await;
    asked.ask_to_erase(CPFS[0]).await;
    waits_for_the_rental(&asked, async || asked.settle(0).await).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_passed_on_waits_for_the_rental_and_5_years_more(pool: PgPool) {
    let (asked, contact) = rented(pool).await;
    asked.is_agreed(&contact.to_string()).await;
    waits_for_the_rental(&asked, async || asked.broker_requests(0).await).await;
}

/// In a rental they are in a property, so the 5 years do not end it by themselves.
#[sqlx::test(migrations = false)]
async fn the_term_keeps_who_is_in_a_rental_also_after_the_5_years(pool: PgPool) {
    let (asked, _) = rented(pool).await;
    for years_ago in [None, Some(4), Some(5)] {
        rental_ended(&asked.pool, years_ago).await;
        asked.originals(40).await;
        assert_eq!(asked.copies().await, KEPT, "{years_ago:?}");
    }
    asked.run("DELETE FROM properties.rental_parties").await;
    asked.originals(40).await;
    assert_eq!(asked.copies().await, ERASED);
}

/// The rental let the person be erased until a write that holds the same row ends.
async fn the_yes_waits_for(pool: PgPool, held: &'static str) {
    let (asked, contact) = rented(pool).await;
    rental_ended(&asked.pool, Some(5)).await;
    let id = contact.to_string();
    let sent = asked.passes_on(&asked.people[1], &id, erasure());
    assert_eq!(sent.await, SENT);
    let mut rental = asked.pool.begin().await.unwrap();
    sqlx::query(held).execute(&mut *rental).await.unwrap();
    rental_ended(&mut *rental, None).await;
    let ends = async {
        wait_for_locks(&asked.pool, 1).await;
        rental.commit().await.unwrap();
    };
    let (answer, ()) = tokio::join!(asked.decides(yes()), ends);
    assert_eq!(answer, SENT);
    assert_eq!(asked.copies().await, KEPT);
}

#[sqlx::test(migrations = false)]
async fn a_yes_waits_for_a_rental_that_adds_the_person_and_keeps_the_data(pool: PgPool) {
    let adds = "SELECT 1 FROM customers.contacts WHERE id IN \
                (SELECT contact_id FROM properties.rental_parties) FOR SHARE";
    the_yes_waits_for(pool, adds).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_waits_for_a_rental_that_changes_and_keeps_the_data(pool: PgPool) {
    the_yes_waits_for(pool, "SELECT 1 FROM properties.properties FOR UPDATE").await;
}

#[sqlx::test(migrations = false)]
async fn a_rental_that_comes_after_the_yes_finds_the_person_erased(pool: PgPool) {
    let (asked, contact) = rented(pool).await;
    rental_ended(&asked.pool, Some(5)).await;
    let id = contact.to_string();
    let sent = asked.passes_on(&asked.people[1], &id, erasure());
    assert_eq!(sent.await, SENT);
    let mut held = asked.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM properties.properties FOR UPDATE")
        .execute(&mut *held)
        .await
        .unwrap();
    let registers = async {
        wait_for_locks(&asked.pool, 1).await;
        // As a new rental holds who it adds.
        let is_erased = sqlx::query_scalar::<_, bool>(
            "SELECT anonymized_at IS NOT NULL FROM customers.contacts WHERE id = $1 FOR SHARE",
        );
        let is_erased = is_erased.bind(contact).fetch_one(&asked.pool);
        let goes_on = async {
            wait_for_locks(&asked.pool, 2).await;
            held.commit().await.unwrap();
        };
        tokio::join!(is_erased, goes_on).0.unwrap()
    };
    let (answer, is_erased) = tokio::join!(asked.decides(yes()), registers);
    assert_eq!(answer, SENT);
    assert!(is_erased);
    assert_eq!(asked.copies().await, ERASED);
}
