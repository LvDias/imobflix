mod before_terms;
mod by_the_broker;
mod by_whatsapp;
mod lost_files;
mod lost_property_files;
mod on_leaving;
mod originals;
mod owned_properties;
mod plain_restore;
mod property_arrivals;
mod property_copies;
mod property_originals;
mod property_originals_restored;
mod referrals;
mod rental_holds;
mod rentals;
mod restored_customers;
mod routines;

use std::time::Duration;

use async_trait::async_trait;
use shared_kernel::Storage;
use tokio::sync::Notify;

use super::*;

const ALERTS: &str = "operacao@imobflix.example";
const CPFS: [&str; 2] = ["52998224725", "11144477735"];

/// Stops before each file of a package is written, until told to go on.
#[derive(Default)]
struct PausingStorage {
    files: InMemoryStorage,
    is_copying: Notify,
    go_on: Notify,
}

#[async_trait]
impl Storage for PausingStorage {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        if key.starts_with("departure-") {
            self.is_copying.notify_one();
            self.go_on.notified().await;
        }
        self.files.put(workspace_id, key, bytes, content_type).await
    }

    async fn read(&self, workspace_id: Uuid, key: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        self.files.read(workspace_id, key).await
    }

    async fn presigned_get(
        &self,
        workspace_id: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError> {
        self.files
            .presigned_get(workspace_id, key, expires_in)
            .await
    }

    async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.files.delete(workspace_id, key).await
    }

    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        self.files.list(workspace_id, folder).await
    }
}

/// Who left the agency, each with one customer found by the number at the same place of `CPFS`.
struct Asked {
    pool: PgPool,
    app: PgPool,
    router: Router,
    context: CustomersContext,
    emails: Arc<InMemoryEmailGateway>,
    of_ana: String,
    people: [Person; 3],
}

impl Asked {
    async fn begin(pool: PgPool, how_many: usize) -> Self {
        let app = app_role_pool(&pool).await;
        let router = router(app.clone());
        let (workspace_id, people) = agency(&pool).await;
        let of_ana = people[0].sign_in(&router).await;
        for (person, number) in people[1..].iter().zip(CPFS).take(how_many) {
            let session = person.sign_in(&router).await;
            let contact = register(&router, &session, "Cliente Inventada", Some("me")).await;
            let uri = format!("/api/contacts/{contact}");
            let change = json!({ "document": { "type": "cpf", "value": number } });
            let change = with_version(&router, &session, &uri, change).await;
            let (status, answer) = call(&router, &session, "PATCH", &uri, change).await;
            assert_eq!(status, 200, "{answer}");
            let sale = closing_questions::sale_of(&router, &session, contact).await;
            // Closed more than 5 years ago, and reopened: it keeps nothing any more.
            sqlx::query(
                "INSERT INTO customers.activities (id, workspace_id, deal_id, kind, amount_cents, occurred_at, \
                 created_at, updated_at) VALUES (gen_random_uuid(), $1, $2, 'deal_closed', 1, '2019-01-10', now(), now())",
            )
            .bind(workspace_id)
            .bind(sale)
            .execute(&pool)
            .await
            .unwrap();
            let mine = preview(&router, &session, "").await;
            let member_id = member_of(&pool, person).await;
            leave(&app, workspace_id, person, member_id, version(&mine))
                .await
                .unwrap();
        }
        let emails = Arc::new(InMemoryEmailGateway::default());
        let auth = auth_context(app.clone(), emails.clone(), Arc::default());
        Self {
            context: customers_context(&app, &auth),
            pool,
            app,
            router,
            emails,
            of_ana,
            people,
        }
    }

    /// The CPFs of these tests may be phones too, so they need the name.
    async fn search(&self, session: &str, number: &str) -> (u16, Value) {
        let name = Some("Cliente Inventada");
        self.search_named(session, number, name).await
    }

    async fn search_named(&self, session: &str, number: &str, name: Option<&str>) -> (u16, Value) {
        let body = json!({ "number": number, "name": name });
        let uri = "/api/member-departures/search";
        call(&self.router, session, "POST", uri, body).await
    }

    /// Where the request about the only customer with this number is recorded.
    async fn found(&self, number: &str) -> String {
        let (status, answer) = self.search(&self.of_ana, number).await;
        assert_eq!(status, 200, "{answer}");
        let [found] = &answer["data"].as_array().unwrap()[..] else {
            panic!("{answer}");
        };
        let [departure, contact] =
            ["departure_id", "contact_id"].map(|key| found[key].as_str().unwrap());
        format!("/api/member-departures/{departure}/customers/{contact}/requests")
    }

