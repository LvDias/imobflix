use customers::OwnerNoticeMailer;
use shared_kernel::Storage;

use super::*;

const PDF: &[u8] = b"%PDF-1.7 pedido inventado";

pub(in crate::tests) async fn send_bytes(
    router: &Router,
    session: &str,
    uri: &str,
    content_type: &str,
    body: Vec<u8>,
) -> (u16, Value) {
    let request = Request::post(uri)
        .header("content-type", content_type)
        .header("x-file-name", "a.pdf")
        .header("sec-fetch-site", "same-origin")
        .header("cookie", session)
        .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 443))))
        .body(Body::from(body))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// As the screen does: about the whole customer, with what the page said that leaves of the properties.
pub async fn ask_to_erase(
    router: &Router,
    session: &str,
    contact: Uuid,
    fields: &[(&str, &[u8])],
) -> (u16, Value) {
    let uri = format!("/api/contacts/{contact}/erasure-requests");
    let is_one_item = |field: &(&str, &[u8])| ["block", "document_id"].contains(&field.0);
    if fields.iter().any(is_one_item) {
        return send_form(router, session, &uri, fields).await;
    }
    let shown = shown_to_go(router, session, &contact.to_string()).await;
    let mut fields = fields.to_vec();
    for (name, ids) in &shown {
        fields.extend(ids.iter().map(|id| (*name, id.as_bytes())));
    }
    send_form(router, session, &uri, &fields).await
}

