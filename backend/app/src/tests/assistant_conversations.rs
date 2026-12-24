use std::time::Duration;

use assistant::{
    AssistantContext, Author, Consultation, ConversationRepository, LinkedRecord, Message,
    RecordKind, Stored, Writer,
};
use tokio::time::sleep;

use super::assistant_locks::{contexts, turn_personal_books};
use super::customer_ownership::{agency, member_of, register};
use super::*;
use crate::assistant_members::AuthAssistantMembers;
use crate::assistant_records::AccountRecords;

const URI: &str = "/api/assistant/conversations";

struct Desk {
    pool: PgPool,
    repository: Arc<dyn ConversationRepository>,
}

fn message(author: Author, body: &str) -> Message {
    Message::new(author, body, clock::now())
}

impl Desk {
    fn new(pool: &PgPool) -> Self {
        let (auth, _) = contexts(pool);
        let members = Arc::new(AuthFinanceMembers(auth.clone()));
        let context = AssistantContext {
            pool: pool.clone(),
            config: assistant_on().map(|chat| chat.config),
            members: Arc::new(AuthAssistantMembers(auth)),
            records: Arc::new(AccountRecords {
                pool: pool.clone(),
                finance: FinanceContext::new(pool.clone(), members),
            }),
        };
        Self {
            pool: pool.clone(),
            repository: context.conversation_repository(),
        }
    }

    async fn start(&self, writer: Writer, records: &[(RecordKind, Uuid)]) -> Uuid {
        let question = message(Author::Person, "Pergunta inventada");
        let id = self.repository.start(writer, &question).await.unwrap();
        let records: Vec<_> = records
            .iter()
            .map(|(kind, id)| LinkedRecord {
                kind: *kind,
                id: *id,
                read_at: clock::now(),
            })
            .collect();
        for _ in 0..2 {
            assert_eq!(self.link(writer, id, &records).await, Stored::Yes);
        }
        id
    }

    async fn link(&self, writer: Writer, id: Uuid, records: &[LinkedRecord]) -> Stored {
        self.consult(writer, id, "read_contact", false, records)
            .await
    }

    async fn consult(
        &self,
        writer: Writer,
        id: Uuid,
        tool: &'static str,
        is_finance: bool,
        records: &[LinkedRecord],
    ) -> Stored {
        let user_id = Uuid::now_v7();
        let chat = Actor::new(user_id, writer.workspace_id, vec![], Channel::Assistant);
        let consultation = Consultation {
            tool,
            is_finance,
            result: "read",
            records,
        };
        let event = consultation.into_event(&chat).unwrap();
        let linked = self.repository.link(writer, id, records, &event).await;
        linked.unwrap()
    }

    async fn answer(&self, writer: Writer, id: Uuid) -> Stored {
        let answer = message(Author::Assistant, "Resposta inventada");
        self.repository.add(writer, id, &answer).await.unwrap()
    }

    async fn rows(&self) -> [i64; 3] {
        let rows: (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM assistant.conversations), \
             (SELECT count(*) FROM assistant.messages), \
             (SELECT count(*) FROM assistant.conversation_records)",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        [rows.0, rows.1, rows.2]
    }
}

async fn writer(pool: &PgPool, person: &Person) -> Writer {
    Writer {
        workspace_id: person.workspace_id,
        member_id: member_of(pool, person).await,
    }
}

async fn read(web: &Router, session: &str, id: Uuid) -> (Value, usize) {
    let (status, answer) = get_as(web, session, &format!("{URI}/{id}")).await;
    assert_eq!(status, 200, "{answer}");
    let messages = answer["data"]["messages"].as_array().unwrap().len();
    let reason = answer["data"]["read_only_reason"].as_str();
    assert_eq!(reason.is_some(), answer["data"]["status"] == "read_only");
    for date in ["created_at", "last_message_at"] {
        let is_hidden = answer["data"]["status"] == "unavailable";
        assert_eq!(answer["data"][date].is_null(), is_hidden, "{answer}");
    }
    let (_, listed) = get_as(web, session, URI).await;
    let mut listed = listed["data"].as_array().unwrap().iter();
    let listed = listed.find(|listed| listed["id"] == json!(id)).unwrap();
    assert_eq!(listed["status"], answer["data"]["status"]);
    (listed["status"].clone(), messages)
}

