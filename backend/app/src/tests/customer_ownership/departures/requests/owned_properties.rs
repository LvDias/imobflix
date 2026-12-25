mod confirmed;

use super::by_the_broker::{SENT, arrived, arrived_from, erasure, yes};
use super::on_leaving::{Before, Left};
use super::property_copies::EXPIRED;
use super::*;
use crate::tests::customer_ownership::erasure_requests::{rental_ended, rental_of};
use crate::tests::property_authorizations::give;
use crate::tests::property_owners::{contact, property, set_owners};

const CLOSING: &str = "INSERT INTO customers.closing_owners (workspace_id, deal_id, closing_id, contact_id, recorded_at) \
     SELECT workspace_id, $1, gen_random_uuid(), id, now() FROM customers.contacts WHERE id = $2";

impl Asked {
    /// The routes and the routines delete from the same storage.
    pub(super) async fn with_a_property(pool: PgPool) -> Self {
        let mut asked = Self::begin(pool, 1).await;
        let auth = auth_context(asked.app.clone(), asked.emails.clone(), Arc::default());
        let router = http::router(
            asked.app.clone(),
            auth,
            asked.context.clone(),
            assistant_on(),
            roomy(),
            UploadLimits::default(),
            BodyLimits::default(),
        );
        asked.router = showing_the_active_account(router);
        asked.owns_a_property().await;
        asked
    }

