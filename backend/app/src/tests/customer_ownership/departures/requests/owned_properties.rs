use super::by_the_broker::{arrived, arrived_from};
use super::*;
use crate::tests::property_authorizations::give;
use crate::tests::property_owners::{contact, property, set_owners};

const CLOSING: &str = "INSERT INTO customers.closing_owners (workspace_id, deal_id, closing_id, contact_id, recorded_at) \
     SELECT workspace_id, $1, gen_random_uuid(), id, now() FROM customers.contacts WHERE id = $2";

impl Asked {
    /// The routes and the routines delete from the same storage.
    async fn with_a_property(pool: PgPool) -> Self {
        let mut asked = Self::begin(pool, 1).await;
        let auth = auth_context(asked.app.clone(), asked.emails.clone(), Arc::default());
        let router = http::router(
            asked.app.clone(),
            auth,
            asked.context.clone(),
            assistant_on(),
            roomy(),
            UploadLimits::default(),
        );
        asked.router = showing_the_active_account(router);
        asked.owns_a_property().await;
        asked
    }

    /// Who went with Bia, in the agency.
    async fn who_left(&self) -> Uuid {
        let left = "SELECT contact_id::text FROM customers.departure_contacts";
        text(&self.pool, left).await.parse().unwrap()
    }

    /// Who left owns alone a property of the agency, and gave a signed authorization to advertise it. An
    /// agency has no page of properties yet, so it is registered in another account and moved.
    async fn owns_a_property(&self) {
        let phone = "+5562900000004";
        let dora = Person::insert(&self.pool, "dora@example.com", phone, CPFS[1], "owner").await;
        let of_dora = dora.sign_in(&self.router).await;
        let owner = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
        let owner = contact(&self.router, &of_dora, owner).await;
        let flat = property(&self.router, &of_dora, json!({})).await;
        let set = set_owners(&self.router, &of_dora, &flat, (1, &[&owner])).await;
        assert_eq!(set.0, 200, "{}", set.1);
        give(&self.router, &of_dora, &flat, &[&owner]).await;
        let mut tx = self.pool.begin().await.unwrap();
        for sql in [
            "SET LOCAL session_replication_role = replica",
            "UPDATE properties.properties SET workspace_id = l.workspace_id FROM customers.departure_contacts l",
            "UPDATE properties.authorizations SET workspace_id = l.workspace_id FROM customers.departure_contacts l",
            "UPDATE properties.owners SET workspace_id = l.workspace_id, contact_id = l.contact_id \
             FROM customers.departure_contacts l",
            "UPDATE properties.authorization_signers SET workspace_id = l.workspace_id, contact_id = l.contact_id \
             FROM customers.departure_contacts l",
        ] {
            sqlx::query(sql).execute(&mut *tx).await.unwrap();
        }
        tx.commit().await.unwrap();
        let file = "SELECT workspace_id || ' ' || storage_key FROM properties.authorizations";
        let file = text(&self.pool, file).await;
        let (agency, key) = file.split_once(' ').unwrap();
        let bytes = b"assinada".to_vec();
        let storage = &self.context.storage;
        let kept = storage.put(agency.parse().unwrap(), key, bytes, "application/pdf");
        kept.await.unwrap();
    }

    async fn property(&self) -> String {
        let rows = "SELECT format('emptied %s, authorizations %s', bool_and(anonymized_at IS NOT NULL)::text, \
                    (SELECT count(*) FROM properties.authorizations)) FROM properties.properties";
        let agency = "SELECT workspace_id::text FROM customers.departures LIMIT 1";
        let agency = text(&self.pool, agency).await.parse().unwrap();
        let files = self.context.storage.list(agency, "property-authorizations");
        let files = files.await.unwrap().len();
        format!("{}, files {files}", text(&self.pool, rows).await)
    }

    /// In a deal between other people.
    async fn sold_a_property(&self, session: &str, brought: Option<&str>, owner: Uuid) {
        let buyer = register(&self.router, session, "Compradora Inventada", brought).await;
        let deal = closing_questions::sale_of(&self.router, session, buyer).await;
        let sold = sqlx::query(CLOSING).bind(deal).bind(owner);
        assert_eq!(sold.execute(&self.pool).await.unwrap().rows_affected(), 1);
    }

    async fn sold_it_6_years_ago(&self) {
        self.run("UPDATE customers.closing_owners SET recorded_at = now() - interval '6 years'")
            .await;
    }

    async fn passes_the_request_on(&self) {
        let contact = self.who_left().await.to_string();
        self.is_agreed(&contact).await;
    }
}

const WHOLE: &str = "emptied false, authorizations 1, files 1";
const EMPTIED: &str = "emptied true, authorizations 0, files 0";

#[sqlx::test(migrations = false)]
async fn the_term_leaves_the_property_and_the_authorization_with_the_agency(pool: PgPool) {
    let asked = Asked::with_a_property(pool).await;
    asked.copy().await;
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.property().await, WHOLE);
}

/// Once with the package already checked, when the answer itself erases, and once by the routine.
async fn is_emptied_by_the_broker(asked: Asked, is_copied: bool) {
    if is_copied {
        asked.copy().await;
    }
    asked.passes_the_request_on().await;
    if !is_copied {
        assert_eq!(asked.property().await, WHOLE);
        asked.copy().await;
        asked.broker_requests(0).await;
    }
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.property().await, EMPTIED);
}

#[sqlx::test(migrations = false)]
async fn the_yes_to_a_request_passed_on_empties_the_property(pool: PgPool) {
    is_emptied_by_the_broker(Asked::with_a_property(pool).await, true).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_passed_on_that_waited_for_the_copy_empties_the_property(pool: PgPool) {
    is_emptied_by_the_broker(Asked::with_a_property(pool).await, false).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_recorded_by_the_agency_empties_the_property(pool: PgPool) {
    let asked = Asked::with_a_property(pool).await;
    asked.ask_to_erase(CPFS[0]).await;
    assert_eq!(asked.property().await, WHOLE);
    asked.copy().await;
    asked.settle(0).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.property().await, EMPTIED);
}

#[sqlx::test(migrations = false)]
async fn the_term_waits_5_years_for_who_owned_a_property_that_was_sold(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked
        .sold_a_property(&asked.of_ana, Some("me"), asked.who_left().await)
        .await;
    asked.copy().await;
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.sold_it_6_years_ago().await;
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

#[sqlx::test(migrations = false)]
async fn a_request_waits_5_years_for_who_owned_a_property_that_was_sold(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked
        .sold_a_property(&asked.of_ana, Some("me"), asked.who_left().await)
        .await;
    asked.copy().await;
    asked.passes_the_request_on().await;
    asked.broker_requests(0).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.sold_it_6_years_ago().await;
    asked.broker_requests(0).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

#[sqlx::test(migrations = false)]
async fn the_preview_offers_to_tell_the_agency_only_when_the_owner_may_be_erased_here(
    pool: PgPool,
) {
    let asked = Asked::begin(pool, 1).await;
    let (of_bia, contact) = arrived(&asked).await;
    asked.sold_a_property(&of_bia, None, contact).await;
    assert_eq!(arrived_from(&asked, &of_bia, contact).await, json!([]));
    let uri = format!("/api/contacts/{contact}/anonymize");
    let name = json!({ "name": "Cliente Inventada" });
    let (status, refused) = call(&asked.router, &of_bia, "POST", &uri, name).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("retention_period"))
    );
    asked.sold_it_6_years_ago().await;
    assert_ne!(arrived_from(&asked, &of_bia, contact).await, json!([]));
}