    /// The body with what the page said that leaves of the properties.
    async fn with_shown(&self, contact: &str, mut body: Value) -> Value {
        let shown = erasure_requests::shown_to_go(&self.router, &self.of_ana, contact).await;
        for (list, ids) in shown {
            if body.get(list).is_none() {
                body[list] = json!(ids);
            }
        }
        body
    }

    async fn ask_to_erase(&self, number: &str) {
        let uri = self.found(number).await;
        let contact = uri.split('/').nth(5).unwrap();
        let body = json!({ "kind": "erasure", "current_password": PASSWORD });
        let body = self.with_shown(contact, body).await;
        let (status, answer) = call(&self.router, &self.of_ana, "POST", &uri, body).await;
        assert_eq!((status, answer), (204, Value::Null));
    }

    async fn copy(&self) {
        let copies = customers::departure_copies(&self.context);
        copies.handle(clock::now()).await.unwrap();
    }

    async fn arrive(&self) {
        let arrivals = customers::departure_arrivals(&self.context);
        arrivals.handle(clock::now()).await.unwrap();
    }

    async fn settle(&self, days: i64) {
        let mailer = EmailWaitingMailer {
            pool: self.app.clone(),
            email_gateway: self.emails.clone(),
            web_url: "https://imobflix.example".into(),
            alert_email: Some(ALERTS.into()),
        };
        let requests = customers::departure_requests(&self.context, Arc::new(mailer));
        let now = clock::now() + time::Duration::days(days);
        requests.handle(now).await.unwrap();
    }

    async fn open_account(&self, person: &Person) {
        let own_id = Uuid::now_v7();
        for sql in [
            "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
             SELECT $1, 'Conta Inventada', 'individual', 'cpf', '39053344705', now(), now() WHERE $2::uuid IS NOT NULL",
            "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
             VALUES (gen_random_uuid(), $1, $2, 'owner', 'individual', now(), now())",
        ] {
            let run = sqlx::query(sql).bind(own_id).bind(person.user_id);
            run.execute(&self.pool).await.unwrap();
        }
    }

    async fn departure_of(&self, person: &Person) -> String {
        let id: Uuid = sqlx::query_scalar("SELECT id FROM customers.departures WHERE user_id = $1")
            .bind(person.user_id)
            .fetch_one(&self.pool)
            .await
            .unwrap();
        format!("/api/departures/{id}/requests")
    }

    /// The only request the person reads.
    async fn read(&self, person: &Person) -> Value {
        let session = person.sign_in(&self.router).await;
        let uri = self.departure_of(person).await;
        let (status, answer) = get_as(&self.router, &session, &uri).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(answer["data"].as_array().unwrap().len(), 1, "{answer}");
        answer["data"][0].clone()
    }

    async fn answer(&self, person: &Person, body: Value) -> (u16, Value) {
        let id = self.read(person).await["id"].as_str().unwrap().to_owned();
        let session = person.sign_in(&self.router).await;
        let uri = format!("{}/{id}/answer", self.departure_of(person).await);
        call(&self.router, &session, "POST", &uri, body).await
    }

    /// Whether the agency lost its copy, and whether something still waits for the broker.
    async fn copies(&self) -> String {
        text(
            &self.pool,
            "SELECT format('agency %s, waits %s', \
             (SELECT string_agg((anonymized_at IS NULL)::text, ' ' ORDER BY id) FROM customers.contacts \
              WHERE id IN (SELECT contact_id FROM customers.departure_contacts)), \
             (SELECT count(*) FROM customers.departure_packages WHERE content IS NOT NULL))",
        )
        .await
    }
}