/// The three lists that the screen sends back. Empty for who does not read them.
pub(super) async fn shown_to_go(
    router: &Router,
    session: &str,
    contact: &str,
) -> [(&'static str, Vec<String>); 3] {
    let uri = format!("/api/contacts/{contact}/erasure-items");
    let (_, read) = get_as(router, session, &uri).await;
    let rows = |list: &str| read["data"][list].as_array().cloned().unwrap_or_default();
    let id = |row: &Value| row["id"].as_str().unwrap().to_owned();
    let alone = rows("properties").into_iter();
    let alone = alone.filter(|one| one["has_other_owners"] == json!(false));
    let given = rows("erased_property_authorizations").into_iter();
    let given = given.flat_map(|one| one["ids"].as_array().unwrap().clone());
    [
        ("erased_property_ids", alone.map(|one| id(&one)).collect()),
        (
            "erased_authorization_ids",
            given.map(|id| id.as_str().unwrap().to_owned()).collect(),
        ),
        (
            "erased_rental_file_ids",
            rows("erased_rental_files").iter().map(id).collect(),
        ),
    ]
}

pub(super) async fn send_form(
    router: &Router,
    session: &str,
    uri: &str,
    fields: &[(&str, &[u8])],
) -> (u16, Value) {
    let mut body = Vec::new();
    for (name, value) in fields {
        let file = if *name == "file" {
            "; filename=\"a.pdf\""
        } else {
            ""
        };
        let head =
            format!("--limit\r\nContent-Disposition: form-data; name=\"{name}\"{file}\r\n\r\n");
        body.extend_from_slice(head.as_bytes());
        body.extend_from_slice(value);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(b"--limit--\r\n");
    let kind = "multipart/form-data; boundary=limit";
    send_bytes(router, session, uri, kind, body).await
}

pub async fn days_later(pool: &PgPool, days: i64) {
    let storage = Arc::new(InMemoryStorage::default());
    days_later_with(pool, storage, days).await;
}

pub(super) async fn days_later_with(pool: &PgPool, storage: Arc<dyn Storage>, days: i64) {
    let auth = auth_context(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let mut context = customers_context(pool, &auth);
    context.storage = storage;
    let now = clock::now() + time::Duration::days(days);
    customers::erasures(&context).handle(now).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_customer_of_a_broker_is_erased_only_by_a_request_with_time_to_contest(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let uri = format!("/api/contacts/{contact}");
    let name = json!({ "name": "Cliente da Bia" });
    let (status, answer) = call(&router, &of_ana, "POST", &format!("{uri}/anonymize"), name).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));

    let reason: (&str, &[u8]) = ("reason", b"A pessoa pediu");
    let password: (&str, &[u8]) = ("current_password", PASSWORD.as_bytes());
    let wrong: (&str, &[u8]) = ("current_password", b"outra");
    let file: (&str, &[u8]) = ("file", PDF);
    let html: (&str, &[u8]) = ("file", b"<html>");
    for (fields, field) in [
        (vec![reason, wrong], "current_password"),
        (vec![reason], "current_password"),
        (vec![password], "reason"),
        (vec![reason, password, html], "file"),
        (vec![reason, password, ("block", b"name")], "target"),
    ] {
        let (status, answer) = ask_to_erase(&router, &of_ana, contact, &fields).await;
        assert_eq!((status, &answer["error"]["field"]), (422, &json!(field)));
    }
    let tried: i64 = sqlx::query_scalar("SELECT count(*) FROM customers.erasure_requests")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(tried, 0);

    let (status, answer) = ask_to_erase(&router, &of_ana, contact, &[reason, password]).await;
    assert_eq!(status, 201, "{answer}");
    let request = id_of(&answer);
    let on = async |session: &str, verb: &str, body: Value| {
        let uri = format!("/api/erasure-requests/{request}/{verb}");
        call(&router, session, "POST", &uri, body).await.0
    };
    let why = json!({ "reason": "Ela ainda quer comprar", "is_attached": false });
    assert_eq!(on(&of_caio, "contest", why.clone()).await, 404);
    assert_eq!(on(&of_bia, "contest", why.clone()).await, 204);
    assert_eq!(on(&of_bia, "contest", why).await, 409);
    days_later(&app, 30).await;
    let (_, read) = get_as(&router, &of_ana, &uri).await;
    assert_eq!(read["data"]["name"], "Cliente da Bia", "it fell");

    let (status, _) = ask_to_erase(&router, &of_ana, contact, &[reason, password]).await;
    assert_eq!(status, 409, "after a fall it needs the file");
    let (status, answer) = ask_to_erase(&router, &of_ana, contact, &[reason, password, file]).await;
    assert_eq!(status, 201, "{answer}");
    days_later(&app, 4).await;
    assert_eq!(get_as(&router, &of_ana, &uri).await.0, 200);
    days_later(&app, 6).await;
    let erased: bool = sqlx::query_scalar(
        "SELECT anonymized_at IS NOT NULL FROM customers.contacts WHERE id = $1",
    )
    .bind(contact)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(erased);
}

#[sqlx::test(migrations = false)]
async fn the_document_is_attached_by_the_agency_and_a_cancelled_request_erases_nothing(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let fields: [(&str, &[u8]); 2] = [
        ("reason", b"A pessoa pediu"),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let request = id_of(&ask_to_erase(&router, &of_ana, contact, &fields).await.1);
    let uri = format!("/api/erasure-requests/{request}/attachment");
    let attached = [("file", PDF)];
    for (session, status) in [(&of_bia, 403), (&of_ana, 204), (&of_ana, 409)] {
        let (answered, answer) = send_form(&router, session, &uri, &attached).await;
        assert_eq!(answered, status, "{answer}");
    }
    let uri = format!("/api/erasure-requests/{request}/contest");
    let unseen = json!({ "reason": "Ela ainda quer comprar", "is_attached": false });
    let (status, answer) = call(&router, &of_bia, "POST", &uri, unseen).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (409, &json!("conflict")),
        "the page did not show the document"
    );
    let uri = format!("/api/erasure-requests/{request}/cancel");
    let (status, _) = call(&router, &of_ana, "POST", &uri, Value::Null).await;
    assert_eq!(status, 204);
    days_later(&app, 30).await;
    let uri = format!("/api/contacts/{contact}");
    assert_eq!(get_as(&router, &of_ana, &uri).await.0, 200);
}

#[sqlx::test(migrations = false)]
async fn each_side_lists_its_requests_and_only_the_agency_opens_the_document(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let password: (&str, &[u8]) = ("current_password", PASSWORD.as_bytes());
    let first = register(&router, &of_bia, "Primeira da Bia", Some("me")).await;
    let second = register(&router, &of_bia, "Segunda da Bia", Some("me")).await;
    let plain = [("reason", b"Primeiro".as_slice()), password];
    let first_request = id_of(&ask_to_erase(&router, &of_ana, first, &plain).await.1);
    let with_file = [("reason", b"Segundo".as_slice()), password, ("file", PDF)];
    let request = id_of(&ask_to_erase(&router, &of_ana, second, &with_file).await.1);
    let list = async |session: &str, query: &str| {
        let uri = format!("/api/erasure-requests{query}");
        let (status, listed) = get_as(&router, session, &uri).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let ids: Vec<Uuid> = listed["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_str().unwrap().parse().unwrap())
            .collect();
        (ids, listed)
    };
    let can = |row: &Value| {
        ["contest", "attach", "cancel", "open_document"]
            .map(|what| row[format!("can_{what}")].as_bool().unwrap())
    };

    let (ids, listed) = list(&of_bia, "").await;
    assert_eq!(ids, [request, first_request]);
    assert_eq!(can(&listed["data"][0]), [true, false, false, false]);
    assert_eq!(listed["data"][0]["contact_name"], "Segunda da Bia");
    let (_, listed) = list(&of_ana, "").await;
    assert_eq!(can(&listed["data"][0]), [false, false, true, true]);
    assert_eq!(can(&listed["data"][1]), [false, true, true, false]);
    assert!(list(&of_caio, "").await.0.is_empty());
    let (ids, listed) = list(&of_ana, "?per_page=1&page=2").await;
    assert_eq!(
        (ids, &listed["meta"]["total"]),
        (vec![first_request], &json!(2))
    );
    let of_first = format!("?contact_id={first}&status=open");
    assert_eq!(list(&of_ana, &of_first).await.0, [first_request]);
    assert!(list(&of_ana, "?status=applied").await.0.is_empty());

    let open = async |session: &str, id: Uuid| {
        let uri = format!("/api/erasure-requests/{id}/attachment/reveals");
        call(&router, session, "POST", &uri, Value::Null).await
    };
    assert_eq!(open(&of_bia, request).await.0, 403);
    assert_eq!(open(&of_ana, first_request).await.0, 404);
    let (status, link) = open(&of_ana, request).await;
    assert_eq!(status, 200, "{link}");
    assert!(
        link["data"]["url"]
            .as_str()
            .unwrap()
            .contains("erasure-requests/")
    );
    let audited: Vec<String> = sqlx::query_scalar(
        "SELECT payload->'changes'->>'erasure_request_id' FROM kernel.outbox \
         WHERE payload->>'action' = 'revealed'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audited, [request.to_string()]);

    let hand = json!({ "assignee_id": member_of(&pool, &caio).await });
    let uri = format!("/api/contacts/{second}");
    let hand = with_version(&router, &of_ana, &uri, hand).await;
    let (status, _) = call(&router, &of_ana, "PUT", &format!("{uri}/assignee"), hand).await;
    assert_eq!(status, 200);
    assert!(list(&of_caio, "").await.0.is_empty(), "only who brought it");
    sqlx::query("UPDATE customers.contacts SET deleted_at = now() WHERE id = $1")
        .bind(second)
        .execute(&pool)
        .await
        .unwrap();
    let shown = async || {
        let (_, listed) = list(&of_bia, "").await;
        let row = &listed["data"][0];
        assert_eq!(row["is_contact_removed"], true);
        (row["contact_name"].clone(), row["reason"].clone())
    };
    let still_stored = (json!("Segunda da Bia"), json!("Segundo"));
    assert_eq!(shown().await, still_stored);
    for gone in [
        "anonymized_at = now()",
        "anonymized_at = NULL, merged_into_id = $2",
    ] {
        let sql = format!("UPDATE customers.contacts SET {gone} WHERE id = $1 AND id <> $2");
        let sql = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(second)
            .bind(first);
        sql.execute(&pool).await.unwrap();
        assert_eq!(shown().await, (Value::Null, Value::Null), "{gone}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_broker_hears_at_once_and_a_second_request_on_that_day_sends_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
    let router = router_with(app.clone(), emails.clone(), whatsapp.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = register(&router, &of_bia, "Reservado da Bia", Some("me")).await;
    let fields = [
        ("reason", b"A pessoa pediu".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let before = emails.sent().len();
    let auth = auth_context(app.clone(), emails.clone(), whatsapp);
    let context = customers_context(&app, &auth);
    let mailer = || {
        Arc::new(EmailOwnerNoticeMailer {
            pool: app.clone(),
            email_gateway: emails.clone(),
            web_url: "https://imobflix.example".into(),
            has_properties: false,
        })
    };
    let send = async |minutes: i64| {
        let workers = [(); 2].map(|()| customers::erasure_emails(&context, mailer()));
        let now = clock::now() + time::Duration::minutes(minutes);
        let (one, other) = tokio::join!(workers[0].handle(now), workers[1].handle(now));
        one.and(other).unwrap();
        emails.sent().split_off(before)
    };

    let request = id_of(&ask_to_erase(&router, &of_ana, contact, &fields).await.1);
    emails.refuse(true);
    assert!(send(0).await.is_empty());
    emails.refuse(false);
    assert!(send(1).await.is_empty(), "waits before trying again");
    let sent = send(6).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, bia.email);
    let link = format!("https://imobflix.example/clientes/apagamentos?conta={workspace_id}");
    assert!(sent[0].text.contains(&link), "{}", sent[0].text);
    assert!(sent[0].text.contains("nunca pede sua senha"));
    assert!(
        sent[0].text.contains("não vale como contestação"),
        "{}",
        sent[0].text
    );
    let until: String = sqlx::query_scalar(
        "SELECT to_char(contest_until, 'DD/MM/YYYY') FROM customers.erasure_requests",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(sent[0].text.contains(&format!("até o fim do dia {until}.")));
    let subject = format!("Conteste até {}: dados de um cliente", &until[..5]);
    assert_eq!(sent[0].subject, subject);
    assert!(!sent[0].text.contains("Reservado"), "{}", sent[0].text);
    let waiting: i64 =
        sqlx::query_scalar("SELECT count(*) FROM customers.owner_notices WHERE emailed_on IS NULL")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(waiting, 0, "the daily e-mail would tell it again");

    let uri = format!("/api/erasure-requests/{request}/cancel");
    assert_eq!(
        call(&router, &of_ana, "POST", &uri, Value::Null).await.0,
        204
    );
    assert_eq!(
        ask_to_erase(&router, &of_ana, contact, &fields).await.0,
        201
    );
    assert_eq!(send(12).await.len(), 1);
    let for_the_day = "SELECT count(*) FROM customers.owner_notices \
         WHERE kind = 'erasure_requested' AND emailed_on IS NULL";
    let for_the_day: i64 = sqlx::query_scalar(for_the_day)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(for_the_day, 1, "the second one goes in the daily e-mail");

    let other = register(&router, &of_bia, "Outra da Bia", Some("me")).await;
    let request = id_of(&ask_to_erase(&router, &of_ana, other, &fields).await.1);
    let uri = format!("/api/erasure-requests/{request}/cancel");
    assert_eq!(
        call(&router, &of_ana, "POST", &uri, Value::Null).await.0,
        204
    );
    assert_eq!(send(13).await.len(), 1, "cancelled before it went out");
}

/// The first try may have reached the old address, with its answer lost: the days to contest are running.
#[sqlx::test(migrations = false)]
async fn a_broker_who_changed_the_address_is_told_at_the_new_one(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let (workspace_id, [_, bia, _]) = agency(&pool).await;
    let member_id = sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1")
        .bind(bia.user_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let mailer = EmailOwnerNoticeMailer {
        pool: app,
        email_gateway: emails.clone(),
        web_url: "https://imobflix.example".into(),
        has_properties: false,
    };
    let email = customers::ErasureEmail {
        to: customers::OwnerNoticeEmail {
            id: Uuid::now_v7(),
            workspace_id,
            member_id,
        },
        contest_until: clock::business_date(clock::now()),
    };
    for _ in 0..2 {
        mailer.send_erasure(&email).await.unwrap();
    }
    sqlx::query("UPDATE auth.users SET email = 'outra@example.com' WHERE id = $1")
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    mailer.send_erasure(&email).await.unwrap();
    let sent = emails.sent();
    assert_eq!(sent[0].id, sent[1].id, "the provider sends it only once");
    assert_eq!(sent[2].to, "outra@example.com");
    assert_ne!(sent[2].id, sent[1].id);
}

#[sqlx::test(migrations = false)]
async fn what_waits_for_each_side_is_counted_and_a_late_document_takes_the_password(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let of_house = register(&router, &of_ana, "Cliente da casa", Some("agency")).await;
    let preview = async |id: Uuid| {
        let uri = format!("/api/contacts/{id}/anonymize");
        get_as(&router, &of_ana, &uri).await.1["data"]["contest_until"].clone()
    };
    assert_eq!(preview(of_house).await, Value::Null);
    let promised = preview(contact).await;
    let password: (&str, &[u8]) = ("current_password", PASSWORD.as_bytes());
    let fields = [("reason", b"A pessoa pediu".as_slice()), password];
    let request = id_of(&ask_to_erase(&router, &of_ana, contact, &fields).await.1);
    let waiting = async |session: &str| {
        let uri = "/api/erasure-requests?answerable=true";
        let (_, listed) = get_as(&router, session, uri).await;
        let total = listed["meta"]["total"].as_u64().unwrap();
        assert_eq!(listed["data"].as_array().unwrap().len() as u64, total);
        total
    };
    let sides = async || {
        [
            waiting(&of_ana).await,
            waiting(&of_bia).await,
            waiting(&of_caio).await,
        ]
    };
    let row = async || get_as(&router, &of_ana, "/api/erasure-requests").await.1["data"][0].clone();
    assert_eq!(row().await["contest_until"], promised);
    assert_eq!(sides().await, [0, 1, 0]);
    let uri = format!("/api/erasure-requests/{request}");
    let why = json!({ "reason": "Ela ainda quer comprar", "is_attached": false });
    let (status, _) = call(&router, &of_bia, "POST", &format!("{uri}/contest"), why).await;
    assert_eq!(status, 204);
    assert_eq!(sides().await, [1, 0, 0]);
    super::owner_notices::edit(
        &router,
        &of_bia,
        &format!("/api/contacts/{contact}"),
        json!({ "city": "Trindade" }),
    )
    .await;

    let merge = json!({ "version": 1, "other_id": of_house, "other_version": 1 });
    let merge_uri = format!("/api/contacts/{contact}/merge");
    let merge = with_version(&router, &of_ana, &format!("/api/contacts/{contact}"), merge).await;
    let (status, answer) = call(&router, &of_ana, "POST", &merge_uri, merge).await;
    assert_eq!(status, 409, "{answer}");

    assert_eq!(row().await["attach_needs_password"], false);
    sqlx::query("UPDATE customers.erasure_requests SET contest_until = current_date - 2")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(row().await["attach_needs_password"], true);
    let attach = format!("{uri}/attachment");
    let file = ("file", PDF);
    for fields in [vec![file], vec![file, ("current_password", b"outra")]] {
        let (status, answer) = send_form(&router, &of_ana, &attach, &fields).await;
        let field = &answer["error"]["field"];
        assert_eq!((status, field), (422, &json!("current_password")));
    }
    let (status, answer) = send_form(&router, &of_ana, &attach, &[file, password]).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(sides().await, [0, 0, 0]);
    let (status, _) = call(
        &router,
        &of_ana,
        "POST",
        &format!("{uri}/cancel"),
        Value::Null,
    )
    .await;
    assert_eq!(status, 204);
    let cancelled = row().await;
    assert_eq!(
        cancelled["closed_by_id"],
        json!(member_of(&pool, &ana).await)
    );
    assert_eq!(cancelled["document_kind"], Value::Null);
}

#[sqlx::test(migrations = false)]
async fn who_brought_the_customer_erases_at_once_and_the_open_request_ends(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, _, caio]) = agency(&pool).await;
    sqlx::query("UPDATE auth.members SET role = 'admin' WHERE user_id = $1")
        .bind(caio.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let [of_ana, of_caio] = [ana.sign_in(&router).await, caio.sign_in(&router).await];
    let contact = register(&router, &of_ana, "Cliente da Ana", Some("me")).await;
    let fields = [
        ("reason", b"A pessoa pediu".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let request = id_of(&ask_to_erase(&router, &of_caio, contact, &fields).await.1);
    let uri = format!("/api/contacts/{contact}/anonymize");
    let name = json!({ "name": "Cliente da Ana" });
    let (status, answer) = call(&router, &of_ana, "POST", &uri, name).await;
    assert_eq!(status, 204, "{answer}");
    let uri = format!("/api/erasure-requests/{request}/contest");
    let why = json!({ "reason": "Texto novo", "is_attached": false });
    let (status, answer) = call(&router, &of_ana, "POST", &uri, why).await;
    let error = &answer["error"];
    assert_eq!((status, &error["code"]), (409, &json!("refused")));
    let (_, told) = get_as(&router, &of_caio, "/api/owner-notices").await;
    assert_eq!(told["data"][0]["kind"], "erasure_applied");
    let (_, told) = get_as(&router, &of_ana, "/api/owner-notices").await;
    let told = told.to_string();
    assert!(
        !told.contains("erasure_applied"),
        "nobody hears of what they did: {told}"
    );
    let ended: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM kernel.outbox \
         WHERE payload->'changes'->'cancelled_erasure_request_ids' ? $1",
    )
    .bind(request.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(ended, 1);
}

/// Properties are closed to agencies until P3, so what is stored here comes by SQL.
pub(in crate::tests) async fn property_of(
    pool: &PgPool,
    workspace_id: Uuid,
    owners: &[Uuid],
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO properties.properties (id, workspace_id, action_id, code_number, \
         registered_by_member_id, purpose, category, status, title, title_is_manual, \
         sale_price_cents, guarantees, state, city, district, street, reference_points, \
         private_notes, version, created_at, updated_at) \
         VALUES ($1, $2, $1, (SELECT count(*) + 1 FROM properties.properties), $1, 'sale', \
         'house', 'available', 'Casa Inventada', true, 100, '{}', 'GO', 'Goiânia', 'Centro', \
         'Rua das Flores', '{}', 'Chave na portaria', 1, now(), now())",
    )
    .bind(id)
    .bind(workspace_id)
    .execute(pool)
    .await
    .unwrap();
    // As a registration does, or the next one by the API would take the same code.
    sqlx::query(
        "INSERT INTO properties.code_counters AS counter (workspace_id, last_number) \
         SELECT workspace_id, code_number FROM properties.properties WHERE id = $1 \
         ON CONFLICT (workspace_id) \
         DO UPDATE SET last_number = greatest(counter.last_number, excluded.last_number)",
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    for owner in owners {
        sqlx::query("INSERT INTO properties.owners VALUES ($1, $2, $3, $2, now())")
            .bind(workspace_id)
            .bind(id)
            .bind(owner)
            .execute(pool)
            .await
            .unwrap();
    }
    id
}

/// Of a property nobody owns here, still in force.
pub(super) async fn rental_of(pool: &PgPool, workspace_id: Uuid, tenant: Uuid) {
    let id = property_of(pool, workspace_id, &[]).await;
    rent(pool, workspace_id, id, tenant).await;
}

async fn rent(conn: impl sqlx::PgExecutor<'_>, workspace_id: Uuid, id: Uuid, tenant: Uuid) {
    sqlx::query(
        "WITH rental AS (INSERT INTO properties.rentals (id, workspace_id, property_id, action_id, \
         kind, starts_on, term_started_on, rent_cents, due_day, registered_by_member_id, created_at) \
         VALUES ($1, $2, $1, $1, 'residential', '2015-01-01', '2015-01-01', 100, 5, $1, now())) \
         INSERT INTO properties.rental_parties VALUES ($2, $1, $3, 'tenant')",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(tenant)
    .execute(conn)
    .await
    .unwrap();
}

/// None: it is in force again.
pub(super) async fn rental_ended(conn: impl sqlx::PgExecutor<'_>, years_ago: Option<i32>) {
    let changed = sqlx::query(
        "UPDATE properties.rentals SET ended_on = \
         ((now() AT TIME ZONE 'America/Sao_Paulo')::date - make_interval(years => $1))::date",
    )
    .bind(years_ago)
    .execute(conn);
    assert_eq!(changed.await.unwrap().rows_affected(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_rental_keeps_the_data_from_a_request_before_and_after_it_opens(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    rental_of(&pool, workspace_id, contact).await;
    let fields = [
        ("reason", b"A pessoa pediu".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let (status, refused) = ask_to_erase(&router, &of_ana, contact, &fields).await;
    assert_eq!(status, 409, "{refused}");
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        message.ends_with("Os dados dela só podem ser apagados depois que a locação acabar."),
        "{message}"
    );
    for (years, expected) in [(4, 200), (5, 201)] {
        rental_ended(&pool, Some(years)).await;
        let (status, answer) = ask_to_erase(&router, &of_ana, contact, &fields).await;
        assert_eq!(status, expected, "{answer}");
        assert_eq!(answer["data"]["allowed_on"].is_string(), years == 4);
        assert_eq!(answer["data"]["of_rental"], json!(years == 4));
    }

    // The rental changes after the request, and the routine follows it.
    let is_erased = async || -> bool {
        sqlx::query_scalar("SELECT anonymized_at IS NOT NULL FROM customers.contacts WHERE id = $1")
            .bind(contact)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    for (years, has_date) in [
        (None, false),
        (Some(4), true),
        (None, false),
        (Some(4), true),
    ] {
        rental_ended(&pool, years).await;
        days_later(&app, 6).await;
        assert!(!is_erased().await, "{years:?}");
        let seen = closing_questions::read(&router, &of_ana).await;
        assert_eq!(seen["retained_until"].is_string(), has_date, "{seen}");
        let kept_by = ["rental_in_force", "ended_rental"][usize::from(has_date)];
        assert_eq!(seen["kept_by"], kept_by);
        // The property is hidden from the broker who brought the customer, who reads only the date.
        let of_broker = closing_questions::read(&router, &of_bia).await;
        assert_eq!(of_broker["retained_until"], seen["retained_until"]);
        assert_eq!(of_broker["kept_by"], Value::Null, "{years:?}");
    }
    sqlx::query("DELETE FROM properties.rentals")
        .execute(&pool)
        .await
        .unwrap();
    days_later(&app, 6).await;
    assert!(is_erased().await, "registered by mistake, and removed");
    app.close().await;
}

/// One item of a tenant, and everything about the only owner, who is not in the contract.
#[sqlx::test(migrations = false)]
async fn a_rental_keeps_one_item_and_who_only_owns_the_property(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let tenant = register(&router, &of_bia, "Inquilina Inventada", Some("me")).await;
    let whole = [
        ("reason", b"A pessoa pediu".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let one_item = [whole[0], whole[1], ("block", b"address".as_slice())];
    for (number, is_owner, fields) in [
        ("52998224725", false, &one_item[..]),
        ("15350946056", true, &whole[..]),
    ] {
        let contact = closing_questions::complete(&router, &of_bia, number).await;
        // Before the request, which confirms what leaves with them.
        let property = match is_owner {
            true => Some(property_of(&pool, workspace_id, &[contact]).await),
            false => None,
        };
        let (status, answer) = ask_to_erase(&router, &of_ana, contact, fields).await;
        assert_eq!(status, 201, "{answer}");
        match property {
            Some(property) => rent(&pool, workspace_id, property, tenant).await,
            None => rental_of(&pool, workspace_id, contact).await,
        }
        let has_address = async || -> bool {
            sqlx::query_scalar("SELECT street IS NOT NULL FROM customers.contacts WHERE id = $1")
                .bind(contact)
                .fetch_one(&pool)
                .await
                .unwrap()
        };
        days_later(&app, 6).await;
        assert!(has_address().await, "{number}");
        let seen = closing_questions::read(&router, &of_ana).await;
        assert_eq!(seen["kept_by"], "rental_in_force", "{number}");
        assert_eq!(seen["retained_until"], Value::Null, "{number}");
        sqlx::query("DELETE FROM properties.rentals")
            .execute(&pool)
            .await
            .unwrap();
        days_later(&app, 6).await;
        assert!(!has_address().await, "{number}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_routine_that_applies_a_request_empties_the_property_nobody_else_owns(pool: PgPool) {
    type Kept = (String, Option<String>, Option<String>, bool);
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let other = json!({ "name": "Outra Inventada", "whatsapp": "62900000007", "ownership": "me" });
    let other = create(&router, &of_bia, "/api/contacts", other).await;
    let alone = property_of(&pool, workspace_id, &[contact]).await;
    let shared = property_of(&pool, workspace_id, &[contact, other]).await;
    let fields = [
        ("reason", b"A pessoa pediu".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let (status, answer) = ask_to_erase(&router, &of_ana, contact, &fields).await;
    assert_eq!(status, 201, "{answer}");

    let read = async |id: Uuid| -> Kept {
        sqlx::query_as(
            "SELECT status, street, private_notes, anonymized_at IS NOT NULL \
             FROM properties.properties WHERE id = $1",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let [street, notes] = ["Rua das Flores", "Chave na portaria"].map(|text| Some(text.into()));
    let untouched: Kept = ("available".into(), street, notes, false);
    days_later(&app, 4).await;
    assert_eq!(read(alone).await, untouched, "there is still time");
    days_later(&app, 6).await;
    assert_eq!(read(alone).await, ("off_market".into(), None, None, true));
    assert_eq!(read(shared).await, untouched);

    let owners: Vec<(Uuid, Uuid)> =
        sqlx::query_as("SELECT property_id, contact_id FROM properties.owners")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(owners, [(shared, other)]);
    let history: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT property_id, to_status, changed_by_member_id FROM properties.history",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(history, [(alone, "off_market".into(), None)]);
    app.close().await;
}

/// What was confirmed goes, with its files.
#[sqlx::test(migrations = false)]
async fn the_routine_erases_the_property_and_the_authorization_with_their_files(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let id = property_of(&pool, workspace_id, &[contact]).await;
    // An agency has no routes of properties yet.
    let file = Uuid::now_v7();
    let keys = [
        format!("property-photos/{file}/original"),
        format!("property-documents/{file}.pdf"),
        format!("property-authorizations/{file}.pdf"),
    ];
    sqlx::query(
        "WITH photo AS (INSERT INTO properties.photos (id, workspace_id, property_id, file_id, \
         action_id, sent_by_member_id, batch_id, batch_place, position, status, content_type, \
         sha256, size_bytes, versions_bytes, version_widths, version_heights, attempts, \
         next_attempt_at, created_at, updated_at) VALUES ($3, $1, $2, $3, $3, $3, $3, 1, 1, \
         'preparing', 'image/jpeg', decode(repeat('ab', 32), 'hex'), 1, 0, '{}', '{}', 0, now(), \
         now(), now())), \
         document AS (INSERT INTO properties.documents VALUES ($3, $1, $2, 'floor_plan', 'a.pdf', \
         $4, 'application/pdf', 1, $3, now())), \
         given AS (INSERT INTO properties.authorizations (id, workspace_id, property_id, \
         action_id, purpose, given_to, is_exclusive, starts_on, file_name, storage_key, \
         content_type, size_bytes, sent_at, registered_by_member_id, created_at) VALUES ($3, $1, \
         $2, $3, 'sale', 'Corretora Inventada', false, '2026-01-01', 'a.pdf', $5, \
         'application/pdf', 1, now(), $3, now())) \
         INSERT INTO properties.authorization_signers VALUES ($1, $3, $6)",
    )
    .bind(workspace_id)
    .bind(id)
    .bind(file)
    .bind(&keys[1])
    .bind(&keys[2])
    .bind(contact)
    .execute(&pool)
    .await
    .unwrap();
    let storage: Arc<dyn Storage> = Arc::new(InMemoryStorage::default());
    for key in &keys {
        let put = storage.put(workspace_id, key, PDF.to_vec(), "application/pdf");
        put.await.unwrap();
    }
    let fields = [
        ("reason", b"A pessoa pediu".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let (status, answer) = ask_to_erase(&router, &of_ana, contact, &fields).await;
    assert_eq!(status, 201, "{answer}");
    days_later_with(&app, storage.clone(), 6).await;

    let left: (Option<String>, bool, i64) = sqlx::query_as(
        "SELECT street, anonymized_at IS NOT NULL, (SELECT count(*) FROM properties.photos) \
         + (SELECT count(*) FROM properties.documents) \
         + (SELECT count(*) FROM properties.authorizations) \
         FROM properties.properties WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(left, (None, true, 0));
    for key in &keys {
        assert_eq!(
            storage.read(workspace_id, key).await.unwrap(),
            None,
            "{key}"
        );
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_request_for_one_item_never_becomes_one_for_the_whole_customer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let profession = json!({ "profession": "Inventora" });
    let uri = format!("/api/contacts/{contact}");
    super::owner_notices::edit(&router, &of_bia, &uri, profession).await;
    let upload = format!("/api/contact-documents?contact_id={contact}&kind=identity");
    let kind = "application/octet-stream";
    let (status, answer) = send_bytes(&router, &of_bia, &upload, kind, PDF.to_vec()).await;
    assert_eq!(status, 201, "{answer}");
    let document = id_of(&answer).to_string();
    let password = PASSWORD.as_bytes();
    let ask = async |name: &str, value: &str| {
        let fields = [
            ("reason", b"A pessoa pediu".as_slice()),
            ("current_password", password),
            (name, value.as_bytes()),
        ];
        ask_to_erase(&router, &of_ana, contact, &fields).await
    };
    for (name, value) in [
        ("bloco", "profession"),
        ("document_id", "x"),
        ("block", "x"),
    ] {
        let (status, answer) = ask(name, value).await;
        let field = &answer["error"]["field"];
        assert_eq!((status, field), (422, &json!("target")), "{name}");
    }
    for (name, value) in [("block", "profession"), ("document_id", &document)] {
        let (status, answer) = ask(name, value).await;
        assert_eq!(status, 201, "{answer}");
        let (_, listed) = get_as(&router, &of_ana, "/api/erasure-requests").await;
        let shown = &listed["data"][0];
        assert_eq!(shown["id"], json!(id_of(&answer)));
        let other = if name == "block" {
            "document_id"
        } else {
            "block"
        };
        assert_eq!((&shown[name], &shown[other]), (&json!(value), &Value::Null));
    }
    days_later(&app, 30).await;
    let (_, read) = get_as(&router, &of_bia, &uri).await;
    assert_eq!(read["data"]["name"], "Cliente da Bia");
    assert_eq!(read["data"]["profession"], Value::Null);
    let files = format!("/api/contact-documents?contact_id={contact}");
    let (_, files) = get_as(&router, &of_bia, &files).await;
    assert_eq!(files["data"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn removing_the_customer_of_a_broker_never_skips_the_request_to_erase(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let of_house = register(&router, &of_bia, "Da casa", Some("agency")).await;
    for id in [of_house, contact] {
        let uri = format!("/api/contacts/{id}");
        let (status, answer) = call(&router, &of_bia, "DELETE", &uri, Value::Null).await;
        assert_eq!(status, 200, "{answer}");
    }

    let uri = format!("/api/contacts/{contact}");
    let name = json!({ "name": "Cliente da Bia" });
    let list = "/api/contacts/removed";
    for (method, uri) in [
        ("GET", list.to_string()),
        ("POST", format!("{uri}/exports")),
        ("GET", format!("{uri}/anonymize")),
        ("POST", format!("{uri}/anonymize")),
    ] {
        let (status, _) = call(&router, &of_bia, method, &uri, name.clone()).await;
        assert_eq!(status, 403, "{method} {uri}");
    }
    let (_, listed) = get_as(&router, &of_ana, list).await;
    let removed = listed["data"].as_array().unwrap().iter();
    let removed: Vec<_> = removed
        .map(|row| (row["id"].clone(), row["takes_a_request"].clone()))
        .collect();
    let expected = [
        (json!(contact), json!(true)),
        (json!(of_house), json!(false)),
    ];
    assert_eq!(removed, expected);
    let has_open_request = async || {
        let (_, listed) = get_as(&router, &of_ana, list).await;
        listed["data"][0]["has_open_request"].clone()
    };
    assert_eq!(has_open_request().await, false);

    let exports = format!("{uri}/exports");
    let (status, export) = call(&router, &of_ana, "POST", &exports, Value::Null).await;
    assert_eq!(status, 200, "{export}");
    let told = async || {
        let (_, notices) = get_as(&router, &of_bia, "/api/owner-notices").await;
        notices["data"][0].clone()
    };
    let notice = told().await;
    assert_eq!(notice["kind"], "contact_exported", "{notice}");
    assert_eq!(notice["about"]["contact_name"], "Cliente da Bia");
    assert_eq!(notice["about"]["is_contact_removed"], true);

    let anonymize = format!("{uri}/anonymize");
    let (status, answer) = call(&router, &of_ana, "POST", &anonymize, name).await;
    assert_eq!((status, &answer["error"]["code"]), (409, &json!("refused")));
    let (_, preview) = get_as(&router, &of_ana, &anonymize).await;
    assert!(preview["data"]["contest_until"].is_string(), "{preview}");

    let reason: (&str, &[u8]) = ("reason", b"A pessoa pediu");
    let password: (&str, &[u8]) = ("current_password", PASSWORD.as_bytes());
    let fields = [reason, password, ("file", PDF)];
    let (status, _) = ask_to_erase(&router, &of_ana, of_house, &fields).await;
    assert_eq!(status, 409, "nobody to wait for");
    let mark = async |column: &str, value: &str| {
        let sql = format!("UPDATE customers.contacts SET {column} = {value} WHERE id = $1");
        let sql = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(contact);
        sql.execute(&pool).await.unwrap();
    };
    for (column, value) in [
        ("merged_into_id", format!("'{of_house}'")),
        ("anonymized_at", "now()".to_string()),
    ] {
        mark(column, &value).await;
        let (status, _) = ask_to_erase(&router, &of_ana, contact, &fields).await;
        assert_eq!(status, 404, "{column}");
        mark(column, "NULL").await;
    }

    let is_erased = async || -> bool {
        sqlx::query_scalar("SELECT anonymized_at IS NOT NULL FROM customers.contacts WHERE id = $1")
            .bind(contact)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let (status, answer) = ask_to_erase(&router, &of_ana, contact, &[reason, password]).await;
    assert_eq!(status, 201, "{answer}");
    assert_eq!(told().await["kind"], "erasure_requested");
    assert_eq!(has_open_request().await, true);
    let (_, asked) = get_as(&router, &of_bia, "/api/erasure-requests").await;
    let asked = &asked["data"][0];
    assert_eq!(asked["contact_name"], "Cliente da Bia");
    assert_eq!(asked["is_contact_removed"], true);
    let contest = format!("/api/erasure-requests/{}/contest", id_of(&answer));
    let why = json!({ "reason": "Ela ainda quer comprar", "is_attached": false });
    let (status, answer) = call(&router, &of_bia, "POST", &contest, why).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(has_open_request().await, true, "contested is still open");
    days_later(&app, 30).await;
    assert_eq!(told().await["kind"], "erasure_fallen");
    assert_eq!(has_open_request().await, false);
    assert!(
        !is_erased().await,
        "contested, and nobody attached the file"
    );

    let (status, answer) = ask_to_erase(&router, &of_ana, contact, &fields).await;
    assert_eq!(status, 201, "{answer}");
    days_later(&app, 4).await;
    assert!(!is_erased().await, "the days to contest are running");
    days_later(&app, 6).await;
    assert!(is_erased().await);
}

/// An agency has no page of rentals yet: this is what every registration asks, in its transaction.
#[sqlx::test(migrations = false)]
async fn only_who_manages_and_did_not_bring_the_customer_rents_to_who_asked_to_be_erased(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    sqlx::query("UPDATE auth.members SET role = 'admin' WHERE user_id = $1")
        .bind(caio.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let of_the_broker = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let of_the_admin = closing_questions::complete(&router, &of_caio, "52998224725").await;
    let holds = async |person: &Person, contact: Uuid| {
        let actor = renting(&pool, workspace_id, person).await;
        let mut tx = app.begin().await.unwrap();
        customers::hold_for_rental(&mut tx, &actor, &[contact], &[]).await
    };
    for (person, contact) in [(&bia, of_the_broker), (&caio, of_the_admin)] {
        let held = holds(person, contact).await.unwrap();
        assert!(!held[0].is_asked_to_be_erased, "nobody asked");
    }

    let whole = [
        ("reason", b"A pessoa pediu".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let one_item = [whole[0], whole[1], ("block", b"address".as_slice())];
    let mut requests = Vec::new();
    for (contact, fields) in [(of_the_broker, &whole[..]), (of_the_admin, &one_item[..])] {
        let (status, answer) = ask_to_erase(&router, &of_ana, contact, fields).await;
        assert_eq!(status, 201, "{answer}");
        requests.push(id_of(&answer));
    }
    for (person, contact, is_refused) in [
        (&bia, of_the_broker, true),
        (&caio, of_the_admin, true),
        (&caio, of_the_broker, false),
        (&ana, of_the_broker, false),
        (&ana, of_the_admin, false),
    ] {
        let held = holds(person, contact).await.unwrap();
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].is_asked_to_be_erased, is_refused, "{held:?}");
    }
    let uri = format!("/api/erasure-requests/{}/cancel", requests[0]);
    let (status, answer) = call(&router, &of_ana, "POST", &uri, Value::Null).await;
    assert_eq!(status, 204, "{answer}");
    let held = holds(&bia, of_the_broker).await.unwrap();
    assert!(!held[0].is_asked_to_be_erased, "not open any more");
}

async fn renting(pool: &PgPool, workspace_id: Uuid, person: &Person) -> Actor {
    let (member_id, role): (Uuid, String) =
        sqlx::query_as("SELECT id, role FROM auth.members WHERE user_id = $1")
            .bind(person.user_id)
            .fetch_one(pool)
            .await
            .unwrap();
    let mut permissions = vec!["customer:read".to_owned()];
    if role != "broker" {
        permissions.push("customer:read_all".to_owned());
    }
    Actor::new(person.user_id, workspace_id, permissions, Channel::Web).in_agency(member_id)
}

/// The first one to hold the customer is saved, and the other one is refused.
#[sqlx::test(migrations = false)]
async fn a_rental_and_a_request_to_erase_at_the_same_time_are_never_both_saved(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let actor = renting(&pool, workspace_id, &bia).await;
    let fields = [
        ("reason", b"A pessoa pediu".as_slice()),
        ("current_password", PASSWORD.as_bytes()),
    ];
    for is_rental_first in [true, false] {
        let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
        let property = property_of(&pool, workspace_id, &[]).await;
        let mut rental = pool.begin().await.unwrap();
        if is_rental_first {
            let held = customers::hold_for_rental(&mut rental, &actor, &[contact], &[]).await;
            assert!(!held.unwrap()[0].is_asked_to_be_erased);
            rent(&mut *rental, workspace_id, property, contact).await;
            let saves = async {
                wait_for_locks(&pool, 1).await;
                rental.commit().await.unwrap();
            };
            let asks = ask_to_erase(&router, &of_ana, contact, &fields);
            let ((status, answer), ()) = tokio::join!(asks, saves);
            assert_eq!(status, 409, "{answer}");
            let message = answer["error"]["message"].as_str().unwrap();
            assert!(
                message
                    .ends_with("Os dados dela só podem ser apagados depois que a locação acabar."),
                "{message}"
            );
            continue;
        }
        // The request holds the customer, and stops at the property they own.
        let owned = property_of(&pool, workspace_id, &[contact]).await;
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM properties.properties WHERE id = $1 FOR UPDATE")
            .bind(owned)
            .execute(&mut *held)
            .await
            .unwrap();
        let rents = async {
            wait_for_locks(&pool, 1).await;
            customers::hold_for_rental(&mut rental, &actor, &[contact], &[]).await
        };
        let goes_on = async {
            wait_for_locks(&pool, 2).await;
            held.commit().await.unwrap();
        };
        let asks = ask_to_erase(&router, &of_ana, contact, &fields);
        let ((status, answer), rented, ()) = tokio::join!(asks, rents, goes_on);
        assert_eq!(status, 201, "{answer}");
        assert!(rented.unwrap()[0].is_asked_to_be_erased);
    }
}

/// The property may be of a captor that the person does not see: nothing tells a rental from an ownership.
#[sqlx::test(migrations = false)]
async fn who_removes_a_customer_does_not_learn_which_property_keeps_them(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let of_the_broker = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let of_the_agency = register(&router, &of_ana, "Cliente da Ana", Some("agency")).await;
    let remove = async |session: &str, contact: Uuid| {
        let uri = format!("/api/contacts/{contact}");
        call(&router, session, "DELETE", &uri, Value::Null).await
    };
    let mut told = Vec::new();
    for is_rental in [true, false] {
        for contact in [of_the_broker, of_the_agency] {
            match is_rental {
                true => rental_of(&pool, workspace_id, contact).await,
                false => {
                    property_of(&pool, workspace_id, &[contact]).await;
                }
            }
        }
        told.push(remove(&of_bia, of_the_broker).await);
        let whole = remove(&of_ana, of_the_agency).await;
        assert_eq!(whole.0, 409, "{}", whole.1);
        let expected = ["proprietário de um imóvel", "locação em vigor"];
        let message = whole.1["error"]["message"].as_str().unwrap();
        assert!(
            message.contains(expected[usize::from(is_rental)]),
            "{message}"
        );
        for table in ["rentals", "owners"] {
            let erased = format!("DELETE FROM properties.{table}");
            let erased = sqlx::query(sqlx::AssertSqlSafe(erased));
            erased.execute(&pool).await.unwrap();
        }
    }
    assert_eq!(told[0], told[1]);
    assert_eq!(told[0].0, 409, "{}", told[0].1);
    assert_eq!(
        told[0].1["error"]["message"],
        "Este cliente não pode ser removido agora. Fale com o titular ou um administrador da conta."
    );
    assert_eq!(remove(&of_bia, of_the_broker).await.0, 200);
    app.close().await;
}
