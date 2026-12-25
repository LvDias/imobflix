//! What a rental of an agency keeps of its people, by the routes, on the three ways of asking to erase them.

use super::by_the_broker::{SENT, erasure, yes};
use super::on_leaving::fields;
use super::*;
use crate::tests::agency_property_people::{Team, refused, terms};
use crate::tests::customer_ownership::erasure_requests::{ask_to_erase, days_later};
use crate::tests::property_rentals::one_after_the_other;
use crate::tests::rental_money::{record, stored_month};

const NUMBERS: [&str; 4] = ["52998224725", "11144477735", "15350946056", "39053344705"];
const IN_FORCE: &str = "Os dados dela só podem ser apagados depois que a locação acabar.";

/// A property of the agency that Caio captures, with nobody but customers of Bia: the owner, the tenant, the
/// guarantor and who received a transfer, in this order.
struct Rented {
    team: Team,
    app: PgPool,
    people: [Person; 3],
    contacts: [Uuid; 4],
    property: Uuid,
}

impl Rented {
    async fn begin(pool: PgPool) -> Self {
        let app = app_role_pool(&pool).await;
        let config = AuthConfig {
            agency_properties_enabled: true,
            ..auth_config()
        };
        let router = crate::tests::properties::configured(&app, config);
        let (agency, people) = agency(&pool).await;
        let [ana, bia, caio] = &people;
        let team = Team {
            agency,
            of_ana: ana.sign_in(&router).await,
            of_bia: bia.sign_in(&router).await,
            of_caio: caio.sign_in(&router).await,
            bia_id: member_of(&pool, bia).await,
            caio_id: member_of(&pool, caio).await,
            router,
            pool,
        };
        let mut contacts = [Uuid::nil(); 4];
        for (contact, number) in contacts.iter_mut().zip(NUMBERS) {
            *contact = team.customer(&team.of_bia, "Cliente Inventada").await;
            let uri = format!("/api/contacts/{contact}");
            let change = json!({ "document": { "type": "cpf", "value": number } });
            let change = with_version(&team.router, &team.of_bia, &uri, change).await;
            let (status, answer) = team.call(&team.of_bia, "PATCH", &uri, change).await;
            assert_eq!(status, 200, "{answer}");
        }
        let property = team.property("agency", team.caio_id, &contacts[..1]).await;
        Self {
            team,
            app,
            people,
            contacts,
            property,
        }
    }

    /// Since 2018, and its address. The routes of the months are closed to an agency, so the transfer comes by SQL.
    async fn rent(&self) -> String {
        let [owner, tenant, guarantor, receiver] = self.contacts.map(|id| id.to_string());
        let mut terms = terms(&[&owner], &tenant, 5);
        terms["starts_on"] = json!("2018-01-01");
        terms["guarantee"] = json!("guarantor");
        terms["guarantor_ids"] = json!([guarantor]);
        let team = &self.team;
        let (status, answer) = team.rent(&team.of_ana, self.property, terms).await;
        assert_eq!(status, 201, "{answer}");
        let id = answer["data"]["id"].as_str().unwrap();
        let rental = format!("/api/properties/{}/rentals/{id}", self.property);
        stored_month(&team.pool, &rental).await;
        record(&team.pool, &rental, ("transfer", 1_000, Some(&receiver))).await;
        rental
    }

    /// Today, so many years ago and some days later.
    async fn day(&self, years_ago: i32, days: i32) -> String {
        let day = "SELECT (((now() AT TIME ZONE 'America/Sao_Paulo')::date \
                   - make_interval(years => $1))::date + $2::int)::text";
        let day = sqlx::query_scalar(day).bind(years_ago).bind(days);
        day.fetch_one(&self.team.pool).await.unwrap()
    }

    async fn end(&self, rental: &str, version: i64, ended_on: &str) {
        let ending = json!({ "version": version, "ended_on": ended_on });
        let uri = format!("{rental}/ending");
        let ended = self.team.call(&self.team.of_ana, "POST", &uri, ending);
        let (status, answer) = ended.await;
        assert_eq!(status, 200, "{answer}");
    }

    async fn ask(&self, contact: Uuid) -> (u16, Value) {
        let team = &self.team;
        ask_to_erase(&team.router, &team.of_ana, contact, &fields(None)).await
    }

    async fn requests(&self) -> Vec<Value> {
        let team = &self.team;
        let (status, listed) = get_as(&team.router, &team.of_ana, "/api/erasure-requests").await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        listed["data"].as_array().unwrap().clone()
    }