async fn change(pool: &PgPool, sql: &'static str, ids: &[Uuid]) {
    let query = sqlx::query(sql).bind(ids);
    assert!(query.execute(pool).await.unwrap().rows_affected() > 0);
}

const ANONYMIZE: &str = "UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() \
     WHERE id = ANY ($1)";

#[sqlx::test(migrations = false)]
async fn a_conversation_opens_only_for_who_wrote_it_and_is_erased_for_good(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let (_, [owner, broker, _]) = agency(&pool).await;
    let desk = Desk::new(&app);
    let [owner_session, session] = [owner.sign_in(&web).await, broker.sign_in(&web).await];
    let contact = register(&web, &session, "Cliente Inventado", Some("me")).await;
    let mine = writer(&pool, &broker).await;
    let id = desk.start(mine, &[(RecordKind::Contact, contact)]).await;
    assert_eq!(desk.answer(mine, id).await, Stored::Yes);
    assert_eq!(read(&web, &session, id).await, (json!("open"), 2));

    let of_the_owner = writer(&pool, &owner).await;
    assert_eq!(desk.answer(of_the_owner, id).await, Stored::Erased);
    let uri = format!("{URI}/{id}");
    for (method, uri) in [
        ("GET", uri.as_str()),
        ("DELETE", &uri),
        ("GET", "/api/assistant/conversations/x"),
    ] {
        let (status, _) = call(&web, &owner_session, method, uri, json!({})).await;
        assert_eq!(status, 404, "{method} {uri}");
    }
    let (_, listed) = get_as(&web, &owner_session, URI).await;
    assert_eq!(
        (&listed["data"], &listed["meta"]["total"]),
        (&json!([]), &json!(0))
    );
    assert_eq!(desk.rows().await, [1, 2, 1]);

    let (status, _) = call(&web, &session, "DELETE", &uri, json!({})).await;
    assert_eq!(status, 204);
    assert_eq!(desk.rows().await, [0, 0, 0]);
    assert_eq!(desk.answer(mine, id).await, Stored::Erased);
    let again = LinkedRecord {
        kind: RecordKind::Contact,
        id: contact,
        read_at: clock::now(),
    };
    assert_eq!(desk.link(mine, id, &[again]).await, Stored::Erased);
    assert_eq!(desk.rows().await, [0, 0, 0]);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn reading_and_erasing_their_own_needs_no_acceptance_of_the_text(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let (_, [owner, broker, _]) = agency(&pool).await;
    let desk = Desk::new(&pool);
    let [owner_session, session] = [owner.sign_in(&web).await, broker.sign_in(&web).await];
    let id = desk.start(writer(&pool, &broker).await, &[]).await;
    let on = json!({ "enabled": true, "text_version": 1 });
    let (status, _) = call(&web, &owner_session, "PUT", "/api/assistant", on).await;
    assert_eq!(status, 200);
    for expected in ["on", "new_text"] {
        let (_, state) = get_as(&web, &session, "/api/assistant").await;
        assert_eq!(state["data"]["status"], expected);
        assert_eq!(state["data"]["accepted"], false);
        assert_eq!(read(&web, &session, id).await, (json!("open"), 1));
        // The owner accepted a text that is not the current one.
        sqlx::query("UPDATE assistant.account_choices SET text_version = 2")
            .execute(&pool)
            .await
            .unwrap();
    }
    let uri = format!("{URI}/{id}");
    let (status, _) = call(&web, &session, "DELETE", &uri, json!({})).await;
    assert_eq!(status, 204);
    assert_eq!(desk.rows().await, [0, 0, 0]);
}

#[sqlx::test(migrations = false)]
async fn losing_the_customer_closes_it_and_an_anonymization_never_opens_it_again(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let (_, [owner, before, after]) = agency(&pool).await;
    let desk = Desk::new(&pool);
    let mut sessions = Vec::new();
    for person in [&owner, &before, &after] {
        sessions.push(person.sign_in(&web).await);
    }
    let contact = register(&web, &sessions[1], "Cliente Inventado", Some("me")).await;
    let link = [(RecordKind::Contact, contact)];
    let mut conversations = Vec::new();
    for person in [&owner, &before, &after] {
        let writer = writer(&pool, person).await;
        conversations.push((writer, desk.start(writer, &link).await));
    }
    let check = async |expected: [(&str, usize); 3]| {
        for ((session, (_, id)), (status, messages)) in
            sessions.iter().zip(&conversations).zip(expected)
        {
            let found = read(&web, session, *id).await;
            assert_eq!(found, (json!(status), messages));
        }
    };
    check([("open", 1), ("open", 1), ("unavailable", 0)]).await;

    let members = [contact, conversations[2].0.member_id];
    change(
        &pool,
        "UPDATE customers.contacts SET owner_member_id = $1[2], assignee_member_id = $1[2] WHERE id = $1[1]",
        &members,
    )
    .await;
    check([("open", 1), ("unavailable", 0), ("open", 1)]).await;
    change(
        &pool,
        "UPDATE customers.contacts SET deleted_at = now() WHERE id = ANY ($1)",
        &[contact],
    )
    .await;
    check([("open", 1), ("unavailable", 0), ("open", 1)]).await;
    change(&pool, ANONYMIZE, &[contact]).await;
    check([("read_only", 1), ("unavailable", 0), ("read_only", 1)]).await;
    for (writer, id) in &conversations {
        assert_eq!(desk.answer(*writer, *id).await, Stored::Anonymized);
    }

    let uri = format!("{URI}/{}", conversations[1].1);
    let (status, _) = call(&web, &sessions[1], "DELETE", &uri, json!({})).await;
    assert_eq!(status, 204);
    assert_eq!(desk.rows().await, [2, 2, 2]);

    let came_back = [conversations[2].0.member_id, Uuid::now_v7()];
    change(
        &pool,
        "DELETE FROM auth.rule_acceptances WHERE member_id = ANY ($1)",
        &came_back,
    )
    .await;
    change(
        &pool,
        "UPDATE auth.members SET id = $1[2] WHERE id = $1[1]",
        &came_back,
    )
    .await;
    let (_, listed) = get_as(&web, &sessions[2], URI).await;
    assert_eq!(listed["data"], json!([]));
    assert_eq!(desk.rows().await, [2, 2, 2]);
}

#[sqlx::test(migrations = false)]
async fn an_answer_that_waited_for_an_anonymization_or_an_erasure_is_not_stored(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&web).await;
    let desk = Desk::new(&app);
    let mine = writer(&pool, &ana).await;
    let contact = register(&web, &session, "Cliente Inventado", None).await;
    let link = [(RecordKind::Contact, contact)];
    let hold = async || {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(contact)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx
    };

    let erased = desk.start(mine, &link).await;
    let waited = hold().await;
    let (answer, ()) = tokio::join!(desk.answer(mine, erased), async {
        sleep(Duration::from_millis(300)).await;
        assert!(desk.repository.erase(mine, erased).await.unwrap());
        waited.rollback().await.unwrap();
    });
    assert_eq!(answer, Stored::Erased);
    assert_eq!(desk.rows().await, [0, 0, 0]);

    let linked = desk.start(mine, &link).await;
    let mut anonymization = hold().await;
    let (answer, ()) = tokio::join!(desk.answer(mine, linked), async {
        sleep(Duration::from_millis(300)).await;
        sqlx::query(ANONYMIZE)
            .bind([contact])
            .execute(&mut *anonymization)
            .await
            .unwrap();
        anonymization.commit().await.unwrap();
    });
    assert_eq!(answer, Stored::Anonymized);
    assert_eq!(desk.rows().await, [1, 1, 1]);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_book_without_access_closes_and_a_personal_one_only_stops(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "finance").await;
    change(
        &pool,
        "UPDATE auth.members SET workspace_id = $1[1] WHERE user_id = $1[2]",
        &[ana.workspace_id, bia.user_id],
    )
    .await;
    let bia = Person {
        workspace_id: ana.workspace_id,
        ..bia
    };
    let sessions = [ana.sign_in(&web).await, bia.sign_in(&web).await];
    let desk = Desk::new(&pool);
    let writers = [writer(&pool, &ana).await, writer(&pool, &bia).await];
    let mut books = Vec::new();
    for kind in ["business", "personal"] {
        let body = json!({ "action_id": Uuid::now_v7(), "name": kind, "kind": kind });
        let (status, book) = call(&web, &sessions[0], "POST", "/api/finance/books", body).await;
        assert_eq!(status, 201, "{book}");
        books.push(
            book["data"]["id"]
                .as_str()
                .unwrap()
                .parse::<Uuid>()
                .unwrap(),
        );
    }
    let mut conversations = Vec::new();
    for book in &books {
        for writer in writers {
            conversations.push(desk.start(writer, &[(RecordKind::Book, *book)]).await);
        }
    }
    let check = async |expected: [&str; 4]| {
        for ((id, session), status) in conversations
            .iter()
            .zip(sessions.iter().cycle())
            .zip(expected)
        {
            assert_eq!(read(&web, session, *id).await.0, json!(status));
        }
    };
    check(["open", "unavailable", "read_only", "unavailable"]).await;
    change(
        &pool,
        "INSERT INTO finance.book_access (workspace_id, book_id, member_id) \
         SELECT $1[1], book, $1[2] FROM unnest($1[3:4]) book",
        &[ana.workspace_id, writers[1].member_id, books[0], books[1]],
    )
    .await;
    check(["open", "open", "read_only", "read_only"]).await;
    let uri = format!("{URI}/{}", conversations[2]);
    let (_, stopped) = get_as(&web, &sessions[0], &uri).await;
    assert_eq!(stopped["data"]["read_only_reason"], "personal_book");
    for (person, enabled, status) in [
        (&bia, true, "read_only"),
        (&ana, true, "open"),
        (&ana, false, "read_only"),
    ] {
        turn_personal_books(&pool, person.user_id, enabled).await;
        check(["open", "open", status, "read_only"]).await;
    }
    change(
        &pool,
        "UPDATE finance.books SET deleted_at = now() WHERE id = ANY ($1)",
        &books[..1],
    )
    .await;
    check(["open", "open", "read_only", "read_only"]).await;
}

