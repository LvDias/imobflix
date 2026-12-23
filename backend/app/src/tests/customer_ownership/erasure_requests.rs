use super::*;

const PDF: &[u8] = b"%PDF-1.7 pedido inventado";

async fn send_bytes(
    router: &Router,
    session: &str,
    uri: &str,
    content_type: &str,
    body: Vec<u8>,
) -> (u16, Value) {
    let request = Request::post(uri)
        .header("content-type", content_type)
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

pub(super) async fn ask_to_erase(
    router: &Router,
    session: &str,
    contact: Uuid,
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
    let uri = format!("/api/contacts/{contact}/erasure-requests");
    let kind = "multipart/form-data; boundary=limit";
    send_bytes(router, session, &uri, kind, body).await
}

pub(super) async fn days_later(pool: &PgPool, days: i64) {
    let auth = auth_context(
        pool.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let context = customers_context(pool, &auth);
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
    let why = json!({ "reason": "Ela ainda quer comprar" });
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
    let kind = "application/octet-stream";
    for (session, status) in [(&of_bia, 403), (&of_ana, 204), (&of_ana, 409)] {
        let (answered, answer) = send_bytes(&router, session, &uri, kind, PDF.to_vec()).await;
        assert_eq!(answered, status, "{answer}");
    }
    let uri = format!("/api/erasure-requests/{request}/cancel");
    let (status, _) = call(&router, &of_ana, "POST", &uri, Value::Null).await;
    assert_eq!(status, 204);
    days_later(&app, 30).await;
    let uri = format!("/api/contacts/{contact}");
    assert_eq!(get_as(&router, &of_ana, &uri).await.0, 200);
}