    async fn erased(&self) -> i64 {
        let erased = "SELECT count(*) FROM customers.contacts WHERE anonymized_at IS NOT NULL";
        let erased = sqlx::query_scalar(erased).fetch_one(&self.team.pool);
        erased.await.unwrap()
    }

    /// Bia leaves with the four, the property stays, and the packages are checked.
    async fn leave(self) -> (Asked, Self) {
        let team = &self.team;
        let mine = preview(&team.router, &team.of_bia, "").await;
        let bia = &self.people[1];
        leave(&self.app, team.agency, bia, team.bia_id, version(&mine))
            .await
            .unwrap();
        let emails = Arc::new(InMemoryEmailGateway::default());
        let auth = auth_context(self.app.clone(), emails.clone(), Arc::default());
        let asked = Asked {
            context: customers_context(&self.app, &auth),
            pool: team.pool.clone(),
            app: self.app.clone(),
            router: team.router.clone(),
            emails,
            of_ana: team.of_ana.clone(),
            people: self.people,
        };
        asked.copy().await;
        assert_eq!(asked.copies().await, ALL_KEPT);
        (asked, self)
    }

    /// Kept today and not tomorrow, when the 5 years are over.
    async fn waits_for_the_5_years(&self, asked: &Asked, rental: &str, tries: impl AsyncFn(i64)) {
        tries(1).await;
        assert_eq!(asked.copies().await, ALL_KEPT, "in force");
        self.end(rental, 1, &self.day(5, 1).await).await;
        tries(0).await;
        assert_eq!(asked.copies().await, ALL_KEPT, "one day before");
        tries(1).await;
        assert_eq!(
            asked.copies().await,
            "agency false false false false, waits 4"
        );
    }
}

const ALL_KEPT: &str = "agency true true true true, waits 4";

