use super::on_leaving::{Before, Left};
use super::*;

const REASON: &str =
    "SELECT count(*)::text || coalesce(max(reason), ' none') FROM customers.departure_contests";

/// The folders of who left cannot be read.
pub struct UnreadableStorage(pub Arc<dyn Storage>);

#[async_trait]
impl Storage for UnreadableStorage {
    async fn put(
        &self,
        workspace_id: Uuid,
        key: &str,
        bytes: Vec<u8>,
        content_type: &str,
    ) -> Result<(), UseCaseError> {
        self.0.put(workspace_id, key, bytes, content_type).await
    }

    async fn read(&self, _: Uuid, _: &str) -> Result<Option<Vec<u8>>, UseCaseError> {
        Err(UseCaseError::ExternalService("storage".into()))
    }

    async fn presigned_get(
        &self,
        workspace_id: Uuid,
        key: &str,
        expires_in: Duration,
    ) -> Result<String, UseCaseError> {
        self.0.presigned_get(workspace_id, key, expires_in).await
    }

    async fn delete(&self, workspace_id: Uuid, key: &str) -> Result<(), UseCaseError> {
        self.0.delete(workspace_id, key).await
    }

    async fn list(&self, workspace_id: Uuid, folder: &str) -> Result<Vec<String>, UseCaseError> {
        self.0.list(workspace_id, folder).await
    }
}

impl Asked {
    /// The term of the copy of the agency, this many days after leaving.
    pub async fn originals(&self, days: i64) {
        self.originals_at(clock::now() + time::Duration::days(days))
            .await;
    }

    pub async fn originals_at(&self, now: time::OffsetDateTime) {
        let mailer = EmailWaitingMailer {
            pool: self.app.clone(),
            email_gateway: self.emails.clone(),
            web_url: "https://imobflix.example".into(),
            alert_email: Some(ALERTS.into()),
        };
        let originals = customers::departure_originals(&self.context, Arc::new(mailer));
        originals.handle(now).await.unwrap();
    }

    pub async fn run(&self, sql: &'static str) {
        let changed = sqlx::query(sql).execute(&self.pool).await.unwrap();
        assert_ne!(changed.rows_affected(), 0, "{sql}");
    }

    /// One document of each customer, before the copy.
    pub async fn give_files(&self) {
        let left: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT workspace_id, departure_id, contact_id FROM customers.departure_contacts",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap();
        for (workspace_id, departure_id, contact_id) in left {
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
                run.execute(&self.pool).await.unwrap();
            }
            let storage = &self.context.storage;
            let kept = storage.put(workspace_id, &key, b"rg".to_vec(), "application/pdf");
            kept.await.unwrap();
        }
    }

    /// In the folder of the agency.
    pub async fn files_of_the_agency(&self) -> usize {
        let agency = "SELECT workspace_id::text FROM customers.departures LIMIT 1";
        let agency = text(&self.pool, agency).await.parse().unwrap();
        let files = self.context.storage.list(agency, "contact-documents");
        files.await.unwrap().len()
    }

    /// Bia says that the only deal should have been held, and asks for a commission.
    async fn is_contested(&self, session: &str) -> (u16, Value) {
        let sale = text(&self.pool, "SELECT id::text FROM customers.deals").await;
        let page = self.departure_of(&self.people[1]).await;
        let uri = page.replace("/requests", &format!("/deals/{sale}/contest"));
        let contest =
            json!({ "reason": "Ana pediu para ficar", "commission": { "amount_cents": 700 } });
        call(&self.router, session, "POST", &uri, contest).await
    }

    async fn can_be_contested(&self) {
        self.run(
            "UPDATE customers.departure_settlements SET contestable_as = 'lost', contestable_on = now()::date",
        )
        .await;
    }
}

