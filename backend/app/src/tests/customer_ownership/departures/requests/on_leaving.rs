use super::*;

const PASSED_ON: &str = "A contestação que você fez antes de sair não vale";

/// Bia left with one request to erase open about her only customer.
struct Left {
    asked: Asked,
    contact: Uuid,
    sale: Uuid,
    request: Uuid,
}

#[derive(Clone, Copy, Default)]
struct Before {
    is_held: bool,
    is_contested: bool,
    block: Option<&'static str>,
}

fn fields(block: Option<&'static str>) -> Vec<(&'static str, &'static [u8])> {
    let always: [(&str, &[u8]); 2] = [
        ("reason", b"A pessoa pediu"),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let mut fields = always.to_vec();
    fields.extend(block.map(|block| ("block", block.as_bytes())));
    fields
}

impl Left {
    async fn begin(pool: PgPool, before: Before) -> Self {
        let app = app_role_pool(&pool).await;
        let router = router(app.clone());
        let (workspace_id, people) = agency(&pool).await;
        let [ana, bia, _] = &people;
        let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
        let contact = json!({
            "name": "Cliente Inventada", "whatsapp": "62987654321", "ownership": "me",
            "profession": "Inventada", "document": { "type": "cpf", "value": CPFS[0] },
        });
        let contact = create(&router, &of_bia, "/api/contacts", contact).await;
        let sale = closing_questions::sale_of(&router, &of_bia, contact).await;
        let fields = fields(before.block);
        let (status, answer) =
            erasure_requests::ask_to_erase(&router, &of_ana, contact, &fields).await;
        assert_eq!(status, 201, "{answer}");
        let request = id_of(&answer);
        if before.is_contested {
            let uri = format!("/api/erasure-requests/{request}/contest");
            let contest = json!({ "reason": "Antes de sair", "is_attached": false });
            let (status, answer) = call(&router, &of_bia, "POST", &uri, contest).await;
            assert_eq!(status, 204, "{answer}");
        }
        let sales: &[Uuid] = if before.is_held { &[sale] } else { &[] };
        leave_holding(&pool, (&router, &app), (workspace_id, &people), sales).await;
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
        Self {
            asked,
            contact,
            sale,
            request,
        }
    }

    fn bia(&self) -> &Person {
        &self.asked.people[1]
    }

    /// The routine of the requests of the agency.
    async fn agency_settles(&self, days: i64) {
        erasure_requests::days_later(&self.asked.app, days).await;
    }

    async fn status(&self) -> String {
        let status = "SELECT string_agg(status, ' ') FROM customers.erasure_requests";
        text(&self.asked.pool, status).await
    }

    async fn professions(&self) -> String {
        let professions = "SELECT format('agency %s, listed %s, waits %s', \
             (SELECT count(profession) FROM customers.contacts), \
             (SELECT count(*) FROM customers.departure_fields WHERE block = 'profession'), \
             (SELECT count(*) FROM customers.departure_package_fields WHERE block = 'profession'))";
        text(&self.asked.pool, professions).await
    }

    async fn release(&self) -> (u16, Value) {
        let Asked { router, of_ana, .. } = &self.asked;
        let uri = format!("/api/deals/{}", self.sale);
        let body = json!({ "confirms_customer_leaves": true, "confirms_deal_leaves": true });
        let body = with_version(router, of_ana, &uri, body).await;
        call(router, of_ana, "POST", &format!("{uri}/release"), body).await
    }

    async fn shown_to_the_agency(&self) -> Value {
        let Asked { router, of_ana, .. } = &self.asked;
        let (_, listed) = get_as(router, of_ana, "/api/erasure-requests").await;
        listed["data"][0].clone()
    }

    async fn pages(&self) -> usize {
        let session = self.bia().sign_in(&self.asked.router).await;
        let uri = self.asked.departure_of(self.bia()).await;
        let (_, answer) = get_as(&self.asked.router, &session, &uri).await;
        answer["data"].as_array().unwrap().len()
    }
}

#[sqlx::test(migrations = false)]
async fn a_request_open_on_leaving_erases_each_copy_by_its_own_way(pool: PgPool) {
    let left = Left::begin(pool, Before::default()).await;
    let asked = &left.asked;
    let read = asked.read(left.bia()).await;
    assert_eq!(read["is_held"], false, "{read}");
    assert_eq!(read["block"], Value::Null);
    assert_eq!(read["contested_before"], false);
    let (_, found) = asked.search(&asked.of_ana, CPFS[0]).await;
    assert_eq!(found, json!({ "data": [] }), "already asked");
    let uri = format!("/api/erasure-requests/{}/cancel", left.request);
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, Value::Null).await;
    assert_eq!(status, 409, "{answer}");
    let shown = left.shown_to_the_agency().await;
    assert_eq!(shown["is_only_agency_copy"], true, "{shown}");
    assert_eq!([&shown["can_cancel"], &shown["can_attach"]], [false, false]);

    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency true, waits 0", "not copied");
    asked.copy().await;
    asked.settle(0).await;
    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(left.status().await, "applied");
    asked.settle(10).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    asked.settle(11).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
    assert_eq!(asked.read(left.bia()).await["answer"], "expired");
}