#[sqlx::test(migrations = false)]
async fn nobody_in_a_rental_of_the_agency_has_a_request_opened_until_5_years_after_it(
    pool: PgPool,
) {
    let rented = Rented::begin(pool).await;
    let rental = rented.rent().await;
    for contact in rented.contacts {
        let (status, answer) = rented.ask(contact).await;
        assert_eq!(status, 409, "{answer}");
        let message = answer["error"]["message"].as_str().unwrap();
        assert!(message.ends_with(IN_FORCE), "{message}");
    }
    rented.end(&rental, 1, &rented.day(4, 0).await).await;
    for contact in rented.contacts {
        let (status, answer) = rented.ask(contact).await;
        assert_eq!(status, 200, "{answer}");
        assert_eq!(answer["data"]["allowed_on"], rented.day(-1, 0).await);
        assert_eq!(answer["data"]["of_rental"], true);
    }
    assert_eq!(rented.requests().await.len(), 0);

    let team = &rented.team;
    let undo = format!("{rental}/ending?version=2");
    let (status, answer) = team.call(&team.of_ana, "DELETE", &undo, Value::Null).await;
    assert_eq!(status, 200, "{answer}");
    rented.end(&rental, 3, &rented.day(5, 0).await).await;
    for contact in rented.contacts {
        let (status, answer) = rented.ask(contact).await;
        assert_eq!(status, 201, "{answer}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_routine_waits_for_a_rental_that_came_after_the_requests(pool: PgPool) {
    let rented = Rented::begin(pool).await;
    for contact in rented.contacts {
        let (status, answer) = rented.ask(contact).await;
        assert_eq!(status, 201, "{answer}");
    }
    // The term of the requests is over on the sixth day, and the 5 years on the seventh.
    let rental = rented.rent().await;
    let ended_on = rented.day(5, 7).await;
    for kept_by in ["rental_in_force", "ended_rental"] {
        if kept_by == "ended_rental" {
            rented.end(&rental, 1, &ended_on).await;
        }
        days_later(&rented.app, 6).await;
        assert_eq!(rented.erased().await, 0, "{kept_by}");
        let requests = rented.requests().await;
        assert_eq!(requests.len(), 4);
        for request in requests {
            assert_eq!(request["kept_by"], kept_by, "{request}");
        }
    }
    days_later(&rented.app, 7).await;
    assert_eq!(rented.erased().await, 4);
}

#[sqlx::test(migrations = false)]
async fn a_request_of_who_left_waits_for_the_5_years_in_each_role(pool: PgPool) {
    let rented = Rented::begin(pool).await;
    let rental = rented.rent().await;
    let (asked, rented) = rented.leave().await;
    for number in NUMBERS {
        asked.ask_to_erase(number).await;
    }
    let tries = async |days| asked.settle(days).await;
    rented.waits_for_the_5_years(&asked, &rental, tries).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_to_who_left_waits_for_the_5_years_in_each_role(pool: PgPool) {
    let rented = Rented::begin(pool).await;
    let rental = rented.rent().await;
    let (asked, rented) = rented.leave().await;
    for contact in rented.contacts {
        asked.is_agreed(&contact.to_string()).await;
    }
    let tries = async |days| asked.broker_requests(days).await;
    rented.waits_for_the_5_years(&asked, &rental, tries).await;
}

/// Either the rental is refused or the person is kept, whoever comes first to the customer.
#[sqlx::test(migrations = false)]
async fn a_rental_registered_against_the_routine_never_names_who_was_erased(pool: PgPool) {
    let rented = Rented::begin(pool).await;
    let team = &rented.team;
    let owner = team.customer(&team.of_caio, "Lia do Caio").await;
    for (tenant, is_rental_first) in rented.contacts.into_iter().zip([true, false]) {
        let property = team.property("agency", team.caio_id, &[owner]).await;
        let (status, answer) = rented.ask(tenant).await;
        assert_eq!(status, 201, "{answer}");
        let mut held = team.pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(tenant)
            .execute(&mut *held)
            .await
            .unwrap();
        let (by_owner, by_tenant) = (owner.to_string(), tenant.to_string());
        let registers = async {
            if !is_rental_first {
                wait_for_locks(&team.pool, 1).await;
            }
            let terms = terms(&[&by_owner], &by_tenant, 5);
            team.rent(&team.of_ana, property, terms).await
        };
        let erases = async {
            if is_rental_first {
                wait_for_locks(&team.pool, 1).await;
            }
            days_later(&rented.app, 6).await;
        };
        let goes_on = async {
            wait_for_locks(&team.pool, 2).await;
            held.commit().await.unwrap();
        };
        let (answer, (), ()) = tokio::join!(registers, erases, goes_on);
        let is_erased = closing_questions::is_erased(&team.pool, tenant).await;
        if is_rental_first {
            assert_eq!(answer.0, 201, "{}", answer.1);
            assert!(!is_erased);
        } else {
            refused(&answer, 422, "tenant_ids");
            assert!(is_erased);
            assert_eq!(team.version(property).await, 1);
        }
    }
}

/// No new rental takes who left, but correcting the end of the one they were in still keeps them for longer.
async fn a_yes_against_a_correction(pool: PgPool, is_yes_first: bool) {
    let rented = Rented::begin(pool).await;
    let rental = rented.rent().await;
    rented.end(&rental, 1, &rented.day(5, 0).await).await;
    let (asked, rented) = rented.leave().await;
    let team = &rented.team;
    let tenant = rented.contacts[1].to_string();
    let sent = asked.passes_on(&asked.people[1], &tenant, erasure()).await;
    assert_eq!(sent, SENT);
    let open = asked.passed_on().await;
    let mut agrees = yes();
    agrees["saw_held"] = json!(false);
    let answer = format!(
        "/api/broker-requests/{}/answer",
        open[0]["id"].as_str().unwrap()
    );
    // Who left is not on the page, and stays in the rental.
    let mut terms = terms(&[], &tenant, 5);
    terms["tenant_ids"] = json!([]);
    terms["guarantee"] = json!("guarantor");
    terms["starts_on"] = json!("2018-01-01");
    let correction = json!({ "version": 2, "terms": terms, "ended_on": rented.day(1, 0).await,
        "confirms_new_ended_on": true });
    let mut requests = [("POST", answer, agrees), ("PUT", rental, correction)];
    if !is_yes_first {
        requests.reverse();
    }
    let mut answers = one_after_the_other(&team.pool, (&team.router, &team.of_ana), requests).await;
    if !is_yes_first {
        answers.reverse();
    }
    assert_eq!(answers[0], SENT);
    let (corrected, copies) = match is_yes_first {
        true => (409, "agency true false true true, waits 4"),
        false => (200, ALL_KEPT),
    };
    assert_eq!(answers[1].0, corrected, "{}", answers[1].1);
    assert_eq!(asked.copies().await, copies);

    let owner = team.customer(&team.of_caio, "Lia do Caio").await;
    let other = team.property("agency", team.caio_id, &[owner]).await;
    let owner = owner.to_string();
    let late = team.rent(&team.of_ana, other, self::terms(&[&owner], &tenant, 5));
    refused(&late.await, 422, "tenant_ids");
}

#[sqlx::test(migrations = false)]
async fn a_yes_before_a_correction_erases_the_person_and_refuses_it(pool: PgPool) {
    a_yes_against_a_correction(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn a_correction_before_a_yes_keeps_the_person(pool: PgPool) {
    a_yes_against_a_correction(pool, false).await;
}