#[sqlx::test(migrations = false)]
async fn only_an_anonymization_after_the_reading_stops_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&web).await;
    let desk = Desk::new(&app);
    let mine = writer(&pool, &ana).await;
    let gone = register(&web, &session, "Pessoa Inventada", None).await;
    let stays = register(&web, &session, "Cliente Inventado", None).await;
    let card = json!({ "contact_id": stays, "property_title": "Casa inventada" });
    let (status, card) = call(&web, &session, "POST", "/api/deals", card).await;
    assert_eq!(status, 201, "{card}");
    let deal: Uuid = card["data"]["id"].as_str().unwrap().parse().unwrap();
    change(
        &pool,
        "INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
         SELECT workspace_id, deal_id, $1[2], role, 9 FROM customers.deal_parties WHERE deal_id = $1[1]",
        &[deal, gone],
    )
    .await;
    let read_at = clock::now();
    change(
        &pool,
        "UPDATE customers.contacts SET anonymized_at = now() - interval '1 hour', deleted_at = now() \
         WHERE id = ANY ($1)",
        &[gone],
    )
    .await;
    for link in [(RecordKind::Deal, deal), (RecordKind::Contact, gone)] {
        let before = desk.start(mine, &[link]).await;
        assert_eq!(desk.answer(mine, before).await, Stored::Yes);
        assert_eq!(read(&web, &session, before).await, (json!("open"), 2));
    }

    let open = desk.start(mine, &[(RecordKind::Deal, deal)]).await;
    change(&pool, ANONYMIZE, &[stays]).await;
    let late = desk.start(mine, &[]).await;
    let relink = async |id, read_at| {
        let kind = RecordKind::Deal;
        let link = LinkedRecord {
            kind,
            id: deal,
            read_at,
        };
        assert_eq!(desk.link(mine, id, &[link, link]).await, Stored::Yes);
    };
    relink(late, read_at).await;
    for id in [open, late] {
        relink(id, clock::now() + time::Duration::hours(1)).await;
        assert_eq!(desk.answer(mine, id).await, Stored::Anonymized);
        assert_eq!(read(&web, &session, id).await, (json!("read_only"), 1));
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn who_left_the_deal_and_is_anonymized_later_stops_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&web).await;
    let desk = Desk::new(&app);
    let mine = writer(&pool, &ana).await;
    let stays = register(&web, &session, "Cliente Inventado", None).await;
    let leaves = register(&web, &session, "Pessoa Inventada", None).await;
    let card = json!({ "contact_id": stays, "property_title": "Casa inventada" });
    let (status, card) = call(&web, &session, "POST", "/api/deals", card).await;
    assert_eq!(status, 201, "{card}");
    let deal: Uuid = card["data"]["id"].as_str().unwrap().parse().unwrap();
    let mut version = 1;
    for people in [vec![stays, leaves], vec![stays]] {
        let parties: Vec<_> = people
            .iter()
            .map(|id| json!({ "contact_id": id, "role": "buyer" }))
            .collect();
        let body = json!({ "version": version, "parties": parties });
        let uri = format!("/api/deals/{deal}");
        let (status, answer) = call(&web, &session, "PATCH", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
        version = answer["data"]["version"].as_i64().unwrap();
    }
    let uri = format!("/api/contacts/{stays}/timeline");
    let (_, timeline) = get_as(&web, &session, &uri).await;
    assert!(timeline.to_string().contains("Pessoa Inventada"));

    let links = [(RecordKind::Contact, stays), (RecordKind::Deal, deal)];
    let id = desk.start(mine, &links).await;
    assert_eq!(desk.answer(mine, id).await, Stored::Yes);
    change(&pool, ANONYMIZE, &[leaves]).await;
    assert_eq!(desk.answer(mine, id).await, Stored::Anonymized);
    assert_eq!(read(&web, &session, id).await, (json!("read_only"), 2));
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_list_goes_by_the_last_message_and_never_leaves_the_account(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let [ana, bia] = [Person::ana(&pool).await, Person::bia(&pool, "owner").await];
    let [session, other] = [ana.sign_in(&web).await, bia.sign_in(&web).await];
    let desk = Desk::new(&pool);
    let mine = writer(&pool, &ana).await;
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(desk.start(mine, &[]).await);
    }
    assert_eq!(desk.answer(mine, ids[0]).await, Stored::Yes);
    let mut listed = Vec::new();
    for (page, size) in [(1, 2), (2, 1), (3, 0)] {
        let uri = format!("{URI}?page={page}&per_page=2");
        let (status, answer) = get_as(&web, &session, &uri).await;
        assert_eq!(status, 200, "{answer}");
        let meta = json!({ "page": page, "per_page": 2, "total": 3 });
        assert_eq!(answer["meta"], meta);
        let rows = answer["data"].as_array().unwrap();
        assert_eq!(rows.len(), size);
        listed.extend(rows.iter().map(|row| row["id"].clone()));
    }
    assert_eq!(listed, [ids[0], ids[2], ids[1]].map(|id| json!(id)));

    let uri = format!("{URI}/{}", ids[0]);
    for method in ["GET", "DELETE"] {
        let (status, _) = call(&web, &other, method, &uri, json!({})).await;
        assert_eq!(status, 404, "{method}");
    }
    let (_, answer) = get_as(&web, &other, URI).await;
    assert_eq!(
        (&answer["data"], &answer["meta"]["total"]),
        (&json!([]), &json!(0))
    );
    let elsewhere = Writer {
        workspace_id: bia.workspace_id,
        ..mine
    };
    assert_eq!(desk.answer(elsewhere, ids[0]).await, Stored::Erased);
    assert!(!desk.repository.erase(elsewhere, ids[0]).await.unwrap());
    assert_eq!(desk.rows().await, [3, 4, 0]);
}