#[sqlx::test(migrations = false)]
async fn the_copy_of_the_agency_goes_on_day_31_and_nobody_is_told(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.give_files().await;
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency true, waits 0", "not copied");
    asked.copy().await;
    let notices = "SELECT count(*)::text FROM customers.owner_notices";
    let told = text(&asked.pool, notices).await;

    asked.originals(30).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    assert_eq!(asked.files_of_the_agency().await, 1);
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(asked.files_of_the_agency().await, 0);

    let marked = "SELECT bool_and(l.original_erased_at = c.anonymized_at)::text \
                  FROM customers.departure_contacts l JOIN customers.contacts c ON c.id = l.contact_id";
    assert_eq!(text(&asked.pool, marked).await, "true");
    assert_eq!(asked.emails.sent().len(), 0);
    assert_eq!(text(&asked.pool, notices).await, told);
    let page = asked.departure_of(bia).await;
    let session = bia.sign_in(&asked.router).await;
    let (_, page) = get_as(&asked.router, &session, &page).await;
    assert_eq!(page["data"], json!([]), "nobody asked");
    let event = "SELECT string_agg(payload::text, ' ') FROM kernel.outbox \
                 WHERE payload::text LIKE '%copy_of_who_left_erased%'";
    let event = text(&asked.pool, event).await;
    assert_eq!(event.matches("copy_of_who_left_erased").count(), 1);
    for hidden in [
        bia.user_id.to_string(),
        "arriv".into(),
        "Inventada".into(),
        CPFS[0].into(),
    ] {
        assert!(!event.contains(&hidden), "{event}");
    }

    asked.open_account(bia).await;
    asked.arrive().await;
    let arrived =
        "SELECT format('%s %s', count(*), max(missing_files::text)) FROM customers.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "1 {}");
}