    /// Who went with Bia, in the agency.
    pub(super) async fn who_left(&self) -> Uuid {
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
            "UPDATE properties.authorization_events SET workspace_id = l.workspace_id FROM customers.departure_contacts l",
            "UPDATE properties.history SET workspace_id = l.workspace_id FROM customers.departure_contacts l",
            "UPDATE properties.price_changes SET workspace_id = l.workspace_id FROM customers.departure_contacts l",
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

    pub(super) async fn property(&self) -> String {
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

    /// The answer of Bia: the customer is erased there too.
    pub(super) async fn is_erased_by_who_left(&self) {
        let done = json!({ "answer": "done", "current_password": PASSWORD });
        let (status, answer) = self.answer(&self.people[1], done).await;
        assert_eq!(status, 200, "{answer}");
    }

    async fn sold_it_6_years_ago(&self) {
        self.run("UPDATE customers.closing_owners SET recorded_at = now() - interval '6 years'")
            .await;
    }

    async fn is_asked_by_the_broker(&self) {
        let contact = self.who_left().await.to_string();
        let sent = self.passes_on(&self.people[1], &contact, erasure()).await;
        assert_eq!(sent, SENT);
    }

    /// The answer of what was passed on, what is kept of it, and whether anybody signed the answer.
    async fn kept_of_the_request(&self) -> String {
        let kept = "SELECT concat_ws(' ', coalesce(answer, 'open'), \
                    CASE WHEN customer_name IS NOT NULL THEN 'name' END, refuse_reason, \
                    CASE WHEN answered_by_user_id IS NOT NULL THEN 'signed' END) \
                    FROM customers.broker_requests WHERE kind = 'erasure'";
        text(&self.pool, kept).await
    }

    /// The term, for who is in no property at that moment. The term keeps who is in one until the properties have a
    /// rule of their own, and what comes after an erased copy still has to hold: it erases for good.
    async fn originals_out_of_the_property(&self, days: i64) {
        let links = [
            "properties.owners",
            "properties.authorization_signers",
            "customers.broker_requests",
        ];
        let mut tx = self.pool.begin().await.unwrap();
        for table in links {
            let kept = table.replace('.', "_");
            let only = if table.starts_with("customers") {
                "kind = 'erasure'"
            } else {
                "true"
            };
            for sql in [
                format!("CREATE TABLE public.{kept} AS SELECT * FROM {table} WHERE {only}"),
                format!("DELETE FROM {table} WHERE {only}"),
            ] {
                let sql = sqlx::query(sqlx::AssertSqlSafe(sql));
                sql.execute(&mut *tx).await.unwrap();
            }
        }
        tx.commit().await.unwrap();
        self.originals(days).await;
        for table in links {
            let kept = table.replace('.', "_");
            let back = format!("INSERT INTO {table} SELECT * FROM public.{kept}");
            let back = sqlx::query(sqlx::AssertSqlSafe(back));
            back.execute(&self.pool).await.unwrap();
        }
    }

    async fn passes_the_request_on(&self) {
        let contact = self.who_left().await.to_string();
        self.is_agreed(&contact).await;
    }
}

/// Whose request goes on after the term: the agency records it then, or agrees to what the broker had passed on.
#[derive(Clone, Copy)]
enum Asks {
    Agency,
    Broker,
}

impl Asks {
    async fn waits_for_the_term(self, pool: PgPool) -> Asked {
        let asked = Asked::with_a_property(pool).await;
        asked.copy().await;
        if let Self::Broker = self {
            asked.is_asked_by_the_broker().await;
        }
        asked.originals_out_of_the_property(31).await;
        assert_eq!(asked.copies().await, "agency false, waits 1");
        assert_eq!(asked.property().await, WHOLE);
        asked.run("DELETE FROM kernel.outbox").await;
        asked
    }

    async fn asks(self, asked: &Asked) {
        match self {
            Self::Agency => asked.ask_to_erase(CPFS[0]).await,
            Self::Broker => assert_eq!(asked.decides(yes()).await, SENT),
        }
        self.tries_again(asked).await;
    }

    async fn tries_again(self, asked: &Asked) {
        match self {
            Self::Agency => asked.settle(0).await,
            Self::Broker => asked.broker_requests(0).await,
        }
    }
}

/// How many properties and authorizations went, and in whose name.
async fn audited(asked: &Asked) -> String {
    let events = "SELECT string_agg(format('%s %s %s', \
                  jsonb_array_length(payload #> '{changes,property_ids}'), \
                  jsonb_array_length(payload #> '{changes,authorization_ids}'), u.email), ', ') \
                  FROM kernel.outbox JOIN auth.users u ON u.id::text = payload ->> 'actor_id' \
                  WHERE payload #> '{changes,anonymized}' IS NOT NULL";
    text(&asked.pool, events).await
}

pub(super) const WHOLE: &str = "emptied false, authorizations 1, files 1";
pub(super) const EMPTIED: &str = "emptied true, authorizations 0, files 0";

/// An owner, who gave an authorization, and also of a removed property. Out of all of them, the term takes them.
#[sqlx::test(migrations = false)]
async fn the_term_keeps_who_is_in_a_property_and_only_them(pool: PgPool) {
    let asked = Asked::with_a_property(pool).await;
    asked.copy().await;
    for out in [
        "UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = registered_by_member_id",
        "DELETE FROM properties.owners",
        "DELETE FROM properties.authorization_signers",
    ] {
        asked.originals(31).await;
        assert_eq!(asked.copies().await, "agency true, waits 1", "{out}");
        asked.run(out).await;
    }
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

/// The routine read that they were in none, and somebody adds them while it waits.
#[sqlx::test(migrations = false)]
async fn the_term_keeps_who_enters_a_property_at_that_moment(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    let owner = asked.who_left().await;
    let agency = "SELECT workspace_id::text FROM customers.departures LIMIT 1";
    let agency = text(&asked.pool, agency).await.parse().unwrap();
    let property = erasure_requests::property_of(&asked.pool, agency, &[]).await;
    let mut adds = asked.pool.begin().await.unwrap();
    for (sql, id) in [
        (
            "SELECT 1 FROM customers.contacts WHERE id = $1 FOR SHARE",
            owner,
        ),
        (
            "SELECT 1 FROM properties.properties WHERE id = $1 FOR UPDATE",
            property,
        ),
    ] {
        sqlx::query(sql).bind(id).execute(&mut *adds).await.unwrap();
    }
    let add = async {
        wait_for_locks(&asked.pool, 1).await;
        sqlx::query("INSERT INTO properties.owners VALUES ($1, $2, $3, $2, now())")
            .bind(agency)
            .bind(property)
            .bind(owner)
            .execute(&mut *adds)
            .await
            .unwrap();
        adds.commit().await.unwrap();
    };
    tokio::join!(asked.originals(31), add);
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.run("DELETE FROM properties.owners").await;
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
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

async fn is_emptied_after_the_term(pool: PgPool, who: Asks) {
    let asked = who.waits_for_the_term(pool).await;
    who.asks(&asked).await;
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(audited(&asked).await, "1 1 ana@example.com");
    who.tries_again(&asked).await;
    assert_eq!(audited(&asked).await, "1 1 ana@example.com");
}

#[sqlx::test(migrations = false)]
async fn a_request_of_the_agency_after_the_term_empties_the_property(pool: PgPool) {
    is_emptied_after_the_term(pool, Asks::Agency).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_passed_on_and_settled_after_the_term_empties_the_property(pool: PgPool) {
    is_emptied_after_the_term(pool, Asks::Broker).await;
}

async fn waits_5_years_after_the_term(pool: PgPool, who: Asks) {
    let asked = who.waits_for_the_term(pool).await;
    let owner = asked.who_left().await;
    asked
        .sold_a_property(&asked.of_ana, Some("me"), owner)
        .await;
    let mut tx = asked.pool.begin().await.unwrap();
    for sql in [
        "SET LOCAL session_replication_role = replica",
        "INSERT INTO customers.departure_files (workspace_id, departure_id, contact_id, document_id) \
         SELECT workspace_id, departure_id, contact_id, gen_random_uuid() FROM customers.departure_contacts",
    ] {
        sqlx::query(sql).execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();
    who.asks(&asked).await;
    let listed = "SELECT count(*)::text FROM customers.departure_files";
    assert_eq!(text(&asked.pool, listed).await, "0", "what never waits");
    assert_eq!(asked.property().await, WHOLE);
    assert_eq!(audited(&asked).await, "");
    asked.sold_it_6_years_ago().await;
    who.tries_again(&asked).await;
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(audited(&asked).await, "1 1 ana@example.com");
}

#[sqlx::test(migrations = false)]
async fn a_request_of_the_agency_after_the_term_waits_5_years_after_a_sale(pool: PgPool) {
    waits_5_years_after_the_term(pool, Asks::Agency).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_passed_on_and_settled_after_the_term_waits_5_years_after_a_sale(pool: PgPool) {
    waits_5_years_after_the_term(pool, Asks::Broker).await;
}

async fn leaves_only_the_other_owner_after_the_term(pool: PgPool, who: Asks) {
    let asked = who.waits_for_the_term(pool).await;
    let other = register(&asked.router, &asked.of_ana, "Outra Dona", Some("me")).await;
    sqlx::query(
        "INSERT INTO properties.owners SELECT workspace_id, property_id, $1, linked_by_member_id, linked_at \
         FROM properties.owners",
    )
    .bind(other)
    .execute(&asked.pool)
    .await
    .unwrap();
    who.asks(&asked).await;
    let owners = text(
        &asked.pool,
        "SELECT string_agg(contact_id::text, ' ') FROM properties.owners",
    );
    assert_eq!(owners.await, other.to_string());
    let left = asked.property().await;
    assert_eq!(left, "emptied false, authorizations 0, files 0");
}

#[sqlx::test(migrations = false)]
async fn a_request_of_the_agency_after_the_term_leaves_the_property_of_another_owner(pool: PgPool) {
    leaves_only_the_other_owner_after_the_term(pool, Asks::Agency).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_passed_on_and_settled_after_the_term_leaves_the_property_of_another_owner(
    pool: PgPool,
) {
    leaves_only_the_other_owner_after_the_term(pool, Asks::Broker).await;
}

#[sqlx::test(migrations = false)]
async fn a_deal_that_closed_without_them_keeps_nothing_after_the_term(pool: PgPool) {
    let asked = Asks::Agency.waits_for_the_term(pool).await;
    let buyer = register(&asked.router, &asked.of_ana, "Compradora", Some("me")).await;
    let deal = closing_questions::sale_of(&asked.router, &asked.of_ana, buyer).await;
    sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, deal_id, contact_id, kind, amount_cents, occurred_at, \
         created_at, updated_at) SELECT gen_random_uuid(), l.workspace_id, $1, past.contact_id, past.kind, \
         past.amount, now() - past.ago, now(), now() FROM customers.departure_contacts l, \
         LATERAL (VALUES ('party_removed', l.contact_id, NULL, interval '2 days'), \
         ('deal_closed', NULL, 1, interval '1 day')) past (kind, contact_id, amount, ago)",
    )
    .bind(deal)
    .execute(&asked.pool)
    .await
    .unwrap();
    Asks::Agency.asks(&asked).await;
    assert_eq!(asked.property().await, EMPTIED);
}

/// Bia passed it on, nobody answered, and the term erased the copy of the agency.
async fn unanswered_after_the_term(pool: PgPool) -> Asked {
    Asks::Broker.waits_for_the_term(pool).await
}

#[sqlx::test(migrations = false)]
async fn what_was_passed_on_stays_open_while_the_person_is_in_a_property(pool: PgPool) {
    let asked = Asked::with_a_property(pool).await;
    asked.copy().await;
    let bia = &asked.people[1];
    let contact = asked.who_left().await.to_string();
    let correction = json!({ "kind": "correction", "note": "O telefone" });
    assert_eq!(asked.passes_on(bia, &contact, correction).await, SENT);
    asked.is_asked_by_the_broker().await;
    assert_eq!(asked.passed_on().await[0]["is_copy_erased"], false);
    asked.originals_out_of_the_property(31).await;

    let open = asked.passed_on().await;
    assert_eq!(open.len(), 1, "a correction ends with the copy: {open:?}");
    let seen = ["kind", "place", "customer_name", "is_copy_erased"].map(|key| open[0][key].clone());
    assert_eq!(
        seen,
        [
            json!("erasure"),
            json!("left"),
            json!("Cliente I."),
            json!(true)
        ]
    );
    let told = "SELECT count(*)::text FROM customers.owner_notices WHERE kind = 'customer_request' \
                AND actor_member_id IS NULL";
    assert_eq!(text(&asked.pool, told).await, "0");
    asked.broker_requests(5).await;
    assert_eq!(text(&asked.pool, told).await, "1", "still reminded");
    assert_eq!(asked.kept_of_the_request().await, "open name");
    let to_email = "SELECT count(*)::text FROM customers.owner_notices WHERE kind = 'customer_request' \
                    AND actor_member_id IS NULL AND seen_at IS NULL AND emailed_on IS NULL";
    assert_eq!(text(&asked.pool, to_email).await, "1", "and by e-mail");

    let stale = json!({ "answer": "done", "current_password": PASSWORD, "saw_held": true });
    assert_eq!(asked.decides(stale).await.0, 409);
    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(asked.kept_of_the_request().await, "done signed");
}

async fn stays_open_with_only(pool: PgPool, changes: &[&'static str]) {
    let asked = Asked::with_a_property(pool).await;
    asked.copy().await;
    asked.is_asked_by_the_broker().await;
    for sql in changes {
        asked.run(sql).await;
    }
    asked.originals_out_of_the_property(31).await;
    asked.broker_requests(0).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.kept_of_the_request().await, "open name");
}

#[sqlx::test(migrations = false)]
async fn an_authorization_alone_keeps_the_request_open(pool: PgPool) {
    stays_open_with_only(pool, &["DELETE FROM properties.owners"]).await;
}

#[sqlx::test(migrations = false)]
async fn a_removed_property_alone_keeps_the_request_open(pool: PgPool) {
    let changes = [
        "DELETE FROM properties.authorization_signers",
        "UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = registered_by_member_id",
    ];
    stays_open_with_only(pool, &changes).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_after_the_document_stops_finding_them_still_erases(pool: PgPool) {
    let asked = unanswered_after_the_term(pool).await;
    asked.settle(91).await;
    let hash = "SELECT count(document_hash)::text FROM customers.departure_contacts";
    assert_eq!(text(&asked.pool, hash).await, "0");
    asked.broker_requests(91).await;
    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(asked.property().await, EMPTIED);
}

#[sqlx::test(migrations = false)]
async fn a_no_after_the_term_changes_nothing_and_its_reason_goes_after_90_days(pool: PgPool) {
    let asked = unanswered_after_the_term(pool).await;
    let no = json!({ "answer": "refused", "reason": "Pessoa errada" });
    assert_eq!(asked.decides(no).await, SENT);
    asked.broker_requests(89).await;
    let refused = "refused Pessoa errada signed";
    assert_eq!(asked.kept_of_the_request().await, refused);
    asked.broker_requests(91).await;
    assert_eq!(asked.kept_of_the_request().await, "refused signed");
    assert_eq!(asked.property().await, WHOLE);
}

#[sqlx::test(migrations = false)]
async fn a_request_by_the_document_erases_the_reason_of_a_no_at_once(pool: PgPool) {
    let asked = unanswered_after_the_term(pool).await;
    let no = json!({ "answer": "refused", "reason": "Pessoa errada" });
    assert_eq!(asked.decides(no).await, SENT);
    asked.ask_to_erase(CPFS[0]).await;
    assert_eq!(asked.kept_of_the_request().await, "refused signed");
}

/// And who left reads the same all along.
#[sqlx::test(migrations = false)]
async fn taken_out_by_hand_the_request_ends_and_who_left_never_knows(pool: PgPool) {
    let asked = unanswered_after_the_term(pool).await;
    let bia = &asked.people[1];
    let contact = asked.who_left().await.to_string();
    let read = async || {
        (
            asked.page_of(bia).await,
            asked.looks_for(bia, CPFS[0]).await,
            asked.passes_on(bia, &contact, erasure()).await,
        )
    };
    let open = read().await;
    assert_eq!(open.1, (200, json!({ "data": [] })));
    assert_eq!(open.2.0, 404);
    asked.broker_requests(0).await;
    assert_eq!(asked.kept_of_the_request().await, "open name");

    asked.run("DELETE FROM properties.owners").await;
    asked.broker_requests(0).await;
    assert_eq!(asked.kept_of_the_request().await, "open name");
    asked
        .run("DELETE FROM properties.authorization_signers")
        .await;
    asked.broker_requests(0).await;
    assert_eq!(asked.kept_of_the_request().await, "expired");
    assert_eq!(asked.passed_on().await.len(), 0);
    assert_eq!(read().await, open);
}

#[sqlx::test(migrations = false)]
async fn a_request_by_the_document_ends_what_was_passed_on(pool: PgPool) {
    let asked = unanswered_after_the_term(pool).await;
    asked.ask_to_erase(CPFS[0]).await;
    assert_eq!(asked.kept_of_the_request().await, "done");
    asked.settle(0).await;
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(audited(&asked).await, "1 1 ana@example.com");
}

/// The property left with Bia and has no copy outside yet, so the one of the agency is the only one.
pub(super) async fn with_the_only_copy(pool: PgPool, is_waiting: bool) -> Asked {
    let asked = Asked::with_a_property(pool).await;
    leaves_with_bia(&asked, is_waiting).await;
    asked.copy().await;
    asked.ask_to_erase(CPFS[0]).await;
    asked
}

pub(super) async fn leaves_with_bia(asked: &Asked, is_waiting: bool) {
    let left = "UPDATE properties.properties SET belongs_to = 'captor', captor_member_id = e.member_id, \
                leaving_since = now(), transferred_at = CASE WHEN NOT $1 THEN now() END FROM customers.departures e";
    let listed = "INSERT INTO properties.departure_properties \
                  SELECT p.workspace_id, e.id, p.id, p.transferred_at \
                  FROM properties.properties p, customers.departures e";
    let left = sqlx::query(left).bind(is_waiting).execute(&asked.pool);
    assert_eq!(left.await.unwrap().rows_affected(), 1);
    asked.run(listed).await;
}

/// Every column of the property, of its owners and of its authorization.
const STORED: &str = "SELECT concat_ws(' ', p::text, \
    (SELECT string_agg(o::text, ' ') FROM properties.owners o), \
    (SELECT string_agg(a::text, ' ') FROM properties.authorizations a), \
    (SELECT string_agg(s::text, ' ') FROM properties.authorization_signers s)) FROM properties.properties p";

/// Of the only open request that the agency reads at `uri`.
async fn says_it_waits(asked: &Asked, uri: &str) -> Value {
    let (status, listed) = get_as(&asked.router, &asked.of_ana, uri).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(listed["data"].as_array().unwrap().len(), 1, "{listed}");
    listed["data"][0]["waits_for_property_copy"].clone()
}

#[sqlx::test(migrations = false)]
async fn what_was_passed_on_says_before_the_yes_that_it_would_wait(pool: PgPool) {
    let asked = Asked::with_a_property(pool).await;
    leaves_with_bia(&asked, false).await;
    asked.copy().await;
    asked.is_asked_by_the_broker().await;
    let waits = async || says_it_waits(&asked, "/api/broker-requests").await;
    assert_eq!(waits().await, true);
    asked
        .run("DELETE FROM properties.departure_properties")
        .await;
    assert_eq!(waits().await, false);
}

/// Everything the agency reads of who left, asked to be erased and waits.
pub(super) async fn both_lists(asked: &Asked) -> Value {
    let uri = "/api/member-departures/erasures-to-confirm";
    let (status, listed) = get_as(&asked.router, &asked.of_ana, uri).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    listed
}

/// The ids of who left and waits, in a list of its own.
pub(super) async fn who_waits(asked: &Asked) -> Vec<Value> {
    let listed = both_lists(asked).await;
    assert_eq!(listed["data"], json!([]), "there is nothing to confirm");
    let waits = listed["waits_for_property_copy"].as_array().unwrap();
    let property = "SELECT id::text FROM properties.properties";
    let property = text(&asked.pool, property).await;
    assert!(!listed.to_string().contains(&property), "never which one");
    waits.iter().map(|one| one["contact_id"].clone()).collect()
}

async fn waits_for_a_copy_of_the_property(pool: PgPool, is_waiting: bool) {
    let asked = with_the_only_copy(pool, is_waiting).await;
    let of = "SELECT contact_id::text FROM customers.departure_requests";
    let waits = vec![json!(text(&asked.pool, of).await)];
    assert_eq!(who_waits(&asked).await, waits, "also before the term");
    let before = text(&asked.pool, STORED).await;
    asked.settle(0).await;
    asked.settle(11).await;
    asked.settle(12).await;
    assert_eq!(asked.read(&asked.people[1]).await["answer"], "expired");
    assert_eq!(asked.copies().await, "agency true, waits 0");
    assert_eq!(asked.property().await, WHOLE);
    assert_eq!(text(&asked.pool, STORED).await, before);
    assert_eq!(who_waits(&asked).await, waits);

    // With nothing of a broker in it, the same request goes on by itself.
    asked
        .run("DELETE FROM properties.departure_properties")
        .await;
    assert_eq!(who_waits(&asked).await, Vec::<Value>::new());
    asked.settle(12).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
    assert_eq!(asked.property().await, EMPTIED);
}

#[sqlx::test(migrations = false)]
async fn nobody_is_erased_from_the_only_copy_of_a_property_that_left(pool: PgPool) {
    waits_for_a_copy_of_the_property(pool, false).await;
}

#[sqlx::test(migrations = false)]
async fn nobody_is_erased_from_the_only_copy_of_a_property_that_waits(pool: PgPool) {
    waits_for_a_copy_of_the_property(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn only_who_manages_the_agency_reads_that_an_erasure_waits_for_a_copy(pool: PgPool) {
    let asked = with_the_only_copy(pool, false).await;
    assert_eq!(who_waits(&asked).await.len(), 1);
    let uri = "/api/member-departures/erasures-to-confirm";
    let caio = asked.people[2].sign_in(&asked.router).await;
    let (status, answer) = get_as(&asked.router, &caio, uri).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");

    // The scene already has the four people of the other tests.
    let (phone, document) = ("+5562900000005", "39053344705");
    let another = Uuid::now_v7();
    let eva = Person::insert(&asked.pool, "eva@example.com", phone, document, "owner").await;
    for sql in [
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         SELECT $1, 'Outra Inventada', 'agency', 'cnpj', '11444777000161', now(), now() WHERE $2 IS NOT NULL",
        "UPDATE auth.members SET workspace_id = $1, kind = 'agency' WHERE user_id = $2",
    ] {
        let moved = sqlx::query(sql).bind(another).bind(eva.user_id);
        assert_eq!(moved.execute(&asked.pool).await.unwrap().rows_affected(), 1);
    }
    let of_eva = eva.sign_in(&asked.router).await;
    let (status, listed) = get_as(&asked.router, &of_eva, uri).await;
    let nobody = json!({ "data": [], "waits_for_property_copy": [] });
    assert_eq!((status, listed), (StatusCode::OK, nobody));
}

#[sqlx::test(migrations = false)]
async fn who_left_and_erases_too_lets_go_of_the_only_copy(pool: PgPool) {
    let asked = with_the_only_copy(pool, false).await;
    let before = both_lists(&asked).await;
    asked.is_erased_by_who_left().await;
    // The agency never learns the answer: the list changes only when the routine runs.
    assert_eq!(who_waits(&asked).await.len(), 1);
    assert_eq!(both_lists(&asked).await, before);
    asked.settle(0).await;
    assert_eq!(who_waits(&asked).await, Vec::<Value>::new());
    assert_eq!(asked.copies().await, "agency false, waits 0");
    assert_eq!(asked.property().await, EMPTIED);
}

/// The copy that it would wait for may never be made.
#[sqlx::test(migrations = false)]
async fn who_a_closed_deal_keeps_is_never_said_to_wait_for_a_copy(pool: PgPool) {
    let closed_ago = async |asked: &Asked, years: &str| {
        let sql = "UPDATE customers.activities SET occurred_at = now() - $1::interval WHERE kind = 'deal_closed'";
        let closed = sqlx::query(sql).bind(years).execute(&asked.pool);
        assert_ne!(closed.await.unwrap().rows_affected(), 0);
    };
    let asked = with_the_only_copy(pool, false).await;
    assert_eq!(who_waits(&asked).await.len(), 1);
    let owner = asked.who_left().await;
    asked
        .sold_a_property(&asked.of_ana, Some("me"), owner)
        .await;
    assert_eq!(who_waits(&asked).await.len(), 0, "they owned what was sold");
    asked.sold_it_6_years_ago().await;
    assert_eq!(who_waits(&asked).await.len(), 1);
    closed_ago(&asked, "4 years").await;
    let before = both_lists(&asked).await;
    assert_eq!(who_waits(&asked).await.len(), 0, "a deal of theirs");

    asked.is_erased_by_who_left().await;
    assert_eq!(both_lists(&asked).await, before);
    asked.settle(0).await;
    assert_eq!(both_lists(&asked).await, before);
    assert_eq!(asked.copies().await, "agency true, waits 0");

    closed_ago(&asked, "6 years").await;
    asked.settle(0).await;
    assert_eq!(both_lists(&asked).await, before);
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

/// By a rental of what stays with the agency. Of the property on the way, it keeps both sides, and the copy comes.
#[sqlx::test(migrations = false)]
async fn who_a_rental_of_the_agency_keeps_is_never_said_to_wait_for_a_copy(pool: PgPool) {
    let asked = with_the_only_copy(pool, false).await;
    let owner = asked.who_left().await;
    rental_of(&asked.pool, asked.agency().await, owner).await;
    for (years_ago, waits) in [(None, 0), (Some(5), 1), (Some(4), 0)] {
        rental_ended(&asked.pool, years_ago).await;
        assert_eq!(who_waits(&asked).await.len(), waits, "{years_ago:?}");
    }
    let before = both_lists(&asked).await;
    asked.is_erased_by_who_left().await;
    assert_eq!(both_lists(&asked).await, before);
    asked.settle(0).await;
    assert_eq!(both_lists(&asked).await, before);
    assert_eq!(asked.copies().await, "agency true, waits 0");
    rental_ended(&asked.pool, None).await;
    assert_eq!(who_waits(&asked).await.len(), 0);

    rental_ended(&asked.pool, Some(5)).await;
    asked.settle(0).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn who_a_rental_on_the_way_keeps_still_waits_for_the_copy(pool: PgPool) {
    let asked = with_the_only_copy(pool, false).await;
    let owner = asked.who_left().await;
    rental_of(&asked.pool, asked.agency().await, owner).await;
    asked
        .run("UPDATE properties.rentals SET property_id = (SELECT property_id FROM properties.departure_properties)")
        .await;
    rental_ended(&asked.pool, Some(4)).await;
    let before = both_lists(&asked).await;
    assert_eq!(who_waits(&asked).await.len(), 1);
    asked.is_erased_by_who_left().await;
    assert_eq!(both_lists(&asked).await, before);
    asked.settle(0).await;
    assert_eq!(both_lists(&asked).await, before);
    asked.copy_properties().await;
    assert_eq!(who_waits(&asked).await.len(), 0);
}

const SIGNS: &str = "INSERT INTO properties.authorization_signers SELECT workspace_id, id, $1 FROM properties.authorizations";
const LEAVES: [&str; 2] = [
    "UPDATE customers.contacts SET ownership = 'broker', owner_member_id = e.member_id, transferred_at = now() \
     FROM customers.departures e WHERE customers.contacts.id = $1",
    "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) \
     SELECT workspace_id, id, $1, now() FROM customers.departures \
     ON CONFLICT (departure_id, contact_id) DO UPDATE SET left_at = excluded.left_at",
];

impl Asked {
    /// Changes one row, by the only id in it.
    async fn about(&self, sql: &'static str, id: Uuid) {
        let changed = sqlx::query(sql).bind(id).execute(&self.pool).await;
        assert_eq!(changed.unwrap().rows_affected(), 1, "{sql}");
    }
}

async fn leaves_too(asked: &Asked, name: &str) -> Uuid {
    let contact = register(&asked.router, &asked.of_ana, name, Some("agency")).await;
    for sql in LEAVES {
        asked.about(sql, contact).await;
    }
    contact
}

/// Lia left with Bia too, and only signed the authorization. A deal keeps the only owner, whom Bia erased: the
/// property is never copied.
async fn signed_with_an_owner_who_never_goes(
    pool: PgPool,
    meanwhile: impl AsyncFn(&Asked, Uuid),
) -> (Asked, Uuid) {
    let asked = with_the_only_copy(pool, false).await;
    asked
        .run("UPDATE customers.activities SET occurred_at = now() - interval '4 years' WHERE kind = 'deal_closed'")
        .await;
    let lia = leaves_too(&asked, "Lia Inventada").await;
    asked.about(SIGNS, lia).await;
    asked.copy().await;
    meanwhile(&asked, lia).await;
    asked.is_erased_by_who_left().await;
    (asked, lia)
}

/// Only the signer went, and the property stays with its owner.
async fn only_the_signer_was_erased(asked: &Asked, lia: Uuid) {
    let left = "SELECT concat_ws(' ', (SELECT string_agg(id::text, ' ') FROM customers.contacts WHERE anonymized_at IS NOT NULL), \
                (SELECT count(*) FROM properties.owners), (SELECT count(*) FROM properties.authorization_signers), \
                (SELECT count(*) FROM properties.properties WHERE anonymized_at IS NULL))";
    assert_eq!(text(&asked.pool, left).await, format!("{lia} 1 1 1"));
}

#[sqlx::test(migrations = false)]
async fn a_property_that_is_never_copied_holds_no_request_of_the_agency(pool: PgPool) {
    let (asked, lia) =
        signed_with_an_owner_who_never_goes(pool, async |_: &Asked, _: Uuid| ()).await;
    let expired = sqlx::query(EXPIRED).bind(lia).execute(&asked.pool).await;
    assert_eq!(expired.unwrap().rows_affected(), 1);
    assert_eq!(
        who_waits(&asked).await,
        vec![json!(lia)],
        "until the routine"
    );
    asked.settle(0).await;
    assert_eq!(who_waits(&asked).await, Vec::<Value>::new());
    only_the_signer_was_erased(&asked, lia).await;
}

#[sqlx::test(migrations = false)]
async fn a_property_that_is_never_copied_holds_no_request_passed_on(pool: PgPool) {
    let passed_on = async |asked: &Asked, lia: Uuid| {
        let contact = lia.to_string();
        let sent = asked.passes_on(&asked.people[1], &contact, erasure());
        assert_eq!(sent.await, SENT);
        assert_eq!(says_it_waits(asked, "/api/broker-requests").await, true);
    };
    let (asked, lia) = signed_with_an_owner_who_never_goes(pool, passed_on).await;
    assert_eq!(says_it_waits(&asked, "/api/broker-requests").await, true);
    // The answer of the agency erases nobody at once either: it would tell what Bia answered about the owner.
    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(asked.copies().await, "agency true true, waits 1");
    asked.broker_requests(0).await;
    only_the_signer_was_erased(&asked, lia).await;
}

/// Once with the package already checked, when the answer itself would erase, and once by the routine.
async fn a_yes_waits_for_a_copy_of_the_property(pool: PgPool, is_copied: bool) {
    let asked = Asked::with_a_property(pool).await;
    leaves_with_bia(&asked, false).await;
    let before = text(&asked.pool, STORED).await;
    if is_copied {
        asked.copy().await;
    }
    asked.passes_the_request_on().await;
    if !is_copied {
        asked.copy().await;
    }
    for _ in 0..2 {
        assert_eq!(asked.copies().await, "agency true, waits 1");
        assert_eq!(asked.property().await, WHOLE);
        assert_eq!(text(&asked.pool, STORED).await, before);
        asked.broker_requests(0).await;
    }
    assert_eq!(text(&asked.pool, STORED).await, before);

    asked
        .run("DELETE FROM properties.departure_properties")
        .await;
    asked.broker_requests(0).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.property().await, EMPTIED);
}

#[sqlx::test(migrations = false)]
async fn a_yes_that_would_erase_at_once_waits_for_a_copy_of_the_property(pool: PgPool) {
    a_yes_waits_for_a_copy_of_the_property(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_that_waited_for_the_package_waits_for_a_copy_of_the_property(pool: PgPool) {
    a_yes_waits_for_a_copy_of_the_property(pool, false).await;
}

/// The routine of the agency applies this one, and not the one of the requests after leaving.
#[sqlx::test(migrations = false)]
async fn a_request_from_before_leaving_waits_for_a_copy_of_the_property(pool: PgPool) {
    let left = Left::begin(pool, Before::default()).await;
    let asked = &left.asked;
    let agency = "SELECT workspace_id::text FROM customers.departures LIMIT 1";
    let agency = text(&asked.pool, agency).await.parse().unwrap();
    erasure_requests::property_of(&asked.pool, agency, &[left.contact]).await;
    leaves_with_bia(asked, false).await;
    asked.copy().await;
    let before = text(&asked.pool, STORED).await;
    let waits = async || says_it_waits(asked, "/api/erasure-requests?status=open").await;
    assert_eq!(waits().await, true, "also before the term is over");
    for days in [1, 11, 12] {
        left.agency_settles(days).await;
        assert_eq!(asked.copies().await, "agency true, waits 1", "{days}");
        assert_eq!(text(&asked.pool, STORED).await, before, "{days}");
        assert_eq!(left.status().await, "open", "{days}");
    }

    asked
        .run("DELETE FROM properties.departure_properties")
        .await;
    assert_eq!(waits().await, false);
    assert_eq!(asked.confirms(json!({})).await, SENT);
    left.agency_settles(12).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(left.status().await, "applied");
    let emptied = "SELECT bool_and(anonymized_at IS NOT NULL)::text FROM properties.properties";
    assert_eq!(text(&asked.pool, emptied).await, "true");
}

/// Bia erased the owner who left, and the other one is still held: the copy comes later, with what Lia signed alone.
#[sqlx::test(migrations = false)]
async fn who_signed_stays_in_a_property_that_waits_for_another_owner(pool: PgPool) {
    let asked = with_the_only_copy(pool, true).await;
    asked
        .run("UPDATE customers.activities SET occurred_at = now() - interval '4 years' WHERE kind = 'deal_closed'")
        .await;
    asked
        .run("DELETE FROM properties.authorization_signers")
        .await;
    let lia = leaves_too(&asked, "Lia Inventada").await;
    asked.about(SIGNS, lia).await;
    let name = "Zeca Inventado";
    let zeca = register(&asked.router, &asked.of_ana, name, Some("agency")).await;
    for sql in [
        "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) \
         SELECT workspace_id, id, $1, NULL FROM customers.departures",
        "INSERT INTO properties.owners (workspace_id, property_id, contact_id, linked_by_member_id, linked_at) \
         SELECT workspace_id, id, $1, registered_by_member_id, now() FROM properties.properties",
    ] {
        asked.about(sql, zeca).await;
    }
    asked.copy().await;
    let contact = lia.to_string();
    let sent = asked.passes_on(&asked.people[1], &contact, erasure());
    assert_eq!(sent.await, SENT);
    asked.is_erased_by_who_left().await;
    assert_eq!(asked.decides(yes()).await, SENT);
    let erased = async || {
        let erased = "SELECT coalesce(string_agg(id::text, ' '), 'nobody') FROM customers.contacts WHERE anonymized_at IS NOT NULL";
        text(&asked.pool, erased).await
    };
    let before = text(&asked.pool, STORED).await;
    asked.settle(0).await;
    asked.broker_requests(0).await;
    assert_eq!(erased().await, "nobody");
    assert_eq!(text(&asked.pool, STORED).await, before);

    for sql in LEAVES {
        asked.about(sql, zeca).await;
    }
    for sql in [
        "UPDATE properties.properties SET transferred_at = now()",
        "UPDATE properties.departure_properties SET left_at = now()",
    ] {
        asked.run(sql).await;
    }
    asked.broker_requests(0).await;
    assert_eq!(erased().await, "nobody", "not before the copy");
    asked.copy().await;
    asked.copy_properties().await;
    let copied = asked.packaged().await;
    assert_eq!(copied, "1 1 0 owner,signer");
    asked.broker_requests(0).await;
    assert_eq!(erased().await, contact);
    assert_eq!(asked.packaged().await, copied);
}

/// The routine of the agency erases who asked before leaving, and what it reads only changes then.
#[sqlx::test(migrations = false)]
async fn a_property_that_is_never_copied_holds_no_request_from_before_leaving(pool: PgPool) {
    let left = Left::begin(pool, Before::default()).await;
    let (asked, lia) = (&left.asked, left.contact);
    let owner = leaves_too(asked, "Rui Inventado").await;
    erasure_requests::property_of(&asked.pool, asked.agency().await, &[owner]).await;
    leaves_with_bia(asked, false).await;
    asked
        .run(
            "INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, \
             is_exclusive, starts_on, registered_by_member_id, created_at) SELECT uuidv7(), workspace_id, id, id, \
             'sale', 'Corretora Inventada', false, '2026-01-01', registered_by_member_id, now() \
             FROM properties.properties",
        )
        .await;
    asked.about(SIGNS, owner).await;
    asked.about(SIGNS, lia).await;
    asked
        .sold_a_property(&asked.of_ana, Some("me"), owner)
        .await;
    asked.copy().await;
    asked
        .about(
            "INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, \
             recorded_by_member_id, recorded_by_user_id, created_at, answer_until) SELECT uuidv7(), workspace_id, \
             departure_id, contact_id, 'erasure', contact_id, contact_id, now(), current_date + 10 \
             FROM customers.departure_contacts WHERE contact_id = $1",
            owner,
        )
        .await;
    let waits = async || says_it_waits(asked, "/api/erasure-requests?status=open").await;
    assert_eq!(waits().await, true);
    left.agency_settles(12).await;
    assert_eq!(left.status().await, "open");

    let request: Uuid =
        sqlx::query_scalar("SELECT id FROM customers.departure_requests WHERE contact_id = $1")
            .bind(owner)
            .fetch_one(&asked.pool)
            .await
            .unwrap();
    let session = left.bia().sign_in(&asked.router).await;
    let uri = format!("{}/{request}/answer", asked.departure_of(left.bia()).await);
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = call(&asked.router, &session, "POST", &uri, done).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(waits().await, true, "until the routine");
    left.agency_settles(12).await;
    assert_eq!(left.status().await, "applied");
    only_the_signer_was_erased(asked, lia).await;
}