#[sqlx::test(migrations = false)]
async fn the_agency_reads_the_same_of_who_arrived_and_of_who_waits(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    let [_, bia, caio] = &asked.people;
    asked.copy().await;
    asked.open_account(bia).await;
    asked.arrive().await;
    assert_eq!(asked.copies().await, "agency true true, waits 1");

    let mut told = Vec::new();
    for number in CPFS {
        sqlx::query("DELETE FROM kernel.outbox")
            .execute(&asked.pool)
            .await
            .unwrap();
        let (_, first) = asked.search(&asked.of_ana, number).await;
        asked.ask_to_erase(number).await;
        let (_, later) = asked.search(&asked.of_ana, number).await;
        assert_eq!(later, json!({ "data": [] }));
        let recorded: Vec<Value> =
            sqlx::query_scalar("SELECT payload FROM kernel.outbox ORDER BY occurred_at, id")
                .fetch_all(&asked.pool)
                .await
                .unwrap();
        // Without the ids and the times, all the rest has to be equal.
        let shape = |value: &Value| {
            let text = value.to_string();
            let words = text.split('"').map(|word| match Uuid::parse_str(word) {
                Ok(_) => "id",
                Err(_) if word.starts_with("20") => "time",
                Err(_) => word,
            });
            words.collect::<Vec<_>>().join("\"")
        };
        let recorded: Vec<String> = recorded.iter().map(shape).collect();
        assert_eq!(
            recorded.len(),
            5,
            "three searches, the request and the copy"
        );
        assert!(!recorded.join(" ").contains(number), "{recorded:?}");
        told.push((shape(&first), recorded));
    }
    assert_eq!(told[0], told[1]);
    assert_eq!(asked.copies().await, "agency false false, waits 1");

    let arrived = asked.read(bia).await;
    assert_eq!(arrived["has_arrived"], true);
    assert_eq!(arrived["answer_until"], Value::Null);
    assert_eq!(arrived["customer_name"], "Cliente I.");
    let there = format!(
        "/api/contacts/{}",
        arrived["arrived_contact_id"].as_str().unwrap()
    );
    let of_bia = bia.sign_in(&asked.router).await;
    let (status, there) = get_as(&asked.router, &of_bia, &there).await;
    assert_eq!(status, StatusCode::OK, "{there}");
    let waits = asked.read(caio).await;
    assert_eq!(waits["has_arrived"], false);
    assert_ne!(waits["answer_until"], Value::Null);

    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(bia, done.clone()).await;
    assert_eq!(status, 409, "{answer}");
    asked.settle(0).await;
    asked.settle(11).await;
    assert_eq!(asked.read(bia).await["answer"], Value::Null);
    assert_eq!(asked.read(caio).await["answer"], "expired");
    assert_eq!(asked.copies().await, "agency false false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn an_erasure_waits_for_the_copy_and_applies_on_the_eleventh_day(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    let uri = asked.found(CPFS[0]).await;
    asked.ask_to_erase(CPFS[0]).await;
    let (_, found) = asked.search(&asked.of_ana, CPFS[0]).await;
    assert_eq!(found, json!({ "data": [] }), "at once, before the copy");
    let again = json!({ "kind": "erasure", "current_password": PASSWORD });
    let (status, _) = call(&asked.router, &asked.of_ana, "POST", &uri, again).await;
    assert_eq!(status, 404);
    asked.settle(0).await;
    assert_eq!(asked.copies().await, "agency true, waits 0");

    asked.copy().await;
    asked.settle(10).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.read(bia).await["answer"], Value::Null);
    let sent = asked.emails.sent();
    assert_eq!(sent.len(), 1, "told once");
    assert_eq!(sent[0].to, bia.email);
    let told = &sent[0].text;
    assert!(told.contains("Responda até o fim do dia"), "{told}");
    assert!(told.contains("Sem resposta até lá"), "{told}");
    assert!(
        told.contains("Responder a este e-mail não vale como resposta ao pedido."),
        "{told}"
    );
    assert!(sent[0].subject.starts_with("Responda até "));
    assert!(!told.contains("Cliente"), "{told}");
    assert!(told.contains("nunca pede sua senha"), "{told}");

    asked.settle(11).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
    let read = asked.read(bia).await;
    assert_eq!(read["answer"], "expired");
    assert_eq!(read["customer_name"], Value::Null);
    asked.open_account(bia).await;
    asked.arrive().await;
    let arrived = "SELECT count(*)::text FROM customers.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "0");
    let told = "SELECT count(*)::text FROM kernel.outbox WHERE payload::text LIKE '%expired%'";
    assert_eq!(text(&asked.pool, told).await, "0", "the agency is not told");
}