/// Each reason alone keeps the copy, and it goes when the reason ends.
#[sqlx::test(migrations = false)]
async fn the_copy_waits_while_something_still_needs_it(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    for (keeps, ends) in [
        (
            "UPDATE customers.departure_contacts SET left_at = NULL",
            "UPDATE customers.departure_contacts SET left_at = now()",
        ),
        (
            "UPDATE customers.departure_packages SET checked_at = now() + interval '34 days'",
            "UPDATE customers.departure_packages SET checked_at = now()",
        ),
        (
            "UPDATE customers.activities SET occurred_at = now() - interval '4 years' WHERE kind = 'deal_closed'",
            "UPDATE customers.activities SET occurred_at = now() - interval '6 years' WHERE kind = 'deal_closed'",
        ),
    ] {
        asked.run(keeps).await;
        asked.originals(40).await;
        assert_eq!(asked.copies().await, "agency true, waits 1", "{keeps}");
        asked.run(ends).await;
    }
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

/// At 23:30 in São Paulo it is already the next day in UTC.
#[sqlx::test(migrations = false)]
async fn the_days_are_the_ones_of_sao_paulo(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    asked
        .run(
            "UPDATE customers.departure_contacts SET left_at = \
             ((now() AT TIME ZONE 'America/Sao_Paulo')::date + time '23:30') AT TIME ZONE 'America/Sao_Paulo'",
        )
        .await;
    for (days, time, kept) in [(30, "23:50", true), (31, "00:10", false)] {
        let now: time::OffsetDateTime = sqlx::query_scalar(
            "SELECT ((now() AT TIME ZONE 'America/Sao_Paulo')::date + $1::int + $2::time) AT TIME ZONE 'America/Sao_Paulo'",
        )
        .bind(days)
        .bind(time)
        .fetch_one(&asked.pool)
        .await
        .unwrap();
        asked.originals_at(now).await;
        assert_eq!(asked.copies().await, format!("agency {kept}, waits 1"));
    }
}

/// The request erases it, and not the term: the mark would say that nobody asked.
#[sqlx::test(migrations = false)]
async fn who_already_asked_to_be_erased_is_never_marked_by_the_term(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    // Before the copy, so that the request waits for it.
    asked.ask_to_erase(CPFS[0]).await;
    asked.copy().await;
    let marked = "SELECT count(original_erased_at)::text FROM customers.departure_contacts";
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked.settle(0).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    asked.originals(40).await;
    assert_eq!(text(&asked.pool, marked).await, "0");
}

/// It stays open while a closed deal keeps the copy, and nobody else erases it meanwhile.
#[sqlx::test(migrations = false)]
async fn a_request_kept_by_the_5_years_is_still_the_one_that_erases(pool: PgPool) {
    let left = Left::begin(pool, Before::default()).await;
    let asked = &left.asked;
    asked.copy().await;
    let marked = "SELECT count(original_erased_at)::text FROM customers.departure_contacts";
    asked
        .run("UPDATE customers.erasure_requests SET retained_until = now()::date + 20")
        .await;
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    assert_eq!(left.status().await, "open");
    assert_eq!(text(&asked.pool, marked).await, "0");
}

#[sqlx::test(migrations = false)]
async fn a_yes_that_waits_for_the_copy_is_the_one_that_erases(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    let contact = found["data"][0]["contact_id"].as_str().unwrap();
    asked.is_agreed(contact).await;
    asked.copy().await;
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
}

#[sqlx::test(migrations = false)]
async fn what_who_left_passed_on_expires_and_is_never_a_yes(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.copy().await;
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    let contact = found["data"][0]["contact_id"].as_str().unwrap();
    for body in [
        json!({ "kind": "erasure" }),
        json!({ "kind": "correction", "note": "O telefone" }),
    ] {
        let (status, answer) = asked.passes_on(bia, contact, body).await;
        assert_eq!(status, 204, "{answer}");
    }
    asked.originals(31).await;
    let answers = "SELECT string_agg(concat_ws(' ', kind, answer, answered_by_user_id, customer_name, note), ', ' \
                   ORDER BY kind) FROM customers.broker_requests";
    assert_eq!(
        text(&asked.pool, answers).await,
        "correction expired, erasure expired"
    );
}

#[sqlx::test(migrations = false)]
async fn a_file_missing_outside_keeps_the_copy_and_the_operation_is_told(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    asked.give_files().await;
    asked.copy().await;
    let file = "SELECT p.departure_id || ' ' || f.storage_key FROM customers.departure_package_files f \
                JOIN customers.departure_packages p ON p.id = f.package_id ORDER BY p.contact_id LIMIT 1";
    let file = text(&asked.pool, file).await;
    let (folder, key) = file.split_once(' ').unwrap();
    let folder = folder.parse().unwrap();
    let storage = &asked.context.storage;
    let bytes = storage.read(folder, key).await.unwrap().unwrap();
    storage.delete(folder, key).await.unwrap();
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency true false, waits 2");
    assert_eq!(asked.files_of_the_agency().await, 1);

    let changed = storage.put(folder, key, b"other".to_vec(), "application/pdf");
    changed.await.unwrap();
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency true false, waits 2");
    let sent = asked.emails.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].id, sent[1].id, "the provider sends it once a day");
    assert_eq!(sent[0].to, ALERTS);
    assert!(!sent[0].text.contains("Inventada"), "{}", sent[0].text);

    let whole = storage.put(folder, key, bytes, "application/pdf");
    whole.await.unwrap();
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency false false, waits 2");
}

