use super::*;

const PASSED_ON: &str = "A contestação que você fez antes de sair não vale";

/// Bia left with one request to erase open about her only customer.
pub(super) struct Left {
    pub(super) asked: Asked,
    pub(super) contact: Uuid,
    pub(super) sale: Uuid,
    pub(super) request: Uuid,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Before {
    pub(super) is_held: bool,
    pub(super) is_contested: bool,
    pub(super) block: Option<&'static str>,
    /// The request is only about the first of two files.
    pub(super) is_about_a_file: bool,
    /// Bia closed the deal after the request, and nobody answered whether it keeps the data.
    pub(super) is_closed: bool,
    /// Bia removed the customer after the request.
    pub(super) is_removed: bool,
    /// The person entered a rental after the request.
    pub(super) rental: Option<Rental>,
}

/// When it is in force or ended, against the term of the request.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Rental {
    InForceBefore,
    InForceAfter,
    EndedAfter,
}

pub(super) fn fields(block: Option<&'static str>) -> Vec<(&'static str, &'static [u8])> {
    let always: [(&str, &[u8]); 2] = [
        ("reason", b"A pessoa pediu"),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let mut fields = always.to_vec();
    fields.extend(block.map(|block| ("block", block.as_bytes())));
    fields
}

impl Left {
    pub(super) async fn begin(pool: PgPool, before: Before) -> Self {
        let app = app_role_pool(&pool).await;
        let router = router(app.clone());
        let (workspace_id, people) = agency(&pool).await;
        let [ana, bia, _] = &people;
        let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
        let contact = json!({
            "name": "Cliente Inventada", "whatsapp": "62987654321", "ownership": "me",
            "profession": "Inventada", "document": { "type": "cpf", "value": CPFS[0] }, "rg": "1234567",
            "zip_code": "74000000", "street": "Rua das Flores", "number": "10",
            "district": "Centro", "city": "Goiânia", "state": "GO",
        });
        let contact = create(&router, &of_bia, "/api/contacts", contact).await;
        let sale = closing_questions::sale_of(&router, &of_bia, contact).await;
        let mut fields = fields(before.block);
        let mut file = String::new();
        if before.is_about_a_file {
            for name in ["b.pdf", "a.pdf"] {
                let id = Uuid::now_v7();
                file = id.to_string();
                sqlx::query(
                    "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, sender_member_id, \
                     kind, file_name, storage_key, content_type, size_bytes, created_at, updated_at) \
                     VALUES ($1, $2, $3, $4, 'cpf', $5, $6, 'application/pdf', 1, now(), now())",
                )
                .bind(id)
                .bind(workspace_id)
                .bind(contact)
                .bind(member_of(&pool, bia).await)
                .bind(name)
                .bind(format!("contact-documents/{id}.pdf"))
                .execute(&pool)
                .await
                .unwrap();
            }
            fields.push(("document_id", file.as_bytes()));
        }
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
        if before.is_closed {
            closing_questions::close(&router, &of_bia, sale).await;
        }
        if before.is_removed {
            for sql in [
                "UPDATE customers.deals SET deleted_at = now()",
                "UPDATE customers.contacts SET deleted_at = now()",
            ] {
                sqlx::query(sql).execute(&pool).await.unwrap();
            }
        }
        if let Some(rental) = before.rental {
            erasure_requests::rental_of(&pool, workspace_id, contact).await;
            if rental == Rental::EndedAfter {
                erasure_requests::rental_ended(&pool, Some(4)).await;
            }
            if rental != Rental::InForceBefore {
                let late =
                    "UPDATE customers.erasure_requests SET contest_until = contest_until - 10";
                sqlx::query(late).execute(&pool).await.unwrap();
                erasure_requests::days_later(&app, 0).await;
            }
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

    pub(super) fn bia(&self) -> &Person {
        &self.asked.people[1]
    }

    /// The routine of the requests of the agency.
    pub(super) async fn agency_settles(&self, days: i64) {
        erasure_requests::days_later(&self.asked.app, days).await;
    }

    pub(super) async fn status(&self) -> String {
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

    async fn files(&self) -> String {
        let files = "SELECT format('agency %s, listed %s, waits %s', \
             (SELECT string_agg(file_name, ' ' ORDER BY file_name) FROM customers.contact_documents \
              WHERE deleted_at IS NULL), \
             (SELECT string_agg(d.file_name, ' ' ORDER BY d.file_name) FROM customers.departure_files l \
              JOIN customers.contact_documents d ON d.id = l.document_id), \
             (SELECT string_agg(d.file_name, ' ' ORDER BY d.file_name) FROM customers.departure_package_files f \
              JOIN customers.contact_documents d ON d.id = f.document_id))";
        text(&self.asked.pool, files).await
    }

    pub(super) async fn release(&self) -> (u16, Value) {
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

/// How many days the broker who left has from today in the request of the agency.
/// Whether the page of who left asks them, and how many days the agency still gives.
async fn asked_and_days(pool: PgPool, rental: Rental, is_held: bool) -> (Left, usize, i32) {
    let before = Before {
        is_held,
        rental: Some(rental),
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let days = "SELECT contest_until - (now() AT TIME ZONE 'America/Sao_Paulo')::date \
                FROM customers.erasure_requests WHERE status = 'open'";
    let days = sqlx::query_scalar(days).fetch_one(&left.asked.pool);
    let (days, pages) = (days.await.unwrap(), left.pages().await);
    (left, pages, days)
}

/// Its term is over, so there is nothing to answer while the hold lasts, and they answer when it ends.
async fn is_asked_only_when_the_hold_ends(pool: PgPool, rental: Rental) {
    let (left, pages, days) = asked_and_days(pool, rental, true).await;
    assert_eq!((pages, days < 0), (0, true), "{days}");
    let (status, answer) = left.release().await;
    assert_eq!(status, 204, "{answer}");
    let read = left.asked.read(left.bia()).await;
    assert_eq!(
        [&read["is_held"], &read["answer"]],
        [&json!(false), &Value::Null]
    );
}

#[sqlx::test(migrations = false)]
async fn a_request_that_a_rental_in_force_keeps_gets_no_new_term_when_held(pool: PgPool) {
    is_asked_only_when_the_hold_ends(pool, Rental::InForceAfter).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_that_a_rental_in_force_keeps_gets_no_new_term_when_gone(pool: PgPool) {
    let (_, pages, days) = asked_and_days(pool, Rental::InForceAfter, false).await;
    assert_eq!((pages, days < 0), (1, true), "{days}");
}

#[sqlx::test(migrations = false)]
async fn a_request_that_an_ended_rental_keeps_gets_no_new_term(pool: PgPool) {
    is_asked_only_when_the_hold_ends(pool, Rental::EndedAfter).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_still_in_its_term_gets_the_new_one_also_with_a_rental(pool: PgPool) {
    let (left, pages, days) = asked_and_days(pool, Rental::InForceBefore, true).await;
    assert_eq!((pages, days), (1, 10));
    assert_eq!(
        left.shown_to_the_agency().await["contest_until"],
        left.asked.read(left.bia()).await["answer_until"]
    );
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

/// Bia answers while the customer is held, and the hold ends before the routine of the agency runs.
async fn answered_before_the_hold_ends(
    pool: PgPool,
    block: Option<&'static str>,
    body: Value,
) -> Left {
    let before = Before {
        is_held: true,
        block,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let (status, answer) = left.asked.answer(left.bia(), body).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(left.status().await, "open");
    let (status, answer) = left.release().await;
    assert_eq!(status, 204, "{answer}");
    left.asked.copy().await;
    left
}

#[sqlx::test(migrations = false)]
async fn who_was_erased_while_held_does_not_go_when_the_hold_ends(pool: PgPool) {
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let left = answered_before_the_hold_ends(pool, None, done).await;
    let asked = &left.asked;
    assert_eq!(asked.copies().await, "agency true, waits 0");
    asked.open_account(left.bia()).await;
    asked.arrive().await;
    let arrived = "SELECT count(*)::text FROM customers.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "0");
    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
    assert_eq!(asked.read(left.bia()).await["answer"], "done");
}

/// The agency gives the request up after the answer and before the routine.
#[sqlx::test(migrations = false)]
async fn a_request_given_up_after_the_answer_erases_nothing(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(left.bia(), done).await;
    assert_eq!(status, 204, "{answer}");
    let uri = format!("/api/erasure-requests/{}/cancel", left.request);
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, Value::Null).await;
    assert_eq!(status, 204, "{answer}");
    let read = asked.read(left.bia()).await;
    assert_eq!(
        [&read["answer"], &read["was_applied"]],
        [&json!("cancelled"), &json!(false)]
    );
    let (status, answer) = left.release().await;
    assert_eq!(status, 204, "{answer}");
    asked.copy().await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
}

/// The written request of the person erases a held customer, whatever the broker contested.
#[sqlx::test(migrations = false)]
async fn who_left_reads_that_the_written_request_was_applied(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    let contest = json!({ "answer": "contested", "reason": "Ainda atendo" });
    let (status, answer) = asked.answer(left.bia(), contest).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(asked.read(left.bia()).await["was_applied"], false);
    sqlx::query(
        "UPDATE customers.erasure_requests SET attachment_key = 'erasure-requests/a.pdf', \
         attachment_sha256 = decode(repeat('07', 32), 'hex'), attached_at = now(), \
         attached_by_member_id = requested_by_member_id",
    )
    .execute(&asked.pool)
    .await
    .unwrap();
    left.agency_settles(11).await;
    assert_eq!(left.status().await, "applied");
    let read = asked.read(left.bia()).await;
    assert_eq!(
        [&read["answer"], &read["was_applied"]],
        [&json!("contested"), &json!(true)]
    );
}

#[sqlx::test(migrations = false)]
async fn an_item_erased_while_held_does_not_go_when_the_hold_ends(pool: PgPool) {
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let left = answered_before_the_hold_ends(pool, Some("profession"), done).await;
    assert_eq!(left.professions().await, "agency 1, listed 0, waits 0");
    assert_eq!(left.asked.copies().await, "agency true, waits 1");
    left.agency_settles(1).await;
    assert_eq!(left.professions().await, "agency 0, listed 0, waits 0");
}

#[sqlx::test(migrations = false)]
async fn a_contest_made_while_held_keeps_what_goes_when_the_hold_ends(pool: PgPool) {
    let contest = json!({ "answer": "contested", "reason": "Ainda atendo" });
    let left = answered_before_the_hold_ends(pool, None, contest).await;
    let asked = &left.asked;
    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    asked.settle(0).await;
    asked.settle(20).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.read(left.bia()).await["answer"], "contested");
}

async fn one_file_is_erased(pool: PgPool, is_copied_first: bool) {
    let before = Before {
        is_about_a_file: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    let read = asked.read(left.bia()).await;
    assert_eq!(
        [&read["document_kind"], &read["block"]],
        [&json!("cpf"), &Value::Null]
    );
    assert_eq!(
        left.files().await,
        "agency a.pdf b.pdf, listed a.pdf b.pdf, waits "
    );
    if is_copied_first {
        asked.copy().await;
        assert_eq!(
            left.files().await,
            "agency a.pdf b.pdf, listed a.pdf b.pdf, waits a.pdf b.pdf"
        );
    }
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(left.bia(), done).await;
    assert_eq!(status, 204, "{answer}");
    if !is_copied_first {
        asked.copy().await;
    }
    assert_eq!(
        left.files().await,
        "agency a.pdf b.pdf, listed b.pdf, waits b.pdf"
    );
    left.agency_settles(1).await;
    assert_eq!(
        left.files().await,
        "agency b.pdf, listed b.pdf, waits b.pdf"
    );
    asked.open_account(left.bia()).await;
    asked.arrive().await;
    let arrived = "SELECT count(*)::text FROM customers.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "1");
}

#[sqlx::test(migrations = false)]
async fn one_file_erased_before_the_copy_is_never_copied(pool: PgPool) {
    one_file_is_erased(pool, false).await;
}

#[sqlx::test(migrations = false)]
async fn one_file_erased_after_the_copy_leaves_the_package(pool: PgPool) {
    one_file_is_erased(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn the_agency_still_answers_about_a_closed_deal_of_who_left(pool: PgPool) {
    let before = Before {
        is_closed: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    asked.copy().await;
    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    let ids = closing_questions::unanswered(&left.shown_to_the_agency().await);
    assert_eq!(ids.len(), 1);
    let no = json!({ "keeps_data": false, "closing_ids": ids, "current_password": PASSWORD });
    let answered = closing_questions::answer(&asked.router, &asked.of_ana, left.request, no);
    let (status, answer) = answered.await;
    assert_eq!(status, 204, "{answer}");
    left.agency_settles(1).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

async fn ask_while_the_hold_ends(pool: PgPool, is_asked_first: bool) {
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
    let ask = async {
        wait_for_locks(&pool, i64::from(!is_asked_first)).await;
        erasure_requests::ask_to_erase(router, of_ana, left.contact, &whole).await
    };
    let release = async {
        wait_for_locks(&pool, i64::from(is_asked_first)).await;
        left.release().await
    };
    let unlock = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let ((asked, opened), (released, answer), ()) = tokio::join!(ask, release, unlock);
    assert_eq!(released, 204, "{answer}");
    let (status, expected) = if is_asked_first {
        (201, "profession t t, whole t t")
    } else {
        (404, "profession t t")
    };
    assert_eq!(asked, status, "{opened}");
    let passed_on = "SELECT string_agg(concat_ws(' ', coalesce(r.block, 'whole'), o.departed_at IS NOT NULL, \
                     r.answer_at_most IS NOT NULL), ', ' ORDER BY r.block) \
                     FROM customers.departure_requests r JOIN customers.erasure_requests o ON o.id = r.erasure_request_id";
    assert_eq!(text(&pool, passed_on).await, expected);
}

#[sqlx::test(migrations = false)]
async fn a_request_right_before_the_end_of_the_hold_is_passed_on(pool: PgPool) {
    ask_while_the_hold_ends(pool, true).await;
}

#[sqlx::test(migrations = false)]
async fn a_request_right_after_the_end_of_the_hold_finds_nobody(pool: PgPool) {
    ask_while_the_hold_ends(pool, false).await;
}

/// The customer arrives while the page is open: what it said about erasing is no longer true.
#[sqlx::test(migrations = false)]
async fn an_item_is_answered_only_with_what_the_page_shows_of_the_arrival(pool: PgPool) {
    let before = Before {
        block: Some("profession"),
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    asked.copy().await;
    asked.open_account(left.bia()).await;
    asked.arrive().await;
    let mut done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(left.bia(), done.clone()).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (409, &json!("conflict"))
    );
    let read = asked.read(left.bia()).await;
    assert_eq!(
        [&read["answer"], &read["has_arrived"]],
        [&Value::Null, &json!(true)]
    );
    done["saw_arrival"] = json!(true);
    let (status, answer) = asked.answer(left.bia(), done).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(asked.read(left.bia()).await["answer"], "done");
    let kept = "SELECT count(*)::text FROM customers.contacts c JOIN customers.arrivals a ON a.contact_id = c.id \
         WHERE c.profession IS NOT NULL";
    assert_eq!(text(&asked.pool, kept).await, "1", "only recorded");
}

/// What the list of the departures says that waits for this person.
async fn waits_for(asked: &Asked, person: &Person) -> (Value, Value) {
    let session = person.sign_in(&asked.router).await;
    let (status, listed) = get_as(&asked.router, &session, "/api/departures").await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let one = &listed["data"][0];
    (one["open_requests"].clone(), one["requests_until"].clone())
}

#[sqlx::test(migrations = false)]
async fn the_list_of_departures_counts_only_the_requests_without_an_answer(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    assert_eq!(waits_for(&asked, bia).await, (json!(0), Value::Null));
    let uri = asked.found(CPFS[0]).await;
    let correct = json!({ "kind": "correction", "note": "O telefone" });
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, correct).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(waits_for(&asked, bia).await, (json!(1), Value::Null));
    let done = asked.answer(bia, json!({ "answer": "done" })).await;
    assert_eq!(done.0, 204, "{}", done.1);
    asked.ask_to_erase(CPFS[0]).await;
    asked.settle(0).await;
    let session = bia.sign_in(&asked.router).await;
    let (_, page) = get_as(&asked.router, &session, &asked.departure_of(bia).await).await;
    let rows = page["data"].as_array().unwrap();
    let open = rows.iter().find(|row| row["answer"].is_null()).unwrap();
    assert!(open["answer_until"].is_string(), "{open}");
    let expected = (json!(1), open["answer_until"].clone());
    assert_eq!(waits_for(&asked, bia).await, expected);
    asked.settle(11).await;
    let expired =
        "SELECT count(*)::text FROM customers.departure_requests WHERE answer = 'expired'";
    assert_eq!(text(&asked.pool, expired).await, "1");
    assert_eq!(waits_for(&asked, bia).await, (json!(0), Value::Null));
}

#[sqlx::test(migrations = false)]
async fn the_list_of_departures_does_not_count_a_cancelled_request(pool: PgPool) {
    let before = Before {
        is_held: true,
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    assert_eq!(waits_for(asked, left.bia()).await.0, json!(1));
    let uri = format!("/api/erasure-requests/{}/cancel", left.request);
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, Value::Null).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(waits_for(asked, left.bia()).await, (json!(0), Value::Null));
}
