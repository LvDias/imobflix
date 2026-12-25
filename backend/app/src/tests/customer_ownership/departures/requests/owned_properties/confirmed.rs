//! What leaves of the properties with a customer who left is confirmed by who records the request or says yes.

use super::super::by_the_broker::held;
use super::*;

const LISTS: [&str; 3] = [
    "erased_property_ids",
    "erased_authorization_ids",
    "erased_rental_file_ids",
];

impl Asked {
    /// The kinds of what is kept as confirmed.
    async fn confirmed(&self) -> String {
        let kinds = "SELECT coalesce(string_agg(kind, ' ' ORDER BY kind, item_id), '') \
                     FROM customers.confirmed_erasures";
        text(&self.pool, kinds).await
    }

    async fn agency(&self) -> Uuid {
        let agency = "SELECT workspace_id::text FROM customers.departures LIMIT 1";
        text(&self.pool, agency).await.parse().unwrap()
    }

    /// Who left becomes the only owner of one more property of the agency.
    async fn owns_another(&self) -> Uuid {
        let owner = self.who_left().await;
        erasure_requests::property_of(&self.pool, self.agency().await, &[owner]).await
    }

    /// What Ana reads now, or only the lists given.
    async fn confirms(&self, lists: Value) -> (u16, Value) {
        let contact = self.who_left().await.to_string();
        let mut body = lists;
        body["current_password"] = json!(PASSWORD);
        let body = self.with_shown(&contact, body).await;
        let uri = format!("/api/contacts/{contact}/erasure-items");
        call(&self.router, &self.of_ana, "POST", &uri, body).await
    }

    /// Every row that a refused answer could have changed.
    async fn everything(&self) -> Vec<String> {
        let mut rows = Vec::new();
        for table in [
            "customers.contacts",
            "customers.deals",
            "customers.departure_requests",
            "customers.broker_requests",
            "customers.departure_contacts",
            "customers.departure_packages",
            "customers.erasure_requests",
            "customers.confirmed_erasures",
            "properties.properties",
            "properties.owners",
            "properties.authorizations",
            "kernel.outbox",
        ] {
            let table = format!(
                "SELECT coalesce(jsonb_agg(t ORDER BY t::text), '[]')::text FROM {table} t"
            );
            let table = sqlx::query_scalar(sqlx::AssertSqlSafe(table));
            rows.push(table.fetch_one(&self.pool).await.unwrap());
        }
        rows
    }
}

impl Asks {
    /// Before the package is checked, so what is confirmed is kept until the copy goes.
    async fn begins(self, pool: PgPool) -> Asked {
        let asked = Asked::with_a_property(pool).await;
        if let Self::Broker = self {
            asked.is_asked_by_the_broker().await;
        }
        asked
    }

    async fn sends(self, asked: &Asked, uri: &str, lists: Value) -> (u16, Value) {
        let mut body = lists;
        body["current_password"] = json!(PASSWORD);
        match self {
            Self::Agency => {
                body["kind"] = json!("erasure");
                call(&asked.router, &asked.of_ana, "POST", uri, body).await
            }
            Self::Broker => {
                body["answer"] = json!("done");
                asked.decides(body).await
            }
        }
    }
}

fn is_conflict((status, answer): &(u16, Value)) {
    assert_eq!(*status, 409, "{answer}");
    assert_eq!(answer["error"]["code"], "conflict", "{answer}");
}

async fn answers_only_with_everything_that_leaves_shown(pool: PgPool, who: Asks) {
    let asked = who.begins(pool).await;
    // The search is in the audit, so it comes before.
    let uri = asked.found(CPFS[0]).await;
    let contact = asked.who_left().await.to_string();
    let whole = asked.with_shown(&contact, json!({})).await;
    let [properties, authorizations, files] = LISTS.map(|list| whole[list].clone());
    assert_eq!(
        [&properties, &authorizations].map(|ids| ids.as_array().unwrap().len()),
        [1, 1]
    );
    let page = asked.page_of(&asked.people[1]).await;
    let before = asked.everything().await;
    for lists in [
        json!([[], [], []]),
        json!([properties, [], files]),
        json!([[], authorizations, files]),
        json!([[Uuid::now_v7()], authorizations, files]),
        // The right ids in the lists of another kind.
        json!([authorizations, properties, files]),
    ] {
        let [first, second, third] = [0, 1, 2].map(|list| lists[list].clone());
        let lists = json!({ LISTS[0]: first, LISTS[1]: second, LISTS[2]: third });
        is_conflict(&who.sends(&asked, &uri, lists).await);
        assert_eq!(asked.everything().await, before);
    }
    let mut more = whole;
    let shown = more[LISTS[0]].as_array_mut().unwrap();
    shown.push(json!(Uuid::now_v7()));
    assert_eq!(who.sends(&asked, &uri, more).await, SENT);
    assert_eq!(asked.confirmed().await, "authorization property");
    if let Asks::Broker = who {
        assert_eq!(asked.page_of(&asked.people[1]).await, page);
    }

    asked.copy().await;
    who.tries_again(&asked).await;
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(asked.confirmed().await, "");
}