#[sqlx::test(migrations = false)]
async fn a_folder_that_cannot_be_read_keeps_the_copy_and_the_operation_is_told(pool: PgPool) {
    let mut asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.copy().await;
    let storage = asked.context.storage.clone();
    asked.context.storage = Arc::new(UnreadableStorage(storage.clone()));
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    let sent = asked.emails.sent();
    assert_eq!((sent.len(), sent[0].to.as_str()), (1, ALERTS));
    asked.context.storage = storage;
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

#[sqlx::test(migrations = false)]
async fn a_request_about_one_item_keeps_the_copy_too(pool: PgPool) {
    let before = Before {
        block: Some("profession"),
        ..Before::default()
    };
    let left = Left::begin(pool, before).await;
    let asked = &left.asked;
    asked.copy().await;
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    left.agency_settles(1).await;
    assert_eq!(left.status().await, "applied");
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

#[sqlx::test(migrations = false)]
async fn a_deal_closed_before_they_were_taken_out_keeps_the_copy(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    for sql in [
        "INSERT INTO customers.activities (id, workspace_id, deal_id, contact_id, kind, details, occurred_at, \
         created_at, updated_at) SELECT gen_random_uuid(), workspace_id, deal_id, contact_id, 'party_removed', \
         '{\"role\":{\"role\":\"buyer\"}}', now(), now(), now() FROM customers.deal_parties",
        "DELETE FROM customers.deal_parties",
        "UPDATE customers.activities SET occurred_at = now() - interval '4 years' WHERE kind = 'deal_closed'",
    ] {
        asked.run(sql).await;
    }
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency true, waits 1");
    asked
        .run("UPDATE customers.activities SET occurred_at = now() - interval '6 years' WHERE kind = 'deal_closed'")
        .await;
    asked.originals(40).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
}

#[sqlx::test(migrations = false)]
async fn who_arrived_without_a_file_keeps_the_copy(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    asked.open_account(&asked.people[1]).await;
    asked.arrive().await;
    asked
        .run("UPDATE customers.arrivals SET missing_files = '{rg.pdf}'")
        .await;
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency true, waits 0");
    assert_eq!(asked.emails.sent().len(), 1);
    asked
        .run("UPDATE customers.arrivals SET missing_files = '{}'")
        .await;
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
}

#[sqlx::test(migrations = false)]
async fn the_agency_reads_the_same_of_who_arrived_and_of_who_waits_after_the_term(pool: PgPool) {
    let asked = Asked::begin(pool, 2).await;
    asked.copy().await;
    asked.open_account(&asked.people[1]).await;
    asked.arrive().await;
    let phone = "SELECT whatsapp FROM customers.contacts WHERE document = '52998224725' \
                 AND transferred_at IS NOT NULL";
    let phone = text(&asked.pool, phone).await;
    let phone = phone.trim_start_matches("+55");
    let (_, found) = asked.search(&asked.of_ana, phone).await;
    assert_eq!(
        found["data"].as_array().unwrap().len(),
        2,
        "one of each broker"
    );
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency false false, waits 1");
    let shapes = async |event: &str| {
        let sql = "SELECT count(DISTINCT regexp_replace(payload::text, '[0-9a-f-]{36}|[0-9T:.-]{19,}Z?', '', 'g')) \
                   FROM kernel.outbox WHERE payload::text LIKE '%' || $1 || '%'";
        let shapes = sqlx::query_scalar::<_, i64>(sql).bind(event);
        shapes.fetch_one(&asked.pool).await.unwrap()
    };
    assert_eq!(shapes("copy_of_who_left_erased").await, 1);

    // Nothing but the whole document finds them now.
    let nobody = (200, json!({ "data": [] }));
    assert_eq!(asked.search(&asked.of_ana, phone).await, nobody);
    let events =
        "SELECT count(*)::text FROM kernel.outbox WHERE payload::text LIKE '%\"anonymized\"%'";
    let before = text(&asked.pool, events).await;
    for number in CPFS {
        asked.ask_to_erase(number).await;
        assert_eq!(asked.search(&asked.of_ana, number).await, nobody);
    }
    assert_eq!(shapes("customer_request_id").await, 1);
    assert_eq!(text(&asked.pool, events).await, before);
    let recorded = "SELECT string_agg(DISTINCT concat_ws(' ', answer_until - (created_at AT TIME ZONE 'America/Sao_Paulo')::date, answer, \
                    copy_erased_at IS NOT NULL), ',') FROM customers.departure_requests";
    assert_eq!(text(&asked.pool, recorded).await, "10 t");
    assert_eq!(text(&asked.pool, HASHES).await, "0");
    for person in &asked.people[1..] {
        assert_eq!(asked.read(person).await["customer_name"], "Cliente I.");
    }
    asked.settle(0).await;
    assert_eq!(asked.emails.sent().len(), 2);
}

const HASHES: &str = "SELECT count(document_hash)::text FROM customers.departure_contacts";

#[sqlx::test(migrations = false)]
async fn after_the_term_the_document_finds_who_left_until_the_90th_day(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    asked.originals(31).await;
    let uri = asked.found(CPFS[0]).await;
    let is_a_hash = "SELECT (octet_length(document_hash) = 32 AND document_hash <> convert_to('52998224725', 'UTF8'))::text \
                         FROM customers.departure_contacts";
    assert_eq!(text(&asked.pool, is_a_hash).await, "true");
    let correction = json!({ "kind": "correction", "note": "O telefone" });
    let ask = async || {
        let (status, _) = call(
            &asked.router,
            &asked.of_ana,
            "POST",
            &uri,
            correction.clone(),
        )
        .await;
        status
    };
    assert_eq!(ask().await, 204);
    assert_eq!(text(&asked.pool, HASHES).await, "1", "they may still ask");

    asked
        .run("UPDATE customers.departure_contacts SET left_at = now() - interval '90 days'")
        .await;
    asked.settle(0).await;
    asked.found(CPFS[0]).await;
    // The routine is late, and the day counts all the same.
    asked
        .run("UPDATE customers.departure_contacts SET left_at = now() - interval '91 days'")
        .await;
    let (_, found) = asked.search(&asked.of_ana, CPFS[0]).await;
    assert_eq!(found["data"], json!([]));
    assert_eq!(ask().await, 404);
    assert_eq!(text(&asked.pool, HASHES).await, "1");
    asked.settle(0).await;
    assert_eq!(text(&asked.pool, HASHES).await, "0");
}

#[sqlx::test(migrations = false)]
async fn a_late_term_keeps_no_hash_and_no_hash_finds_nobody(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    let uri = asked.found(CPFS[0]).await;
    asked.originals(91).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(text(&asked.pool, HASHES).await, "0");
    let correction = json!({ "kind": "correction", "note": "O telefone" });
    let (status, answer) = call(&asked.router, &asked.of_ana, "POST", &uri, correction).await;
    assert_eq!(status, 404, "{answer}");
}

/// Nobody has anything of them, so nobody is asked, and the agency reads the same.
#[sqlx::test(migrations = false)]
async fn who_was_erased_on_both_sides_needs_no_answer(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.copy().await;
    asked.open_account(bia).await;
    asked.arrive().await;
    asked.originals(31).await;
    asked
        .run(
            "UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() \
             WHERE id IN (SELECT contact_id FROM customers.arrivals)",
        )
        .await;
    asked.ask_to_erase(CPFS[0]).await;
    let read = asked.read(bia).await;
    assert_eq!(
        (&read["answer"], &read["customer_name"]),
        (&json!("done"), &Value::Null)
    );
    asked.settle(0).await;
    assert_eq!(asked.emails.sent().len(), 0);
}

#[sqlx::test(migrations = false)]
async fn another_agency_does_not_find_by_the_document_who_left_after_the_term(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    asked.originals(31).await;
    let uri = asked.found(CPFS[0]).await;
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
    let (status, found) = asked.search(&of_dora, CPFS[0]).await;
    assert_eq!((status, found), (200, json!({ "data": [] })));
    let correction = json!({ "kind": "correction", "note": "O telefone" });
    let (status, answer) = call(&asked.router, &of_dora, "POST", &uri, correction).await;
    assert_eq!(status, 404, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn a_term_behind_an_arrival_reads_again_what_there_is_outside(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.give_files().await;
    asked.copy().await;
    asked.open_account(&asked.people[1]).await;
    one_behind_the_other(&asked.pool, asked.arrive(), asked.originals(31)).await;
    assert_eq!(asked.copies().await, "agency true, waits 0");
    assert_eq!(asked.emails.sent().len(), 0, "nothing is missing");
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
    let arrived =
        "SELECT format('%s %s', count(*), max(missing_files::text)) FROM customers.arrivals";
    assert_eq!(text(&asked.pool, arrived).await, "1 {}");
}

#[sqlx::test(migrations = false)]
async fn a_term_behind_a_request_leaves_the_erasure_to_it(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    // The search records an event too, so it comes before.
    let uri = asked.found(CPFS[0]).await;
    let body = json!({ "kind": "erasure", "current_password": PASSWORD });
    let request = call(&asked.router, &asked.of_ana, "POST", &uri, body);
    let ((status, answer), ()) =
        one_behind_the_other(&asked.pool, request, asked.originals(31)).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(asked.copies().await, "agency false, waits 1");
    let marked = "SELECT count(original_erased_at)::text FROM customers.departure_contacts";
    assert_eq!(text(&asked.pool, marked).await, "0");
    let by_the_term = "SELECT count(*)::text FROM kernel.outbox \
                       WHERE payload::text LIKE '%copy_of_who_left_erased%'";
    assert_eq!(text(&asked.pool, by_the_term).await, "0");
}

/// The mark is read after the wait: read before it, the customer would look erased on request.
#[sqlx::test(migrations = false)]
async fn a_contest_behind_the_term_keeps_its_reason_until_the_answer(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    asked.copy().await;
    asked.can_be_contested().await;
    let session = asked.people[1].sign_in(&asked.router).await;
    let contest = asked.is_contested(&session);
    let ((), (status, answer)) =
        one_behind_the_other(&asked.pool, asked.originals(31), contest).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(asked.copies().await, "agency false, waits 1");
    assert_eq!(text(&asked.pool, REASON).await, "1Ana pediu para ficar");
    asked.originals(32).await;
    assert_eq!(
        text(&asked.pool, REASON).await,
        "1Ana pediu para ficar",
        "nobody answered"
    );
    asked
        .run(
            "UPDATE customers.departure_contests SET answer = 'accepted', answered_at = now(), \
             answered_by_member_id = gen_random_uuid()",
        )
        .await;
    asked.originals(32).await;
    assert_eq!(text(&asked.pool, REASON).await, "1 none");
}

/// Bia said that Ana asked, and the agency did not answer.
#[sqlx::test(migrations = false)]
async fn a_contest_after_the_term_keeps_no_reason_about_who_asked(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.copy().await;
    asked.can_be_contested().await;
    let (_, found) = asked.looks_for(bia, CPFS[0]).await;
    let contact = found["data"][0]["contact_id"].as_str().unwrap();
    let erasure = json!({ "kind": "erasure" });
    let (status, answer) = asked.passes_on(bia, contact, erasure).await;
    assert_eq!(status, 204, "{answer}");
    asked.originals(31).await;
    assert_eq!(asked.copies().await, "agency false, waits 1");
    let session = bia.sign_in(&asked.router).await;
    let (status, answer) = asked.is_contested(&session).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(text(&asked.pool, REASON).await, "1 none");
}

/// A closed deal still keeps the copy: a reason that vanished would tell what who left answered.
#[sqlx::test(migrations = false)]
async fn the_page_of_the_agency_stays_the_same_after_the_answer_of_who_left(pool: PgPool) {
    let asked = Asked::begin(pool, 1).await;
    let bia = &asked.people[1];
    asked.copy().await;
    asked
        .run("UPDATE customers.activities SET occurred_at = now() WHERE kind = 'deal_closed'")
        .await;
    asked.can_be_contested().await;
    let session = bia.sign_in(&asked.router).await;
    let (status, answer) = asked.is_contested(&session).await;
    assert_eq!(status, 204, "{answer}");
    asked.ask_to_erase(CPFS[0]).await;
    let page = asked.departure_of(bia).await;
    let page = page
        .replace("/departures/", "/member-departures/")
        .replace("/requests", "");
    let (status, before) = get_as(&asked.router, &asked.of_ana, &page).await;
    assert_eq!(status, StatusCode::OK, "{before}");
    assert!(before.to_string().contains("Ana pediu para ficar"));

    let done = json!({ "answer": "done", "current_password": PASSWORD });
    let (status, answer) = asked.answer(bia, done).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(asked.copies().await, "agency true, waits 0");
    let (_, after) = get_as(&asked.router, &asked.of_ana, &page).await;
    assert_eq!(after, before);

    asked.settle(366 * 6).await;
    assert_eq!(asked.copies().await, "agency false, waits 0");
    assert_eq!(text(&asked.pool, REASON).await, "1 none");
}
