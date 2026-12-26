use super::on_leaving::{Before, Left, fields};
use super::*;

const OF_THE_AGENCY: &str = "/api/broker-requests";

/// What who left does for a customer on the page of the departure.
impl Asked {
    pub(super) async fn looks_for(&self, person: &Person, number: &str) -> (u16, Value) {
        let session = person.sign_in(&self.router).await;
        let page = self.departure_of(person).await;
        let uri = page.replace("/requests", "/customers/search");
        let body = json!({ "number": number });
        call(&self.router, &session, "POST", &uri, body).await
    }

    pub(super) async fn passes_on(
        &self,
        person: &Person,
        contact: &str,
        body: Value,
    ) -> (u16, Value) {
        let session = person.sign_in(&self.router).await;
        let page = self.departure_of(person).await;
        let uri = page.replace("/requests", &format!("/customers/{contact}/requests"));
        call(&self.router, &session, "POST", &uri, body).await
    }

    /// The open ones, as owner and admin read them.
    pub(super) async fn passed_on(&self) -> Vec<Value> {
        let (status, answer) = get_as(&self.router, &self.of_ana, OF_THE_AGENCY).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer["data"].as_array().unwrap().clone()
    }

    /// Without `saw_held` or a list of what leaves, as a page that was just read.
    pub(super) async fn decides(&self, mut body: Value) -> (u16, Value) {
        let open = self.passed_on().await;
        if body.get("saw_held").is_none() {
            body["saw_held"] = json!(open[0]["place"] == "held");
        }
        let contact = open[0]["contact_id"].as_str().unwrap();
        let body = self.with_shown(contact, body).await;
        let uri = format!("{OF_THE_AGENCY}/{}/answer", open[0]["id"].as_str().unwrap());
        call(&self.router, &self.of_ana, "POST", &uri, body).await
    }

    pub(super) async fn page_of(&self, person: &Person) -> Value {
        let session = person.sign_in(&self.router).await;
        let uri = self.departure_of(person).await;
        let (status, page) = get_as(&self.router, &session, &uri).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page["data"].clone()
    }

    /// Bia records the request of the customer and Ana agrees. The page of Bia never tells.
    pub(super) async fn is_agreed(&self, contact: &str) {
        let bia = &self.people[1];
        assert_eq!(self.passes_on(bia, contact, erasure()).await, SENT);
        let page = self.page_of(bia).await;
        assert_eq!(self.decides(yes()).await, SENT);
        assert_eq!(self.page_of(bia).await, page);
    }

    pub(super) async fn cancels(&self, request: Uuid) {
        let uri = format!("/api/erasure-requests/{request}/cancel");
        let (status, answer) = call(&self.router, &self.of_ana, "POST", &uri, Value::Null).await;
        assert_eq!(status, 204, "{answer}");
    }

    pub(super) async fn broker_requests(&self, days: i64) {
        let requests = customers::broker_requests(&self.context);
        let now = clock::now() + time::Duration::days(days);
        requests.handle(now).await.unwrap();
    }
}

pub(super) fn erasure() -> Value {
    json!({ "kind": "erasure" })
}

pub(super) fn yes() -> Value {
    json!({ "answer": "done", "current_password": PASSWORD })
}

pub(super) const SENT: (u16, Value) = (204, Value::Null);

/// To the person who left, when nothing keeps the customer.
fn answered() -> (u16, Value) {
    (
        200,
        json!({ "data": { "kept_until": null, "waits_for_rental": false } }),
    )
}