#[sqlx::test(migrations = false)]
async fn a_contest_from_before_leaving_is_asked_again(pool: PgPool) {
    let before = Before {
        is_contested: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    assert_eq!(asked.read(left.bia()).await["contested_before"], true);
    asked.copy().await;
    asked.settle(0).await;
    let sent = asked.emails.sent();
    assert!(sent[0].text.contains(PASSED_ON), "{}", sent[0].text);

    let contest = json!({ "answer": "contested", "reason": "Ainda atendo" });
    let (status, answer) = asked.answer(left.bia(), contest).await;
    assert_eq!(status, 204, "{answer}");
    left.agency_settles(1).await;
    asked.settle(20).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    let told = "SELECT count(*)::text FROM kernel.outbox WHERE payload::text LIKE '%Ainda atendo%'";
    assert_eq!(text(&asked.pool, told).await, "0");
}

#[sqlx::test(migrations = false)]
async fn one_item_leaves_what_waits_and_the_customer_still_arrives(pool: PgPool) {
    let before = Before {
        block: Some("profession"),
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    assert_eq!(asked.read(left.bia()).await["block"], "profession");
    asked.found(CPFS[0]).await;
    assert_eq!(left.professions().await, "agency 1, listed 1, waits 0");
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(left.bia(), done).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(left.professions().await, "agency 1, listed 0, waits 0");

    left.agency_settles(1).await;
    assert_eq!(left.professions().await, "agency 1, listed 0, waits 0");
    asked.copy().await;
    assert_eq!(left.professions().await, "agency 1, listed 0, waits 0");
    left.agency_settles(1).await;
    assert_eq!(left.professions().await, "agency 0, listed 0, waits 0");
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.open_account(left.bia()).await;
    asked.arrive().await;
    let arrived = "SELECT count(*)::text FROM customers.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "1");
}

#[sqlx::test(migrations = false)]
async fn one_item_without_an_answer_leaves_only_what_waits(pool: PgPool) {
    let before = Before {
        block: Some("profession"),
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    left.asked.copy().await;
    assert_eq!(left.professions().await, "agency 1, listed 1, waits 1");
    left.agency_settles(1).await;
    assert_eq!(left.professions().await, "agency 0, listed 0, waits 1");
    left.asked.settle(0).await;
    left.asked.settle(11).await;
    assert_eq!(left.professions().await, "agency 0, listed 0, waits 0");
    assert_eq!(left.asked.copies().await, "agency true, waits 1");
}

#[sqlx::test(migrations = false)]
async fn a_contest_about_a_held_customer_counts_in_the_agency(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    let read = asked.read(left.bia()).await;
    assert_eq!(read["is_held"], true, "{read}");
    assert_eq!(
        left.shown_to_the_agency().await["contest_until"],
        read["answer_until"]
    );
    let contest =
        |saw: bool| json!({ "answer": "contested", "reason": "Ainda atendo", "saw_document": saw });
    let (status, answer) = asked.answer(left.bia(), contest(true)).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (409, &json!("conflict"))
    );
    let (status, answer) = asked.answer(left.bia(), contest(false)).await;
    assert_eq!(status, 204, "{answer}");
    let shown = left.shown_to_the_agency().await;
    assert_eq!(shown["contest_reason"], "Ainda atendo", "{shown}");
    assert_eq!(shown["can_attach"], true);

    left.agency_settles(11).await;
    assert_eq!(left.status().await, "fallen");
    assert_eq!(asked.read(left.bia()).await["answer"], "contested");
}

#[sqlx::test(migrations = false)]
async fn who_left_ends_the_term_of_a_held_customer(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    left.agency_settles(1).await;
    assert_eq!(left.status().await, "open");
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(left.bia(), done).await;
    assert_eq!(status, 204, "{answer}");
    left.agency_settles(1).await;
    assert_eq!(left.status().await, "applied");
    let listed = "SELECT count(*)::text FROM customers.departure_fields";
    assert_eq!(text(&asked.pool, listed).await, "0");
    assert_eq!(asked.read(left.bia()).await["answer"], "done");
}

#[sqlx::test(migrations = false)]
async fn a_request_the_agency_gives_up_has_nothing_to_answer(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    let uri = format!("/api/erasure-requests/{}/cancel", left.request);
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, Value::Null).await;
    assert_eq!(status, 204, "{answer}");
    let read = asked.read(left.bia()).await;
    assert_eq!(read["answer"], "cancelled");
    assert_eq!(read["customer_name"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn the_end_of_a_hold_asks_who_contested_before_leaving(pool: PgPool) {
    let before = Before {
        is_held: true,
        is_contested: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    assert_eq!(left.pages().await, 0, "the term of the agency is running");
    asked.settle(0).await;
    assert!(asked.emails.sent().is_empty());

    let (status, answer) = left.release().await;
    assert_eq!(status, 204, "{answer}");
    let read = asked.read(left.bia()).await;
    assert_eq!([&read["is_held"], &read["contested_before"]], [false, true]);
    let days = "SELECT concat_ws(' ', answer_until - (now() AT TIME ZONE 'America/Sao_Paulo')::date, \
                answer_at_most - answer_until) FROM customers.departure_requests";
    assert_eq!(text(&asked.pool, days).await, "10 5");
    asked.settle(0).await;
    assert!(asked.emails.sent()[0].text.contains(PASSED_ON));
    asked.copy().await;
    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

/// The term ran out long ago, while the 5 years of a closed deal kept the customer.
#[sqlx::test(migrations = false)]
async fn the_end_of_a_hold_leaves_three_days_after_the_email(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    asked.settle(0).await;
    sqlx::query(
        "UPDATE customers.departure_requests SET answer_until = current_date - 60, told_at = now() - interval '69 days'",
    )
    .execute(&asked.pool)
    .await
    .unwrap();
    let (status, answer) = left.release().await;
    assert_eq!(status, 204, "{answer}");
    asked.copy().await;
    asked.settle(0).await;
    let sent = asked.emails.sent();
    assert_eq!(sent.len(), 2, "told again");
    assert_ne!(sent[0].id, sent[1].id);
    asked.settle(3).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.settle(4).await;
    assert_eq!(asked.copies().await, "agency true, waits 0");
}

#[sqlx::test(migrations = false)]
async fn a_request_and_the_end_of_the_hold_wait_for_each_other(pool: PgPool) {
    let before = Before {
        is_held: true,
        block: Some("profession"),
        ..Before::default()
    };
    let left = Left::begin(pool.clone(), before).await;
    let Asked { router, of_ana, .. } = &left.asked;
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
        .bind(left.contact)
        .execute(&mut *held)
        .await
        .unwrap();
    let whole = fields(None);
    let opened = erasure_requests::ask_to_erase(router, of_ana, left.contact, &whole);
    let released = async {
        wait_for_locks(&pool, 1).await;
        left.release().await
    };
    let unlock = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let ((opened, asked), (released, answer), ()) = tokio::join!(opened, released, unlock);
    assert_eq!(opened, 201, "{asked}");
    assert_eq!(released, 204, "{answer}");
    let passed_on = "SELECT string_agg(concat_ws(' ', coalesce(r.block, 'whole'), o.departed_at IS NOT NULL, \
                     r.answer_at_most IS NOT NULL), ', ' ORDER BY r.block) \
                     FROM customers.departure_requests r JOIN customers.erasure_requests o ON o.id = r.erasure_request_id";
    assert_eq!(text(&pool, passed_on).await, "profession t t, whole t t");
}