#[sqlx::test(migrations = false)]
async fn a_closed_deal_keeps_only_the_copy_of_the_agency(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    sqlx::query("UPDATE customers.activities SET occurred_at = now() WHERE kind = 'deal_closed'")
        .execute(&asked.pool)
        .await
        .unwrap();
    asked.copy().await;
    asked.ask_to_erase(CPFS[0]).await;
    let (_, found) = asked.search(&asked.of_ana, CPFS[0]).await;
    assert_eq!(found, json!({ "data": [] }));
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.settle(0).await;
    asked.settle(11).await;
    assert_eq!(asked.copies().await, "agency true, waits 0");
    asked.settle(366 * 6).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn who_left_answers_once_and_a_contest_keeps_what_waits(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    let [_, bia, caio] = &asked.people;
    asked.copy().await;
    for number in CPFS {
        asked.ask_to_erase(number).await;
    }
    for (body, field) in [
        (json!({ "answer": "contested" }), "reason"),
        (json!({ "answer": "contested", "reason": " " }), "reason"),
        (
            json!({ "answer": "done", "current_password": "errada" }),
            "current_password",
        ),
    ] {
        let (status, answer) = asked.answer(bia, body).await;
        assert_eq!(status, 422, "{answer}");
        assert!(answer.to_string().contains(field), "{answer}");
    }
    let contest = json!({ "answer": "contested", "reason": "Ainda atendo" });
    let (status, answer) = asked.answer(bia, contest.clone()).await;
    assert_eq!(status, 200, "{answer}");
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(bia, done.clone()).await;
    assert_eq!(status, 409, "{answer}");
    assert_eq!(asked.read(bia).await["contest_reason"], "Ainda atendo");
    asked.settle(0).await;
    asked.settle(11).await;
    let kept = "SELECT string_agg(e.user_id::text, ' ') FROM customers.departure_packages p \
                JOIN customers.departures e ON e.id = p.departure_id WHERE p.content IS NOT NULL";
    assert_eq!(text(&asked.pool, kept).await, bia.user_id.to_string());

    sqlx::query(
        "UPDATE customers.departure_requests SET answer = NULL, answered_at = NULL, contest_reason = NULL, \
         customer_name = other.customer_name, answer_until = current_date - 2, told_at = now() - interval '10 days' \
         FROM (SELECT '\\x01'::bytea AS customer_name) other WHERE answer = 'contested'",
    )
    .execute(&asked.pool)
    .await
    .unwrap();
    let request: String = text(
        &asked.pool,
        "SELECT id::text FROM customers.departure_requests WHERE answer IS NULL",
    )
    .await;
    let uri = format!("{}/{request}/answer", asked.departure_of(bia).await);
    let [of_bia, of_caio] = [
        bia.sign_in(&asked.router).await,
        caio.sign_in(&asked.router).await,
    ];
    let (status, answer) = call(&asked.router, &of_bia, "POST", &uri, contest).await;
    assert_eq!(status, 409, "late: {answer}");
    let (status, _) = call(&asked.router, &of_caio, "POST", &uri, done.clone()).await;
    assert_eq!(status, 404, "of somebody else");
    let (status, answer) = call(&asked.router, &of_bia, "POST", &uri, done).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(asked.copies().await, "agency false false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn a_correction_is_told_without_a_term_and_changes_nothing(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let [ana, bia, caio] = &asked.people;
    let of_caio = caio.sign_in(&asked.router).await;
    assert_eq!(asked.search(&of_caio, CPFS[0]).await.0, 403);
    assert_eq!(asked.search(&asked.of_ana, "4725").await.0, 422);
    let uri = asked.found(CPFS[0]).await;
    for (session, body, expected) in [
        (&of_caio, json!({ "kind": "correction", "note": "x" }), 403),
        (&asked.of_ana, json!({ "kind": "correction" }), 422),
        (
            &asked.of_ana,
            json!({ "kind": "erasure", "current_password": "errada" }),
            422,
        ),
        (
            &asked.of_ana,
            json!({ "kind": "erasure", "note": "x", "current_password": PASSWORD }),
            422,
        ),
        (
            &asked.of_ana,
            json!({ "kind": "correction", "note": "O telefone" }),
            204,
        ),
        (
            &asked.of_ana,
            json!({ "kind": "correction", "note": "O e-mail" }),
            204,
        ),
        (
            &asked.of_ana,
            json!({ "kind": "correction", "note": "O telefone" }),
            204,
        ),
    ] {
        let (status, answer) = call(&asked.router, session, "POST", &uri, body).await;
        assert_eq!(status, expected, "{answer}");
    }
    assert_eq!(asked.found(CPFS[0]).await, uri, "still found");
    let theirs = asked.departure_of(bia).await;
    let of_bia = bia.sign_in(&asked.router).await;
    let (_, read) = get_as(&asked.router, &of_bia, &theirs).await;
    let words = |read: &Value| -> Vec<String> {
        let rows = read["data"].as_array().unwrap().iter();
        rows.map(|row| row["note"].as_str().unwrap_or("-").to_owned())
            .collect()
    };
    assert_eq!(words(&read), ["O e-mail", "O telefone"]);
    // The agency reads the audit: the same id again would tell that the first has no answer yet.
    let ids = "SELECT count(DISTINCT substring(payload::text from \
               'customer_request_id.*?([0-9a-f]{8}-[0-9a-f-]{27})'))::text FROM kernel.outbox";
    assert_eq!(text(&asked.pool, ids).await, "3");
    assert_eq!(read["data"][0]["answer_until"], Value::Null);
    let of_ana = ana.sign_in(&asked.router).await;
    let (status, _) = get_as(&asked.router, &of_ana, &theirs).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    asked.copy().await;
    asked.settle(11).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    let sent = asked.emails.sent();
    assert!(!sent[0].text.contains("Responda até"), "{}", sent[0].text);
    assert!(!sent[0].text.contains("apagados"), "{}", sent[0].text);
    assert_eq!(sent[0].subject, "Pedido de um cliente que você trouxe");
    assert_eq!(sent.len(), 1, "one tells both");

    // Asked after the page was read: the answer ends only the one it was about.
    let later = json!({ "kind": "correction", "note": "O endereço" });
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, later).await;
    assert_eq!(status, 204, "{answer}");
    asked.settle(11).await;
    assert_eq!(asked.emails.sent().len(), 1, "at most one a day");
    asked.settle(12).await;
    assert_eq!(asked.emails.sent().len(), 2);
    let one = read["data"][1]["id"].as_str().unwrap();
    let answers = format!("{theirs}/{one}/answer");
    let contest = json!({ "answer": "contested", "reason": "Não" });
    let (status, _) = call(&asked.router, &of_bia, "POST", &answers, contest).await;
    assert_eq!(status, 422);
    let done = json!({ "answer": "done" });
    let (status, answer) = call(&asked.router, &of_bia, "POST", &answers, done).await;
    assert_eq!(status, 200, "{answer}");
    let (_, read) = get_as(&asked.router, &of_bia, &theirs).await;
    assert_eq!(words(&read), ["O endereço", "O e-mail", "-"]);
    assert_eq!(read["data"][2]["answer"], "done");
    assert_eq!(asked.copies().await, "agency true, waits 1");
}

#[sqlx::test(migrations = false)]
async fn corrections_at_the_same_moment_are_both_kept_and_equal_ones_once(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let uri = asked.found(CPFS[0]).await;
    let ask = |note: &str| {
        let body = json!({ "kind": "correction", "note": note });
        call(&asked.router, &asked.of_ana, "POST", &uri, body)
    };
    for (one, other) in [("O telefone", "O e-mail"), ("O nome", "O nome")] {
        let (one, other) = one_behind_the_other(&asked.pool, ask(one), ask(other)).await;
        assert_eq!((one.0, other.0), (204, 204));
    }
    let notes = "SELECT string_agg(note, ', ' ORDER BY note) FROM customers.departure_requests";
    assert_eq!(
        text(&asked.pool, notes).await,
        "O e-mail, O nome, O telefone"
    );
}

#[sqlx::test(migrations = false)]
async fn who_was_already_erased_in_the_other_account_is_answered_as_done(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.copy().await;
    asked.open_account(bia).await;
    asked.arrive().await;
    let there: Uuid = sqlx::query_scalar("SELECT contact_id FROM customers.arrivals")
        .fetch_one(&asked.pool)
        .await
        .unwrap();
    let of_bia = bia.sign_in(&asked.router).await;
    let anonymize = format!("/api/contacts/{there}/anonymize");
    let name = json!({ "name": "Cliente Inventada" });
    let (status, answer) = call(&asked.router, &of_bia, "POST", &anonymize, name).await;
    assert_eq!(status, 204, "{answer}");

    asked.ask_to_erase(CPFS[0]).await;
    let done = json!({ "answer": "done", "current_password": PASSWORD, "saw_arrival": true });
    let (status, answer) = asked.answer(bia, done).await;
    assert_eq!(status, 200, "{answer}");
    let read = asked.read(bia).await;
    assert_eq!(
        (&read["answer"], &read["customer_name"]),
        (&json!("done"), &Value::Null)
    );
    let told = "SELECT count(*)::text FROM kernel.outbox WHERE payload::text LIKE '%\"done\"%'";
    assert_eq!(
        text(&asked.pool, told).await,
        "0",
        "the agency reads the audit"
    );
}

#[sqlx::test(migrations = false)]
async fn an_arrival_and_the_end_of_a_request_wait_for_each_other(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    let [_, bia, caio] = &asked.people;
    asked.copy().await;
    for number in CPFS {
        asked.ask_to_erase(number).await;
    }
    asked.settle(0).await;
    asked.open_account(bia).await;
    one_behind_the_other(&asked.pool, asked.arrive(), asked.settle(11)).await;
    let arrived = asked.read(bia).await;
    assert_eq!(arrived["has_arrived"], true);
    assert_eq!(
        (&arrived["answer"], &arrived["answer_until"]),
        (&Value::Null, &Value::Null)
    );
    let name =
        "SELECT c.name FROM customers.arrivals a JOIN customers.contacts c ON c.id = a.contact_id";
    assert_eq!(text(&asked.pool, name).await, "Cliente Inventada");
    assert_eq!(asked.read(caio).await["answer"], "expired");
}

#[sqlx::test(migrations = false)]
async fn the_term_waits_for_the_email_until_the_fifteenth_day(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    asked.ask_to_erase(CPFS[0]).await;
    let unreachable = "UPDATE auth.users SET deleted_at = now() WHERE id = $1";
    sqlx::query(unreachable)
        .bind(asked.people[1].user_id)
        .execute(&asked.pool)
        .await
        .unwrap();
    asked.settle(2).await;
    assert!(asked.emails.sent().is_empty());
    asked.settle(4).await;
    let sent = asked.emails.sent();
    let [alert] = &sent[..] else {
        panic!("{} e-mails", sent.len());
    };
    assert_eq!(alert.to, ALERTS);
    let day = clock::business_date(clock::now() + time::Duration::days(4)).to_julian_day();
    let of_another = Uuid::from_u128(day.unsigned_abs().into());
    assert_ne!(alert.id, of_another, "another alert may use only the day");
    asked.settle(15).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    asked.settle(16).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn who_was_told_late_has_three_days_and_the_last_one_counts(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.copy().await;
    asked.ask_to_erase(CPFS[0]).await;
    asked.settle(9).await;
    let last_day = clock::business_date(clock::now()) + time::Duration::days(12);
    let shown = asked.read(bia).await["answer_until"].clone();
    assert_eq!(shown, last_day.to_string());
    let [year, month, day] = shown
        .as_str()
        .unwrap()
        .split('-')
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let told = &asked.emails.sent()[0].text;
    assert!(told.contains(&format!("{day}/{month}/{year}")), "{told}");
    asked.settle(12).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");

    sqlx::query("UPDATE customers.departure_requests SET answer_until = $1, told_at = now() - interval '10 days'")
        .bind(clock::business_date(clock::now()))
        .execute(&asked.pool)
        .await
        .unwrap();
    let contest = json!({ "answer": "contested", "reason": "Ainda atendo" });
    let (status, answer) = asked.answer(bia, contest).await;
    assert_eq!(status, 200, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn who_arrived_is_contested_or_erased_there_and_the_request_ends(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.copy().await;
    let uri = asked.found(CPFS[0]).await;
    let correction = json!({ "kind": "correction", "note": "O telefone" });
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, correction).await;
    assert_eq!(status, 204, "{answer}");
    asked.ask_to_erase(CPFS[0]).await;
    sqlx::query("UPDATE customers.departure_requests SET created_at = now() - interval '1 day' WHERE kind = 'erasure'")
        .execute(&asked.pool)
        .await
        .unwrap();
    let list = asked.departure_of(bia).await;
    let of_bia = bia.sign_in(&asked.router).await;
    let (_, listed) = get_as(&asked.router, &of_bia, &list).await;
    let erasure = &listed["data"][0];
    assert_eq!(erasure["kind"], "erasure", "the one with a term first");

    asked.open_account(bia).await;
    asked.arrive().await;
    let of_bia = bia.sign_in(&asked.router).await;
    let answers = format!("{list}/{}/answer", erasure["id"].as_str().unwrap());
    let contest = json!({ "answer": "contested", "reason": "Ainda atendo" });
    let (status, answer) = call(&asked.router, &of_bia, "POST", &answers, contest).await;
    assert_eq!(status, 200, "{answer}");

    let there: Uuid = sqlx::query_scalar("SELECT contact_id FROM customers.arrivals")
        .fetch_one(&asked.pool)
        .await
        .unwrap();
    let anonymize = format!("/api/contacts/{there}/anonymize");
    let name = json!({ "name": "Cliente Inventada" });
    let (status, answer) = call(&asked.router, &of_bia, "POST", &anonymize, name).await;
    assert_eq!(status, 204, "{answer}");
    let ended = "SELECT string_agg(concat_ws(' ', kind, answer, num_nonnulls(customer_name, note, contest_reason)), \
                 ', ' ORDER BY kind) FROM customers.departure_requests";
    assert_eq!(
        text(&asked.pool, ended).await,
        "correction done 0, erasure contested 0"
    );
}

#[sqlx::test(migrations = false)]
async fn who_is_arriving_is_not_erased_by_an_answer(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.copy().await;
    asked.ask_to_erase(CPFS[0]).await;
    asked.open_account(bia).await;
    let id = asked.read(bia).await["id"].as_str().unwrap().to_owned();
    let uri = format!("{}/{id}/answer", asked.departure_of(bia).await);
    let of_bia = bia.sign_in(&asked.router).await;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let erase = call(&asked.router, &of_bia, "POST", &uri, done);
    let (_, (status, answer)) = one_behind_the_other(&asked.pool, asked.arrive(), erase).await;
    assert_eq!(status, 409, "{answer}");
    let name =
        "SELECT c.name FROM customers.arrivals a JOIN customers.contacts c ON c.id = a.contact_id";
    assert_eq!(text(&asked.pool, name).await, "Cliente Inventada");
}

#[sqlx::test(migrations = false)]
async fn who_is_being_erased_by_an_answer_does_not_arrive(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.copy().await;
    asked.ask_to_erase(CPFS[0]).await;
    asked.open_account(bia).await;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let erase = asked.answer(bia, done);
    // The answer records no event: what it writes last is the request.
    let requests = "customers.departure_requests";
    let ((status, answer), ()) =
        one_behind_the_other_at(&asked.pool, requests, erase, asked.arrive()).await;
    assert_eq!(status, 200, "{answer}");
    let read = asked.read(bia).await;
    assert_eq!(
        (&read["answer"], &read["has_arrived"]),
        (&json!("done"), &json!(false))
    );
    let arrived = "SELECT count(*)::text FROM customers.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "0");
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn who_was_erased_before_the_copy_is_not_copied_and_never_arrives(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.ask_to_erase(CPFS[0]).await;
    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(bia, done).await;
    assert_eq!(status, 200, "{answer}");
    asked.copy().await;
    asked.open_account(bia).await;
    asked.arrive().await;
    let copied = "SELECT format('%s %s %s', (SELECT count(*) FROM customers.departure_packages WHERE content IS NOT NULL), \
                  (SELECT count(*) FROM customers.departure_package_fields), (SELECT count(*) FROM customers.arrivals))";
    assert_eq!(text(&asked.pool, copied).await, "0 0 0");
}

#[sqlx::test(migrations = false)]
async fn an_arrival_behind_the_end_of_a_request_finds_nobody_to_bring(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    // Before the copy, so the routine still takes the copy of the agency, and records it.
    asked.ask_to_erase(CPFS[0]).await;
    asked.settle(0).await;
    asked.copy().await;
    asked.open_account(bia).await;
    one_behind_the_other(&asked.pool, asked.settle(11), asked.arrive()).await;
    let read = asked.read(bia).await;
    assert_eq!(read["answer"], "expired");
    assert_eq!(read["has_arrived"], false);
    let arrived = "SELECT count(*)::text FROM customers.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "0");
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

/// Bia did not answer, and Caio already erased it.
#[sqlx::test(migrations = false)]
async fn a_request_during_the_copy_of_the_files_leaves_no_half_package(pool: PgPool) {
    let mut asked = Asked::begin(pool, 2).await;
    let storage = Arc::new(PausingStorage::default());
    asked.context.storage = storage.clone();
    let left: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
        "SELECT l.workspace_id, l.departure_id, l.contact_id FROM customers.departure_contacts l \
         JOIN customers.departures e ON e.id = l.departure_id ORDER BY l.left_at",
    )
    .fetch_all(&asked.pool)
    .await
    .unwrap();
    let [(agency, of_bia, _), (_, of_caio, _)] = left[..] else {
        panic!("{left:?}");
    };
    for (workspace_id, departure_id, contact_id) in &left {
        let document_id = Uuid::now_v7();
        let key = format!("contact-documents/{document_id}.pdf");
        for sql in [
            "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, storage_key, \
             content_type, size_bytes, created_at, updated_at) \
             SELECT $1, $2, $4, 'identity', 'rg.pdf', $5, 'application/pdf', 2, now(), now() WHERE $3 <> $1",
            "INSERT INTO customers.departure_files (workspace_id, departure_id, contact_id, document_id) \
             SELECT $2, $3, $4, $1 WHERE $5 <> ''",
        ] {
            let run = sqlx::query(sql).bind(document_id).bind(workspace_id);
            let run = run.bind(departure_id).bind(contact_id).bind(&key);
            run.execute(&asked.pool).await.unwrap();
        }
        let kept = storage.put(*workspace_id, &key, b"rg".to_vec(), "application/pdf");
        kept.await.unwrap();
    }
    let files = async || {
        let mut counts = Vec::new();
        for (owner, folder) in [
            (agency, "contact-documents"),
            (of_bia, "departure-packages"),
            (of_caio, "departure-packages"),
        ] {
            counts.push(storage.list(owner, folder).await.unwrap().len());
        }
        counts
    };
    let clean_up = async |days: i64| {
        let leftovers = customers::departure_leftovers(&asked.context);
        let now = clock::now() + time::Duration::days(days);
        leftovers.handle(now).await.unwrap();
    };

    let ask = async {
        storage.is_copying.notified().await;
        asked.ask_to_erase(CPFS[0]).await;
        storage.go_on.notify_one();
        storage.is_copying.notified().await;
        asked.ask_to_erase(CPFS[1]).await;
        let done = json!({ "answer": "done", "current_password": PASSWORD });
        let (status, answer) = asked.answer(&asked.people[2], done).await;
        assert_eq!(status, 200, "{answer}");
        storage.go_on.notify_one();
    };
    let both = async { tokio::join!(asked.copy(), ask) };
    tokio::time::timeout(Duration::from_secs(30), both)
        .await
        .expect("each customer has a file to copy");
    assert_eq!(asked.copies().await, "agency true true, waits 1");
    assert_eq!(files().await, [2, 1, 1]);
    let packaged = "SELECT string_agg(p.departure_id::text, ' ') FROM customers.departure_package_files f \
                    JOIN customers.departure_packages p ON p.id = f.package_id WHERE f.storage_key IS NOT NULL";
    assert_eq!(text(&asked.pool, packaged).await, of_bia.to_string());

    asked.settle(0).await;
    assert_eq!(asked.copies().await, "agency false false, waits 1");
    clean_up(3).await;
    assert_eq!(
        files().await,
        [0, 1, 0],
        "only the one of Bia has a package"
    );

    asked.copy().await;
    asked.settle(11).await;
    clean_up(14).await;
    assert_eq!(asked.copies().await, "agency false false, waits 0");
    assert_eq!(files().await, [0, 0, 0]);
    assert_eq!(asked.read(&asked.people[1]).await["answer"], "expired");
    assert_eq!(asked.read(&asked.people[2]).await["answer"], "done");
}

#[sqlx::test(migrations = false)]
async fn another_agency_neither_finds_who_left_nor_records_a_request_about_them(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    let uri = asked.found(CPFS[0]).await;
    let whatsapp = "SELECT whatsapp FROM customers.contacts WHERE transferred_at IS NOT NULL";
    let whatsapp = text(&asked.pool, whatsapp).await;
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
    let audited = "SELECT count(*)::text FROM kernel.outbox WHERE workspace_id IN \
                   (SELECT workspace_id FROM customers.departures)";
    let state = async || {
        let requests = "SELECT count(*)::text FROM customers.departure_requests";
        [
            text(&asked.pool, requests).await,
            asked.copies().await,
            snapshot(&asked.pool).await,
            text(&asked.pool, audited).await,
        ]
    };
    let before = state().await;
    assert_eq!(before[0], "0");
    assert_ne!(
        before[3], "0",
        "the searches of the first agency are audited"
    );

    let nobody = asked.search(&of_dora, "39053344705").await;
    assert_eq!(nobody, (200, json!({ "data": [] })));
    for number in [CPFS[0], &whatsapp] {
        assert_eq!(asked.search(&of_dora, number).await, nobody, "{number}");
    }
    for body in [
        json!({ "kind": "correction", "note": "O telefone" }),
        json!({ "kind": "erasure", "current_password": PASSWORD }),
    ] {
        let (status, answer) = call(&asked.router, &of_dora, "POST", &uri, body).await;
        assert_eq!(status, 404, "{answer}");
    }
    assert_eq!(state().await, before);
    assert_eq!(
        asked.found(&whatsapp).await,
        uri,
        "the first still finds them"
    );
}
