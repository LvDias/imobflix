//! What leaves of the properties with a customer who left is confirmed by who records the request or says yes.

use super::super::by_the_broker::held;
use super::super::on_leaving::fields;
use super::*;

const TO_CONFIRM: &str = "/api/member-departures/erasures-to-confirm";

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

    /// Who left becomes the only owner of one more property of the agency.
    async fn owns_another(&self) -> Uuid {
        let owner = self.who_left().await;
        erasure_requests::property_of(&self.pool, self.agency().await, &[owner]).await
    }

    /// What Ana reads now, or only the lists given.
    pub(super) async fn confirms(&self, lists: Value) -> (u16, Value) {
        let contact = self.who_left().await.to_string();
        let mut body = lists;
        body["current_password"] = json!(PASSWORD);
        let body = self.with_shown(&contact, body).await;
        let uri = format!("/api/contacts/{contact}/erasure-items");
        call(&self.router, &self.of_ana, "POST", &uri, body).await
    }

    /// Every row that a refused answer could have changed.
    async fn everything(&self) -> Vec<String> {
        let mut rows = self.data().await;
        let requests = [
            "customers.departure_requests",
            "customers.broker_requests",
            "customers.departure_contacts",
            "customers.departure_packages",
            "customers.erasure_requests",
        ];
        rows.extend(self.rows(&requests).await);
        rows
    }

    /// What an erasure takes, and what it leaves in the audit.
    async fn data(&self) -> Vec<String> {
        let tables = [
            "customers.contacts",
            "customers.deals",
            "customers.contact_documents",
            "customers.confirmed_erasures",
            "properties.properties",
            "properties.owners",
            "properties.authorizations",
            "kernel.outbox",
        ];
        self.rows(&tables).await
    }

    /// Everybody who was told to confirm again.
    async fn told(&self) -> Vec<Uuid> {
        let told = "SELECT member_id FROM customers.owner_notices WHERE kind = 'erasure_items'";
        sqlx::query_scalar(told)
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    /// What Ana reads: who waits, and whether each notice leads there.
    async fn waiting(&self) -> (Value, Vec<Value>) {
        let (status, waiting) = get_as(&self.router, &self.of_ana, TO_CONFIRM).await;
        assert_eq!(status, StatusCode::OK, "{waiting}");
        let (_, notices) = get_as(&self.router, &self.of_ana, "/api/owner-notices").await;
        let counted = &notices["waiting_in_departures"]["erasures_to_confirm"];
        assert_eq!(*counted, waiting["data"].as_array().unwrap().len());
        let notices = notices["data"].as_array().unwrap().iter();
        let notices = notices.filter(|notice| notice["kind"] == "erasure_items");
        let leads = notices.map(|notice| notice["waits_in_departures"].clone());
        (waiting["data"].clone(), leads.collect())
    }

    async fn ana(&self) -> Uuid {
        member_of(&self.pool, &self.people[0]).await
    }

    async fn rows(&self, tables: &[&str]) -> Vec<String> {
        let mut rows = Vec::new();
        for table in tables {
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
    async fn runs(self, asked: &Asked, days: i64) {
        match self {
            Self::Agency => asked.settle(days).await,
            Self::Broker => asked.broker_requests(days).await,
        }
    }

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

#[sqlx::test(migrations = false)]
async fn confirming_twice_at_once_leaves_one_list(pool: PgPool) {
    let asked = Asks::Agency.begins(pool).await;
    Asks::Agency.asks(&asked).await;
    let contact = asked.who_left().await.to_string();
    let shown = asked.with_shown(&contact, json!({})).await;
    let (first, second) = (asked.confirms(shown.clone()), asked.confirms(shown));
    let answers = one_behind_the_other(&asked.pool, first, second).await;
    assert_eq!(answers, (SENT, SENT));
    assert_eq!(asked.confirmed().await, "authorization property");
}

/// The routine finds one more property, tells who can answer, and erases only after they confirm it.
async fn waits_until_it_is_confirmed(asked: Asked, who: Asks, name: Option<&str>) {
    let ana = asked.ana().await;
    let bia = &asked.people[1];
    asked.owns_another().await;
    assert_eq!(asked.waiting().await, (json!([]), Vec::new()));
    let (page, before) = (asked.page_of(bia).await, asked.data().await);
    for (days, times) in [(0, 1), (0, 1), (4, 1), (5, 2)] {
        who.runs(&asked, days).await;
        assert_eq!(asked.data().await, before, "{days}");
        assert_eq!(asked.property().await, WHOLE, "{days}");
        assert_eq!(asked.told().await, vec![ana; times], "{days}");
    }
    assert_eq!(asked.page_of(bia).await, page);

    let departure = "SELECT id::text FROM customers.departures";
    let row = json!({
        "contact_id": asked.who_left().await,
        "customer_name": name,
        "departure_id": text(&asked.pool, departure).await,
        "broker_name": text(&asked.pool, "SELECT name FROM auth.users WHERE email = 'bia@example.com'").await,
        "left_on": clock::business_date(clock::now()).to_string(),
    });
    let leads = vec![json!(true); 2];
    assert_eq!(asked.waiting().await, (json!([row]), leads));
    let caio = asked.people[2].sign_in(&asked.router).await;
    let (status, answer) = get_as(&asked.router, &caio, TO_CONFIRM).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");

    assert_eq!(asked.confirms(json!({})).await, SENT);
    assert_eq!(asked.waiting().await, (json!([]), vec![json!(false); 2]));
    who.runs(&asked, 5).await;
    assert_eq!(asked.property().await, EMPTIED);
    assert_eq!(asked.confirmed().await, "");
    assert_eq!(asked.told().await.len(), 2);
    let waits = "SELECT count(items_told_on)::text FROM customers.departure_contacts";
    assert_eq!(text(&asked.pool, waits).await, "0");
}

/// The answer of who left changes neither list, and the routine moves them from one to the other.
#[sqlx::test(migrations = false)]
async fn who_waits_to_be_confirmed_does_not_wait_for_a_copy_too(pool: PgPool) {
    let asked = with_the_only_copy(pool, false).await;
    asked.owns_another().await;
    let before = both_lists(&asked).await;
    let sizes = |lists: &Value| {
        ["data", "waits_for_property_copy"].map(|list| lists[list].as_array().unwrap().len())
    };
    assert_eq!(sizes(&before), [0, 1]);
    asked.is_erased_by_who_left().await;
    assert_eq!(both_lists(&asked).await, before);
    asked.settle(0).await;
    assert_eq!(sizes(&both_lists(&asked).await), [1, 0]);

    assert_eq!(asked.confirms(json!({})).await, SENT);
    asked.settle(0).await;
    assert_eq!(sizes(&both_lists(&asked).await), [0, 0]);
    assert_eq!(asked.property().await, EMPTIED);
}

async fn waits_with_the_copy(pool: PgPool, who: Asks) {
    let asked = who.begins(pool).await;
    who.asks(&asked).await;
    asked.copy().await;
    waits_until_it_is_confirmed(asked, who, Some("Cliente Inventada")).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_of_the_agency_never_erases_what_came_after(pool: PgPool) {
    waits_with_the_copy(pool, Asks::Agency).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_never_erases_what_came_after(pool: PgPool) {
    waits_with_the_copy(pool, Asks::Broker).await;
}

/// A sale of 5 years ago kept the properties when it was asked.
async fn waits_after_the_term(pool: PgPool, who: Asks) {
    let asked = who.waits_for_the_term(pool).await;
    let owner = asked.who_left().await;
    asked
        .sold_a_property(&asked.of_ana, Some("me"), owner)
        .await;
    who.asks(&asked).await;
    asked.sold_it_6_years_ago().await;
    waits_until_it_is_confirmed(asked, who, None).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_of_the_agency_after_the_term_never_erases_what_came_after(pool: PgPool) {
    waits_after_the_term(pool, Asks::Agency).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_after_the_term_never_erases_what_came_after(pool: PgPool) {
    waits_after_the_term(pool, Asks::Broker).await;
}

/// Shared when it was confirmed, so it was not in the list. The other owner is taken out before the routine runs.
async fn a_shared_property_becomes_theirs(left: Left, confirms: impl AsyncFn(&Asked)) {
    let asked = &left.asked;
    let agency = asked.agency().await;
    let other = register(&asked.router, &asked.of_ana, "Outra Dona", Some("me")).await;
    let owners = [left.contact, other];
    erasure_requests::property_of(&asked.pool, agency, &owners[..1]).await;
    erasure_requests::property_of(&asked.pool, agency, &owners).await;
    confirms(asked).await;
    assert_eq!(asked.confirmed().await, "property", "only the one alone");
    asked.copy().await;
    let alone = sqlx::query("DELETE FROM properties.owners WHERE contact_id = $1").bind(other);
    alone.execute(&asked.pool).await.unwrap();

    let before = asked.data().await;
    left.agency_settles(11).await;
    assert_eq!(asked.data().await, before);
    assert!(left.status().await.contains("open"));
    assert_eq!(asked.told().await, [asked.ana().await]);
    let in_the_requests = (json!([]), vec![json!(false)]);
    assert_eq!(asked.waiting().await, in_the_requests);

    let uri = format!("/api/contacts/{}/erasure-items", left.contact);
    let body = json!({ "current_password": PASSWORD });
    let body = asked.with_shown(&left.contact.to_string(), body).await;
    let confirmed = call(&asked.router, &asked.of_ana, "POST", &uri, body).await;
    assert_eq!(confirmed, SENT);
    left.agency_settles(11).await;
    assert!(left.status().await.contains("applied"));
    let emptied = "SELECT bool_and(anonymized_at IS NOT NULL)::text FROM properties.properties";
    assert_eq!(text(&asked.pool, emptied).await, "true");
}

#[sqlx::test(migrations = false)]
async fn a_request_from_before_leaving_never_erases_what_was_not_confirmed(pool: PgPool) {
    let left = Left::begin(pool, Before::default()).await;
    a_shared_property_becomes_theirs(left, async |asked| {
        assert_eq!(asked.confirms(json!({})).await, SENT);
    })
    .await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_to_who_already_had_a_request_never_erases_what_was_not_confirmed(pool: PgPool) {
    let left = held(pool).await;
    let (contact, request) = (left.contact, left.request);
    a_shared_property_becomes_theirs(left, async |asked| {
        asked.cancels(request).await;
        let id = contact.to_string();
        assert_eq!(
            asked.passes_on(&asked.people[1], &id, erasure()).await,
            SENT
        );
        let (router, of_ana) = (&asked.router, &asked.of_ana);
        let opened = erasure_requests::ask_to_erase(router, of_ana, contact, &fields(None)).await;
        assert_eq!(opened.0, 201, "{}", opened.1);
        assert_eq!(asked.decides(yes()).await, SENT);
    })
    .await;
}

/// A list that is empty is an answer too.
#[sqlx::test(migrations = false)]
async fn a_request_that_confirmed_nothing_never_erases_a_property(pool: PgPool) {
    let left = Left::begin(pool, Before::default()).await;
    let asked = &left.asked;
    asked.owns_another().await;
    assert_eq!(asked.confirmed().await, "");
    asked.copy().await;
    let before = asked.data().await;
    left.agency_settles(1).await;
    assert_eq!(asked.data().await, before);
    assert_eq!(asked.told().await, [asked.ana().await]);
}

#[sqlx::test(migrations = false)]
async fn the_last_person_who_can_confirm_never_leaves_before_that(pool: PgPool) {
    let asked = Asks::Agency.begins(pool).await;
    Asks::Agency.asks(&asked).await;
    asked.copy().await;
    asked.owns_another().await;
    asked.settle(0).await;
    let (agency, ana) = (asked.agency().await, asked.ana().await);
    let needs = async |others: &[Uuid]| {
        let mut conn = asked.app.acquire().await.unwrap();
        customers::needs_answer_of(&mut conn, agency, ana, others)
            .await
            .unwrap()
    };
    assert!(needs(&[]).await);
    assert!(!needs(&[Uuid::now_v7()]).await);
    let mut conn = asked.app.acquire().await.unwrap();
    let elsewhere = customers::needs_answer_of(&mut conn, Uuid::now_v7(), ana, &[]).await;
    assert!(!elsewhere.unwrap(), "of another account");
    drop(conn);
    assert_eq!(asked.confirms(json!({})).await, SENT);
    assert!(!needs(&[]).await);
}