#[sqlx::test(migrations = false)]
async fn who_went_is_found_by_their_broker_and_only_the_copy_of_the_agency_is_erased(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    let [_, bia, caio] = &asked.people;
    let audited = "SELECT count(*)::text FROM kernel.outbox o JOIN customers.contacts c \
         ON o.payload::text LIKE '%' || c.id || '%'";
    let before = text(&asked.pool, audited).await;
    let (status, found) = asked.looks_for(bia, CPFS[0]).await;
    assert_eq!(status, 200, "{found}");
    let row = &found["data"][0];
    assert_eq!(row["name"], "Cliente I.");
    assert_eq!(row.as_object().unwrap().len(), 2, "nothing else: {row}");
    let contact = row["contact_id"].as_str().unwrap();
    let nobody = (200, json!({ "data": [] }));
    assert_eq!(asked.looks_for(bia, CPFS[1]).await, nobody);
    assert_eq!(asked.looks_for(caio, CPFS[0]).await, nobody);
    assert_eq!(asked.looks_for(bia, "529982").await.0, 422);
    assert_eq!(
        text(&asked.pool, audited).await,
        before,
        "the agency knows nothing"
    );
    assert_eq!(asked.passes_on(caio, contact, erasure()).await.0, 404);

    assert_eq!(asked.passes_on(bia, contact, erasure()).await, SENT);
    assert_eq!(asked.passes_on(bia, contact, erasure()).await, SENT);
    let open = asked.passed_on().await;
    assert_eq!(open.len(), 1, "{open:?}");
    assert_eq!(
        [&open[0]["place"], &open[0]["customer_name"]],
        ["left", "Cliente I."]
    );
    assert_eq!(open[0]["is_late"], false);
    assert_eq!(asked.copies().await, "agency true true, waits 0");

    let without_password = json!({ "answer": "done" });
    let (status, answer) = asked.decides(without_password).await;
    assert_ne!(status, 204, "{answer}");
    assert_eq!(asked.passed_on().await.len(), 1);
    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(asked.passed_on().await.len(), 0);
    asked.broker_requests(0).await;
    assert_eq!(
        asked.copies().await,
        "agency true true, waits 0",
        "not copied yet"
    );
    assert_eq!(
        asked.search(&asked.of_ana, CPFS[0]).await,
        nobody,
        "gone at once"
    );
    assert_eq!(
        asked.passes_on(bia, contact, erasure()).await,
        SENT,
        "on the way"
    );
    assert_eq!(asked.passed_on().await.len(), 0);
    asked.copy().await;
    asked.broker_requests(0).await;
    assert_eq!(asked.copies().await, "agency false true, waits 2");

    asked.settle(30).await;
    asked.broker_requests(30).await;
    assert_eq!(
        asked.copies().await,
        "agency false true, waits 2",
        "no term runs"
    );
    let session = bia.sign_in(&asked.router).await;
    let page = asked.departure_of(bia).await;
    let (_, page) = get_as(&asked.router, &session, &page).await;
    assert_eq!(page["data"], json!([]), "and no question");
}