#[sqlx::test(migrations = false)]
async fn a_request_of_the_agency_is_recorded_only_with_everything_that_leaves_shown(pool: PgPool) {
    answers_only_with_everything_that_leaves_shown(pool, Asks::Agency).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_counts_only_with_everything_that_leaves_shown(pool: PgPool) {
    answers_only_with_everything_that_leaves_shown(pool, Asks::Broker).await;
}

async fn asks_the_same_after_the_term(pool: PgPool, who: Asks) {
    let asked = who.waits_for_the_term(pool).await;
    let uri = asked.found(CPFS[0]).await;
    let nothing = json!({ LISTS[0]: [], LISTS[1]: [], LISTS[2]: [] });
    is_conflict(&who.sends(&asked, &uri, nothing).await);
    assert_eq!(asked.property().await, WHOLE);
    who.asks(&asked).await;
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(asked.confirmed().await, "", "erased at once");
}

#[sqlx::test(migrations = false)]
async fn a_request_of_the_agency_after_the_term_needs_what_leaves(pool: PgPool) {
    asks_the_same_after_the_term(pool, Asks::Agency).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_after_the_term_needs_what_leaves(pool: PgPool) {
    asks_the_same_after_the_term(pool, Asks::Broker).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_about_who_is_held_keeps_what_was_confirmed_for_the_routine(pool: PgPool) {
    let left = held(pool).await;
    let asked = &left.asked;
    asked.cancels(left.request).await;
    let contact = left.contact.to_string();
    let agency = asked.agency().await;
    let property = erasure_requests::property_of(&asked.pool, agency, &[left.contact]).await;
    assert_eq!(asked.passes_on(left.bia(), &contact, erasure()).await, SENT);
    let mut blind = yes();
    blind[LISTS[0]] = json!([]);
    let before = asked.everything().await;
    is_conflict(&asked.decides(blind).await);
    assert_eq!(asked.everything().await, before);

    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(asked.confirmed().await, "property");
    left.agency_settles(1).await;
    let emptied = "SELECT anonymized_at IS NOT NULL FROM properties.properties WHERE id = $1";
    let emptied = sqlx::query_scalar::<_, bool>(emptied).bind(property);
    assert!(emptied.fetch_one(&asked.pool).await.unwrap());
    assert_eq!(asked.confirmed().await, "");
}

/// Only while the agency still has a copy to erase, and who left reads the same all along.
async fn is_confirmed_again_while_it_waits(pool: PgPool, who: Asks) {
    let asked = who.begins(pool).await;
    let refused = async || {
        let (status, answer) = asked.confirms(json!({})).await;
        assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    };
    refused().await;
    who.asks(&asked).await;
    let contact = asked.who_left().await.to_string();
    let mut stale = asked.with_shown(&contact, json!({})).await;
    let page = asked.page_of(&asked.people[1]).await;
    asked.owns_another().await;
    is_conflict(&asked.confirms(stale.take()).await);
    assert_eq!(asked.confirmed().await, "authorization property");
    assert_eq!(asked.confirms(json!({})).await, SENT);
    assert_eq!(asked.confirmed().await, "authorization property property");
    assert_eq!(asked.page_of(&asked.people[1]).await, page);

    asked.copy().await;
    who.tries_again(&asked).await;
    assert_eq!(asked.property().await, EMPTIED);
    refused().await;
}

#[sqlx::test(migrations = false)]
async fn a_request_of_the_agency_is_confirmed_again_while_it_waits(pool: PgPool) {
    is_confirmed_again_while_it_waits(pool, Asks::Agency).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_is_confirmed_again_while_it_waits(pool: PgPool) {
    is_confirmed_again_while_it_waits(pool, Asks::Broker).await;
}

async fn is_confirmed_against_the_routine(pool: PgPool, who: Asks, is_confirmed_first: bool) {
    let asked = who.begins(pool).await;
    who.asks(&asked).await;
    asked.copy().await;
    // Read before, or the reading itself would wait.
    let contact = asked.who_left().await.to_string();
    let shown = asked.with_shown(&contact, json!({})).await;
    let (confirms, erases) = (asked.confirms(shown), who.tries_again(&asked));
    let (status, answer) = if is_confirmed_first {
        one_behind_the_other(&asked.pool, confirms, erases).await.0
    } else {
        one_behind_the_other(&asked.pool, erases, confirms).await.1
    };
    let expected = if is_confirmed_first { 204 } else { 409 };
    assert_eq!(status, expected, "{answer}");
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(asked.confirmed().await, "", "nothing is left behind");
}

#[sqlx::test(migrations = false)]
async fn confirming_before_the_routine_of_the_agency_leaves_nothing(pool: PgPool) {
    is_confirmed_against_the_routine(pool, Asks::Agency, true).await;
}

#[sqlx::test(migrations = false)]
async fn confirming_after_the_routine_of_the_agency_is_refused(pool: PgPool) {
    is_confirmed_against_the_routine(pool, Asks::Agency, false).await;
}

#[sqlx::test(migrations = false)]
async fn confirming_before_the_routine_of_a_yes_leaves_nothing(pool: PgPool) {
    is_confirmed_against_the_routine(pool, Asks::Broker, true).await;
}

#[sqlx::test(migrations = false)]
async fn confirming_after_the_routine_of_a_yes_is_refused(pool: PgPool) {
    is_confirmed_against_the_routine(pool, Asks::Broker, false).await;
}