#[sqlx::test(migrations = false)]
async fn the_real_anonymization_and_merge_wait_for_an_answer_and_the_answer_for_them(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&web).await;
    let desk = Desk::new(&app);
    let mine = writer(&pool, &ana).await;
    let hold = async |sql: &'static str| {
        let mut tx = pool.begin().await.unwrap();
        sqlx::raw_sql(sql).execute(&mut *tx).await.unwrap();
        tx
    };
    let pause = || sleep(Duration::from_millis(400));
    const PUBLISHING: &str = "LOCK TABLE kernel.outbox IN SHARE MODE";
    const STORING: &str = "LOCK TABLE assistant.messages IN SHARE MODE";

    for (merges, change_is_first, stored, status) in [
        (false, true, Stored::Anonymized, "read_only"),
        (false, false, Stored::Yes, "read_only"),
        (true, true, Stored::Yes, "open"),
        (true, false, Stored::Yes, "open"),
    ] {
        let linked = register(&web, &session, "Cliente Inventado", None).await;
        let kept = register(&web, &session, "Cliente Inventado", None).await;
        let id = desk.start(mine, &[(RecordKind::Contact, linked)]).await;
        let (uri, body, done) = if merges {
            let body = json!({ "version": 1, "other_id": linked, "other_version": 1 });
            (format!("/api/contacts/{kept}/merge"), body, 200)
        } else {
            let body = json!({ "name": "Cliente Inventado" });
            (format!("/api/contacts/{linked}/anonymize"), body, 204)
        };
        let held = hold(if change_is_first { PUBLISHING } else { STORING }).await;
        let changing = async {
            if !change_is_first {
                pause().await;
            }
            call(&web, &session, "POST", &uri, body).await
        };
        let answering = async {
            if change_is_first {
                pause().await;
            }
            desk.answer(mine, id).await
        };
        let ((code, changed), answer, ()) = tokio::join!(changing, answering, async {
            sleep(Duration::from_millis(1000)).await;
            held.rollback().await.unwrap();
        });
        let case = format!("merges {merges}, change first {change_is_first}: {changed}");
        assert_eq!((code, answer), (done, stored), "{case}");
        assert_eq!(read(&web, &session, id).await.0, json!(status), "{case}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_customer_linked_while_the_answer_waits_counts_too(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&web).await;
    let desk = Desk::new(&pool);
    let mine = writer(&pool, &ana).await;
    let first = register(&web, &session, "Cliente Inventado", None).await;
    let second = register(&web, &session, "Pessoa Inventada", None).await;
    let id = desk.start(mine, &[(RecordKind::Contact, first)]).await;
    let link = LinkedRecord {
        kind: RecordKind::Contact,
        id: second,
        read_at: clock::now(),
    };
    change(&pool, ANONYMIZE, &[second]).await;
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM customers.contacts WHERE id = $1 FOR UPDATE")
        .bind(first)
        .execute(&mut *held)
        .await
        .unwrap();
    let (answer, ()) = tokio::join!(desk.answer(mine, id), async {
        sleep(Duration::from_millis(300)).await;
        desk.link(mine, id, &[link]).await;
        held.rollback().await.unwrap();
    });
    assert_eq!(answer, Stored::Anonymized);
    assert_eq!(desk.rows().await, [1, 1, 2]);
}

#[sqlx::test(migrations = false)]
async fn a_consultation_is_audited_and_the_ones_of_finance_only_for_the_owner(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "admin").await;
    sqlx::query("UPDATE auth.members SET workspace_id = $1 WHERE user_id = $2")
        .bind(ana.workspace_id)
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let [owner, admin] = [ana.sign_in(&web).await, bia.sign_in(&web).await];
    let desk = Desk::new(&app);
    let mine = writer(&pool, &ana).await;
    let id = desk
        .repository
        .start(mine, &message(Author::Person, "Pergunta inventada"))
        .await;
    let id = id.unwrap();
    let [contact, book] = [RecordKind::Contact, RecordKind::Book].map(|kind| LinkedRecord {
        kind,
        id: Uuid::now_v7(),
        read_at: clock::now(),
    });
    let calls = [
        ("read_contact", false, contact),
        ("list_entries", true, book),
    ];
    for (tool, is_finance, record) in calls {
        let stored = desk.consult(mine, id, tool, is_finance, &[record]).await;
        assert_eq!(stored, Stored::Yes);
    }
    assert!(desk.repository.erase(mine, id).await.unwrap());
    let gone = desk.consult(mine, id, "list_books", true, &[]).await;
    assert_eq!(gone, Stored::Erased);
    dispatch_all(&app).await;

    let of_customers =
        json!({ "tool": "read_contact", "result": "read", "contacts": [contact.id] });
    let of_the_book = json!({ "tool": "list_entries", "result": "read", "books": [book.id] });
    let of_nothing = json!({ "tool": "list_books", "result": "read" });
    for (session, expected) in [
        (&owner, vec![of_nothing, of_the_book, of_customers.clone()]),
        (&admin, vec![of_customers]),
    ] {
        let (status, audit) = get_as(&web, session, "/api/audit-records").await;
        assert_eq!(status, 200, "{audit}");
        let records = audit["data"].as_array().unwrap().iter();
        let consulted: Vec<_> = records
            .filter(|record| record["action"] == "consulted")
            .inspect(|record| assert_eq!(record["channel"], "assistant"))
            .map(|record| record["changes"].clone())
            .collect();
        assert_eq!(consulted, expected);
    }
    app.close().await;
}