#[sqlx::test(migrations = false)]
async fn a_number_the_agency_wrote_finds_nobody(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    let uri = format!("/api/contacts/{}", left.contact);
    let change = json!({ "document": { "type": "cpf", "value": CPFS[1] } });
    let change = with_version(&asked.router, &asked.of_ana, &uri, change).await;
    let (status, answer) = call(&asked.router, &asked.of_ana, "PATCH", &uri, change).await;
    assert_eq!(status, 200, "{answer}");
    let (_, written) = asked.looks_for(left.bia(), CPFS[1]).await;
    assert_eq!(written, json!({ "data": [] }));
    for forget in [false, true] {
        if forget {
            // 30 days later only the list of the departure still has it.
            sqlx::query("UPDATE customers.contact_data_facts SET kept_value = NULL")
                .execute(&asked.pool)
                .await
                .unwrap();
        }
        let (_, known) = asked.looks_for(left.bia(), CPFS[0]).await;
        assert_eq!(
            known["data"][0]["contact_id"],
            json!(left.contact),
            "{known}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_yes_about_who_is_held_erases_everything_also_over_a_contest(pool: PgPool) {
    let before = Before {
        is_held: true,
        is_contested: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    let contact = left.contact.to_string();
    assert_eq!(asked.passes_on(left.bia(), &contact, erasure()).await, SENT);
    assert_eq!(asked.passed_on().await[0]["place"], "held");
    left.agency_settles(1).await;
    assert_eq!(left.status().await, "open", "the contest still counts");
    let caio = asked.people[2].sign_in(&asked.router).await;
    let (status, _) = get_as(&asked.router, &caio, OF_THE_AGENCY).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let page = asked.page_of(left.bia()).await;
    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(asked.page_of(left.bia()).await, page);
    assert_eq!(
        left.status().await,
        "open",
        "the same request, and no other"
    );
    assert_eq!(asked.copies().await, "agency true, waits 0");
    left.agency_settles(1).await;
    assert_eq!(left.status().await, "applied");
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn a_yes_about_who_is_held_opens_a_request_without_a_term(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    asked.cancels(left.request).await;
    asked.is_agreed(&left.contact.to_string()).await;
    let open = "SELECT count(*)::text FROM customers.erasure_requests WHERE status = 'open'";
    assert_eq!(text(&asked.pool, open).await, "1");
    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn who_is_already_asked_about_the_customer_answers_that_one(pool: PgPool) {
    let left = Left::begin(pool, Before::default()).await;
    let asked = &left.asked;
    let contact = left.contact.to_string();
    let (status, answer) = asked.passes_on(left.bia(), &contact, erasure()).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    let contest = json!({ "answer": "contested", "reason": "Ainda atendo" });
    assert_eq!(asked.answer(left.bia(), contest).await, answered());
    assert_eq!(asked.passes_on(left.bia(), &contact, erasure()).await, SENT);
    assert_eq!(
        asked.passed_on().await.len(),
        0,
        "the agency already loses its copy"
    );
}

#[sqlx::test(migrations = false)]
async fn without_an_answer_nothing_is_erased_and_a_no_needs_a_reason(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    let bia = &asked.people[1];
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    let contact = found["data"][0]["contact_id"].as_str().unwrap();
    assert_eq!(asked.passes_on(bia, contact, erasure()).await, SENT);
    let told = "SELECT format('%s named, %s not', count(actor_member_id), count(*) - count(actor_member_id)) \
         FROM customers.owner_notices WHERE kind = 'customer_request'";
    for (days, expected) in [
        (4, "1 named, 0 not"),
        (5, "1 named, 1 not"),
        (5, "1 named, 1 not"),
        (10, "1 named, 2 not"),
    ] {
        asked.broker_requests(days).await;
        assert_eq!(text(&asked.pool, told).await, expected, "day {days}");
    }
    sqlx::query("UPDATE customers.broker_requests SET created_at = now() - interval '10 days'")
        .execute(&asked.pool)
        .await
        .unwrap();
    assert_eq!(asked.passed_on().await[0]["is_late"], true);
    asked.broker_requests(90).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");

    assert_eq!(asked.decides(json!({ "answer": "refused" })).await.0, 422);
    let no = json!({ "answer": "refused", "reason": "Contrato em vigor" });
    assert_eq!(asked.decides(no).await, SENT);
    asked.broker_requests(90).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    let kept = "SELECT concat_ws(' ', answer, refuse_reason, num_nonnulls(customer_name, note)) FROM customers.broker_requests";
    assert_eq!(text(&asked.pool, kept).await, "refused Contrato em vigor 0");
    let audited =
        "SELECT count(*)::text FROM kernel.outbox WHERE payload::text LIKE '%Contrato em vigor%'";
    assert_eq!(text(&asked.pool, audited).await, "0");
    assert_eq!(asked.passes_on(bia, contact, erasure()).await, SENT);
    assert_eq!(asked.passed_on().await.len(), 1, "asked again");
}

#[sqlx::test(migrations = false)]
async fn each_correction_is_kept_and_changes_nothing(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    let contact = found["data"][0]["contact_id"].as_str().unwrap();
    let correct = |note: &str| json!({ "kind": "correction", "note": note });
    for note in ["O telefone", "O e-mail", "O telefone"] {
        assert_eq!(asked.passes_on(bia, contact, correct(note)).await, SENT);
    }
    let empty = json!({ "kind": "correction" });
    assert_eq!(asked.passes_on(bia, contact, empty).await.0, 422);
    let open = asked.passed_on().await;
    let notes: Vec<_> = open.iter().map(|one| one["note"].as_str()).collect();
    assert_eq!(notes, [Some("O telefone"), Some("O e-mail")]);
    let no = json!({ "answer": "refused", "reason": "Não" });
    assert_eq!(asked.decides(no).await.0, 422);
    assert_eq!(asked.decides(json!({ "answer": "done" })).await, SENT);
    assert_eq!(asked.passed_on().await[0]["note"], "O e-mail");
    assert_eq!(asked.copies().await, "agency true, waits 0");
}

#[sqlx::test(migrations = false)]
async fn who_was_removed_before_leaving_is_erased_in_the_removed_ones(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_bia = people[1].sign_in(&router).await;
    let removed = json!({
        "name": "Cliente Removida", "whatsapp": "62987654321", "ownership": "me",
        "document": { "type": "cpf", "value": CPFS[0] },
    });
    let removed = create(&router, &of_bia, "/api/contacts", removed).await;
    sqlx::query("UPDATE customers.contacts SET deleted_at = now()")
        .execute(&pool)
        .await
        .unwrap();
    let of_ana = leave_holding(&pool, (&router, &app), (workspace_id, &people), &[]).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(app.clone(), emails.clone(), Arc::default());
    let asked = Asked {
        context: customers_context(&app, &auth),
        pool,
        app,
        router,
        emails,
        of_ana,
        people,
    };
    let bia = &asked.people[1];
    for number in [CPFS[0], "62987654321"] {
        let (_, found) = asked.looks_for(bia, number).await;
        let expected = json!([{ "contact_id": removed, "name": "Cliente R." }]);
        assert_eq!(found["data"], expected);
    }
    let contact = removed.to_string();
    assert_eq!(asked.passes_on(bia, &contact, erasure()).await, SENT);
    assert_eq!(asked.passed_on().await[0]["place"], "removed");
    let (status, answer) = asked.decides(yes()).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    let uri = format!("/api/contacts/{removed}/anonymize");
    let name = json!({ "name": "Cliente Removida" });
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, name).await;
    assert!(status < 300, "{answer}");
    assert_eq!(asked.passed_on().await.len(), 0);
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    assert_eq!(found["data"], json!([]));
}

/// Reading the notices answers nobody.
#[sqlx::test(migrations = false)]
async fn what_waits_is_counted_until_it_is_answered(pool: PgPool) {
    const UNSEEN: &str = "/api/owner-notices?unseen=true";
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    let bia = &asked.people[1];
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    let contact = found["data"][0]["contact_id"].as_str().unwrap();
    assert_eq!(asked.passes_on(bia, contact, erasure()).await, SENT);
    // The deal of Bia left without a commission, and nobody records one here.
    let one = json!({ "customer_requests": 1, "erasures_to_confirm": 0, "deals_to_answer": 1 });
    let (status, unseen) = get_as(&asked.router, &asked.of_ana, UNSEEN).await;
    assert_eq!(status, StatusCode::OK, "{unseen}");
    assert_eq!(unseen["waiting_in_departures"], one);
    let listed = unseen["data"].as_array().unwrap().iter();
    let ids: Vec<_> = listed.map(|notice| notice["id"].clone()).collect();
    assert!(!ids.is_empty());
    let body = json!({ "ids": ids });
    let uri = "/api/owner-notices/seen";
    assert_eq!(
        call(&asked.router, &asked.of_ana, "POST", uri, body).await,
        SENT
    );
    let (_, seen) = get_as(&asked.router, &asked.of_ana, UNSEEN).await;
    assert_eq!(seen["meta"]["total"], 0);
    assert_eq!(seen["waiting_in_departures"], one);

    let of_caio = asked.people[2].sign_in(&asked.router).await;
    let (status, of_a_broker) = get_as(&asked.router, &of_caio, UNSEEN).await;
    assert_eq!(status, StatusCode::OK, "{of_a_broker}");
    assert_eq!(of_a_broker["waiting_in_departures"], Value::Null);

    let no = json!({ "answer": "refused", "reason": "Contrato em vigor" });
    assert_eq!(asked.decides(no).await, SENT);
    let (_, answered) = get_as(&asked.router, &asked.of_ana, UNSEEN).await;
    let none = json!({ "customer_requests": 0, "erasures_to_confirm": 0, "deals_to_answer": 1 });
    assert_eq!(answered["waiting_in_departures"], none);
}

#[sqlx::test(migrations = false)]
async fn another_agency_neither_reads_nor_answers_what_who_left_recorded(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    let contact = found["data"][0]["contact_id"].as_str().unwrap();
    assert_eq!(asked.passes_on(bia, contact, erasure()).await, SENT);
    let phone = "+5562900000004";
    let dora = Person::insert(&asked.pool, "dora@example.com", phone, CPFS[1], "owner").await;
    let another = Uuid::now_v7();
    for sql in [
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         SELECT $1, 'Outra Inventada', 'agency', 'cnpj', '11444777000161', now(), now() WHERE $2 IS NOT NULL",
        "UPDATE auth.members SET workspace_id = $1, kind = 'agency' WHERE user_id = $2",
    ] {
        let moved = sqlx::query(sql).bind(another).bind(dora.user_id);
        assert_eq!(moved.execute(&asked.pool).await.unwrap().rows_affected(), 1);
    }
    let of_dora = dora.sign_in(&asked.router).await;
    let (status, listed) = get_as(&asked.router, &of_dora, OF_THE_AGENCY).await;
    assert_eq!((status, &listed["data"]), (StatusCode::OK, &json!([])));
    asked
        .run("UPDATE customers.departure_contacts SET items_told_on = now()")
        .await;
    for (session, waiting) in [(&asked.of_ana, 1), (&of_dora, 0)] {
        let uri = "/api/member-departures/erasures-to-confirm";
        let (status, listed) = get_as(&asked.router, session, uri).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        assert_eq!(listed["data"].as_array().unwrap().len(), waiting);
        let (_, notices) = get_as(&asked.router, session, "/api/owner-notices").await;
        let counted = json!({
            "customer_requests": waiting, "erasures_to_confirm": waiting, "deals_to_answer": waiting,
        });
        assert_eq!(notices["waiting_in_departures"], counted);
    }
    let id = asked.passed_on().await[0]["id"].clone();
    let uri = format!("{OF_THE_AGENCY}/{}/answer", id.as_str().unwrap());
    let (status, answer) = call(&asked.router, &of_dora, "POST", &uri, yes()).await;
    assert_eq!(status, 404, "{answer}");
    assert_eq!(asked.passed_on().await.len(), 1);
}

fn contested() -> Value {
    json!({ "answer": "contested", "reason": "Ainda atendo" })
}

pub(super) async fn held(pool: PgPool) -> Left {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    Left::begin(pool, before).await
}

#[sqlx::test(migrations = false)]
async fn a_yes_counts_only_for_what_the_page_said_would_be_erased(pool: PgPool) {
    let left = held(pool).await;
    let asked = &left.asked;
    let bia = left.bia();
    let answered = async |saw_held: Value| {
        let mut body = yes();
        body["saw_held"] = saw_held;
        let (status, answer) = asked.decides(body).await;
        assert_eq!(asked.passed_on().await.len(), 1, "still open: {answer}");
        (status, answer["error"].clone())
    };
    asked.cancels(left.request).await;
    let contact = left.contact.to_string();
    assert_eq!(asked.passes_on(bia, &contact, erasure()).await, SENT);

    let (status, error) = answered(Value::Null).await;
    assert_eq!((status, &error["field"]), (422, &json!("saw_held")));
    let (status, error) = answered(json!(false)).await;
    assert_eq!((status, &error["code"]), (409, &json!("conflict")));
    assert_eq!(asked.passed_on().await[0]["place"], "held");

    let (status, answer) = left.release().await;
    assert_eq!(status, 204, "{answer}");
    asked.copy().await;
    let (status, error) = answered(json!(true)).await;
    assert_eq!((status, &error["code"]), (409, &json!("conflict")));
    left.agency_settles(1).await;
    asked.broker_requests(0).await;
    assert_eq!(asked.passed_on().await[0]["place"], "left");
    assert_eq!(asked.copies().await, "agency true, waits 1");

    let id = asked.passed_on().await[0]["id"].clone();
    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(asked.copies().await, "agency false, waits 1");
    let uri = format!("{OF_THE_AGENCY}/{}/answer", id.as_str().unwrap());
    for saw_held in [false, true] {
        let mut again = yes();
        again["saw_held"] = json!(saw_held);
        let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, again).await;
        let error = &answer["error"];
        assert_eq!((status, &error["code"]), (409, &json!("refused")));
        assert_eq!(error["message"], "Este pedido já foi respondido.");
    }
}

async fn agreed_before_the_hold_ends(pool: PgPool, was_contested: bool) {
    let left = held(pool).await;
    let asked = &left.asked;
    if was_contested {
        assert_eq!(asked.answer(left.bia(), contested()).await, answered());
    } else {
        asked.cancels(left.request).await;
    }
    asked.is_agreed(&left.contact.to_string()).await;
    let (status, answer) = left.release().await;
    assert_eq!(status, 204, "{answer}");
    let (_, found) = asked.search(&asked.of_ana, CPFS[0]).await;
    assert_eq!(found["data"], json!([]), "the agency already agreed");
    asked.copy().await;
    assert_eq!(asked.copies().await, "agency true, waits 0");
    asked.open_account(left.bia()).await;
    asked.arrive().await;
    let arrived = "SELECT count(*)::text FROM customers.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "0");
    let expected = if was_contested {
        "contested"
    } else {
        "cancelled"
    };
    assert_eq!(asked.read(left.bia()).await["answer"], expected);
    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn nothing_waits_when_the_hold_ends_after_a_yes(pool: PgPool) {
    agreed_before_the_hold_ends(pool, false).await;
}

#[sqlx::test(migrations = false)]
async fn nothing_waits_when_the_hold_ends_after_a_yes_over_a_contest(pool: PgPool) {
    agreed_before_the_hold_ends(pool, true).await;
}

/// The yes ends what was open about the customer, and nothing of that may show.
async fn the_page_never_tells(pool: PgPool, is_open: bool, ends_first: bool) {
    let before = Before {
        is_held: true,
        is_contested: !is_open,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    if is_open {
        asked.cancels(left.request).await;
    }
    let contact = left.contact.to_string();
    assert_eq!(asked.passes_on(left.bia(), &contact, erasure()).await, SENT);
    if is_open {
        for block in [None, Some("profession")] {
            let (router, of_ana) = (&asked.router, &asked.of_ana);
            let fields = fields(block);
            let (status, answer) =
                erasure_requests::ask_to_erase(router, of_ana, left.contact, &fields).await;
            assert_eq!(status, 201, "{answer}");
        }
    }
    let shown = async || {
        let page = asked.page_of(left.bia()).await;
        let rows = page.as_array().unwrap().iter();
        assert!(
            rows.clone().all(|row| row["was_applied"] == false),
            "{page}"
        );
        let answers = rows.map(|row| row["answer"].as_str().unwrap_or("open").to_owned());
        answers.collect::<Vec<_>>()
    };
    let (open, later): (&[&str], &[&str]) = if is_open {
        (&["open", "open", "cancelled"], &["cancelled"])
    } else {
        (&[], &[])
    };
    assert_eq!(shown().await, open);
    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(shown().await, open);
    if ends_first {
        let (status, answer) = left.release().await;
        assert_eq!(status, 204, "{answer}");
        assert_eq!(shown().await, later);
        asked.copy().await;
    }
    left.agency_settles(1).await;
    assert_eq!(shown().await, later);
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn a_yes_over_an_old_contest_never_shows(pool: PgPool) {
    the_page_never_tells(pool, false, false).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_over_an_old_contest_never_shows_when_the_hold_ends(pool: PgPool) {
    the_page_never_tells(pool, false, true).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_over_an_open_question_never_shows(pool: PgPool) {
    the_page_never_tells(pool, true, false).await;
}

#[sqlx::test(migrations = false)]
async fn a_yes_over_an_open_question_never_shows_when_the_hold_ends(pool: PgPool) {
    the_page_never_tells(pool, true, true).await;
}

/// Always the same, so that it is no sign of the answer of the agency.
#[sqlx::test(migrations = false)]
async fn the_page_says_that_they_asked_to_erase_and_not_the_answer(pool: PgPool) {
    let left = held(pool).await;
    let asked = &left.asked;
    let contact = left.contact.to_string();
    let bia = left.bia();
    let says = async || asked.read(bia).await["has_own_erasure_request"].clone();
    assert_eq!(asked.answer(bia, contested()).await, answered());
    assert_eq!(says().await, json!(false));
    assert_eq!(asked.passes_on(bia, &contact, erasure()).await, SENT);
    assert_eq!(says().await, json!(true), "open");
    let no = json!({ "answer": "refused", "reason": "Contrato em vigor" });
    assert_eq!(asked.decides(no).await, SENT);
    assert_eq!(says().await, json!(true), "refused");
    asked.is_agreed(&contact).await;
    assert_eq!(says().await, json!(true), "agreed");
}

#[sqlx::test(migrations = false)]
async fn a_yes_given_up_by_the_agency_erases_nothing_and_may_be_asked_again(pool: PgPool) {
    let left = held(pool).await;
    let asked = &left.asked;
    let contact = left.contact.to_string();
    assert_eq!(asked.answer(left.bia(), contested()).await, answered());
    asked.is_agreed(&contact).await;
    asked.cancels(left.request).await;
    assert_eq!(asked.read(left.bia()).await["answer"], "contested");
    left.agency_settles(1).await;
    assert_eq!(asked.passes_on(left.bia(), &contact, erasure()).await, SENT);
    assert_eq!(asked.passed_on().await.len(), 1);
    let (status, answer) = left.release().await;
    assert_eq!(status, 204, "{answer}");
    asked.copy().await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
}

/// The agency may still give its own request up, and then nobody would know that the customer asked.
#[sqlx::test(migrations = false)]
async fn what_the_agency_may_still_cancel_does_not_hide_the_request(pool: PgPool) {
    let left = held(pool).await;
    let asked = &left.asked;
    assert_eq!(asked.answer(left.bia(), yes()).await, answered());
    let contact = left.contact.to_string();
    assert_eq!(asked.passes_on(left.bia(), &contact, erasure()).await, SENT);
    asked.cancels(left.request).await;
    assert_eq!(asked.passed_on().await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_contest_after_the_yes_stays_on_the_page(pool: PgPool) {
    let left = held(pool).await;
    let asked = &left.asked;
    asked.cancels(left.request).await;
    let contact = left.contact.to_string();
    assert_eq!(asked.passes_on(left.bia(), &contact, erasure()).await, SENT);
    let (status, answer) =
        erasure_requests::ask_to_erase(&asked.router, &asked.of_ana, left.contact, &fields(None))
            .await;
    assert_eq!(status, 201, "{answer}");
    let page = asked.page_of(left.bia()).await;
    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(asked.page_of(left.bia()).await, page);
    let rows = page.as_array().unwrap();
    let open = rows.iter().find(|row| row["answer"].is_null()).unwrap();
    let session = left.bia().sign_in(&asked.router).await;
    let uri = asked.departure_of(left.bia()).await;
    let uri = format!("{uri}/{}/answer", open["id"].as_str().unwrap());
    let answer = call(&asked.router, &session, "POST", &uri, contested()).await;
    assert_eq!(answer, answered());
    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
    let page = asked.page_of(left.bia()).await;
    let mut rows = page.as_array().unwrap().iter();
    let contested = rows.find(|row| row["id"] == open["id"]).unwrap();
    assert_eq!(
        (&contested["answer"], &contested["was_applied"]),
        (&json!("contested"), &json!(false)),
        "it would tell the yes"
    );
}

#[sqlx::test(migrations = false)]
async fn a_closed_deal_keeps_who_is_held_after_the_yes(pool: PgPool) {
    let left = held(pool).await;
    let asked = &left.asked;
    asked.cancels(left.request).await;
    sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, deal_id, kind, amount_cents, occurred_at, \
         created_at, updated_at) SELECT gen_random_uuid(), workspace_id, id, 'deal_closed', 1, \
         now() - interval '1 day', now() - interval '1 day', now() FROM customers.deals WHERE id = $1",
    )
    .bind(left.sale)
    .execute(&asked.pool)
    .await
    .unwrap();
    asked.is_agreed(&left.contact.to_string()).await;
    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency true, waits 0");
    left.agency_settles(366 * 6).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn a_closed_deal_keeps_the_copy_of_who_went_after_the_yes(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    sqlx::query("UPDATE customers.activities SET occurred_at = now() WHERE kind = 'deal_closed'")
        .execute(&asked.pool)
        .await
        .unwrap();
    asked.copy().await;
    let (_, found) = asked.looks_for(&asked.people[1], CPFS[0]).await;
    let contact = found["data"][0]["contact_id"].as_str().unwrap();
    asked.is_agreed(contact).await;
    asked.broker_requests(90).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.broker_requests(366 * 6).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

#[sqlx::test(migrations = false)]
async fn a_yes_erases_who_was_removed_with_a_contested_request_open(pool: PgPool) {
    let before = Before {
        is_contested: true,
        is_removed: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    asked.is_agreed(&left.contact.to_string()).await;
    left.agency_settles(1).await;
    assert_eq!(left.status().await, "applied");
    let erased = "SELECT count(anonymized_at)::text FROM customers.contacts";
    assert_eq!(text(&asked.pool, erased).await, "1");
}

/// Bia opened her account and her customer arrived there.
pub(super) async fn arrived(asked: &Asked) -> (String, Uuid) {
    let bia = &asked.people[1];
    asked.copy().await;
    asked.open_account(bia).await;
    asked.arrive().await;
    let contact = text(
        &asked.pool,
        "SELECT contact_id::text FROM customers.arrivals",
    )
    .await;
    (bia.sign_in(&asked.router).await, contact.parse().unwrap())
}

pub(super) async fn arrived_from(asked: &Asked, session: &str, contact: Uuid) -> Value {
    let uri = format!("/api/contacts/{contact}/anonymize");
    let (status, preview) = get_as(&asked.router, session, &uri).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    preview["data"]["arrived_from"].clone()
}

#[sqlx::test(migrations = false)]
async fn who_anonymizes_here_may_tell_the_agency_that_never_learns_of_the_account(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    let (of_bia, contact) = arrived(&asked).await;
    let from = arrived_from(&asked, &of_bia, contact).await;
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    let there = found["data"][0]["contact_id"].as_str().unwrap().to_owned();
    let page = asked.departure_of(bia).await;
    let departure = page.split('/').nth(3).unwrap();
    let expected = json!([{ "departure_id": departure, "contact_id": there }]);
    assert_eq!(from, expected);
    assert_eq!(asked.passed_on().await.len(), 0, "reading tells nothing");

    assert_eq!(asked.passes_on(bia, &there, erasure()).await, SENT);
    let told = json!(asked.passed_on().await).to_string();
    assert!(!told.contains(&contact.to_string()), "{told}");
    assert!(!told.contains("Conta Inventada"), "{told}");
    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(asked.copies().await, "agency false, waits 0");
    assert_eq!(
        arrived_from(&asked, &of_bia, contact).await,
        expected,
        "the same without the copy of the agency"
    );

    let name = json!({ "name": "Cliente Inventada" });
    let uri = format!("/api/contacts/{contact}/anonymize");
    let (status, answer) = call(&asked.router, &of_bia, "POST", &uri, name).await;
    assert_eq!(status, 204, "{answer}");
}

/// Two clicks at once, and a page that sends it again because the answer was lost.
#[sqlx::test(migrations = false)]
async fn telling_the_agency_again_leaves_one_request(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let (of_bia, contact) = arrived(&asked).await;
    let from = arrived_from(&asked, &of_bia, contact).await;
    let uri = format!(
        "/api/departures/{}/customers/{}/requests",
        from[0]["departure_id"].as_str().unwrap(),
        from[0]["contact_id"].as_str().unwrap()
    );
    let send = || call(&asked.router, &of_bia, "POST", &uri, erasure());
    let twice = one_behind_the_other(&asked.pool, send(), send()).await;
    assert_eq!(twice, (SENT, SENT));
    assert_eq!(send().await, SENT);
    let recorded = "SELECT concat_ws(' ', \
         (SELECT count(*) FROM customers.broker_requests), \
         (SELECT count(*) FROM customers.owner_notices WHERE kind = 'customer_request'), \
         (SELECT count(*) FROM kernel.outbox WHERE payload::text LIKE '%customer_request_id%'))";
    assert_eq!(text(&asked.pool, recorded).await, "1 1 1");

    assert_eq!(asked.decides(yes()).await, SENT);
    assert_eq!(send().await.0, 404, "erased there");
    assert_eq!(asked.passed_on().await.len(), 0);
}

#[sqlx::test(migrations = false)]
async fn only_who_left_reads_where_a_customer_arrived_from(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let (of_bia, contact) = arrived(&asked).await;
    let nobody = json!([]);
    let own = register(&asked.router, &of_bia, "Outra Inventada", None).await;
    assert_eq!(arrived_from(&asked, &of_bia, own).await, nobody);
    let uri = format!("/api/contacts/{contact}/anonymize");
    let (status, _) = get_as(&asked.router, &asked.of_ana, &uri).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let closed = sqlx::query(
        "INSERT INTO customers.activities (id, workspace_id, deal_id, kind, amount_cents, occurred_at, \
         created_at, updated_at) SELECT gen_random_uuid(), workspace_id, deal_id, 'deal_closed', 1, \
         now(), now(), now() FROM customers.deal_parties WHERE contact_id = $1",
    )
    .bind(contact)
    .execute(&asked.pool)
    .await
    .unwrap();
    assert_eq!(closed.rows_affected(), 1);
    assert_eq!(
        arrived_from(&asked, &of_bia, contact).await,
        nobody,
        "it cannot be erased here yet"
    );
    sqlx::query("DELETE FROM customers.activities WHERE occurred_at > now() - interval '1 hour' AND kind = 'deal_closed'")
        .execute(&asked.pool)
        .await
        .unwrap();
    assert_ne!(arrived_from(&asked, &of_bia, contact).await, nobody);
    sqlx::query("UPDATE customers.departures SET user_id = $1")
        .bind(asked.people[2].user_id)
        .execute(&asked.pool)
        .await
        .unwrap();
    assert_eq!(arrived_from(&asked, &of_bia, contact).await, nobody);
}

#[sqlx::test(migrations = false)]
async fn two_who_arrived_and_were_merged_come_from_two_places(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    let (of_bia, contact) = arrived(&asked).await;
    let other = register(&asked.router, &of_bia, "Outra Inventada", None).await;
    // As if both had been of Bia.
    for sql in [
        "INSERT INTO customers.arrivals (workspace_id, contact_id, package_id, arrived_at, changes, missing_files, \
         files_may_name_others) SELECT c.workspace_id, c.id, p.id, now(), '{}', '{}', false \
         FROM customers.contacts c, customers.departure_packages p WHERE c.id = $1 AND p.arrived_at IS NULL",
        "UPDATE customers.departures SET user_id = (SELECT m.user_id FROM auth.members m \
         JOIN customers.contacts c ON c.workspace_id = m.workspace_id WHERE c.id = $1)",
    ] {
        sqlx::query(sql)
            .bind(other)
            .execute(&asked.pool)
            .await
            .unwrap();
    }
    let version = async |contact: Uuid| {
        let uri = format!("/api/contacts/{contact}");
        with_version(&asked.router, &of_bia, &uri, json!({})).await["version"].clone()
    };
    let merge = json!({
        "version": version(contact).await, "other_id": other, "other_version": version(other).await,
    });
    let uri = format!("/api/contacts/{contact}/merge");
    let (status, answer) = call(&asked.router, &of_bia, "POST", &uri, merge).await;
    assert_eq!(status, 200, "{answer}");
    let from = arrived_from(&asked, &of_bia, contact).await;
    assert_eq!(from.as_array().unwrap().len(), 2, "{from}");
}

/// Caio left the same agency, and the number and the customer are right: only the departure is of Bia.
#[sqlx::test(migrations = false)]
async fn nobody_else_searches_nor_records_in_the_departure_of_somebody(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    let [_, bia, caio] = &asked.people;
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    let contact = found["data"][0]["contact_id"].as_str().unwrap();
    let of_bia = asked.departure_of(bia).await;
    let search = of_bia.replace("/requests", "/customers/search");
    let record = of_bia.replace("/requests", &format!("/customers/{contact}/requests"));
    let events = "SELECT count(*)::text FROM kernel.outbox";
    let of_caio = caio.sign_in(&asked.router).await;
    let before = text(&asked.pool, events).await;
    for session in [&of_caio, &asked.of_ana] {
        let number = json!({ "number": CPFS[0] });
        for (uri, body) in [(&search, number), (&record, erasure())] {
            let (status, answer) = call(&asked.router, session, "POST", uri, body).await;
            assert_eq!(status, 404, "{uri} {answer}");
        }
    }
    assert_eq!(text(&asked.pool, events).await, before);
    assert_eq!(asked.passed_on().await.len(), 0);
}
