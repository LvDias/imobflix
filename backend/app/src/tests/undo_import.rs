use super::commissions::business_book;
use super::*;

/// With the role of the API in the database, and off as it goes to production.
#[sqlx::test(migrations = false)]
async fn an_import_made_while_it_is_off_is_undone_once_on(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let on = router(app.clone());
    let config = AuthConfig {
        undo_import_enabled: false,
        ..auth_config()
    };
    let off = properties::configured(&app, config);
    let session = Person::ana(&pool).await.sign_in(&on).await;
    let (book, income) = business_book(&on, &session).await;
    let of_book = format!("/api/finance/books/{}", book.as_str().unwrap());
    let uri = format!("{of_book}/accounts");
    let (status, account) = call(&on, &session, "POST", &uri, json!({ "name": "Conta" })).await;
    assert!((200..300).contains(&status), "{account}");

    let ofx = "OFXHEADER:100\n<OFX><STMTTRN><DTPOSTED>20261222<TRNAMT>15.00<FITID>A1\
        <MEMO>Pix inventado</STMTTRN></OFX>";
    let uri = format!(
        "{of_book}/statement-imports?account={}",
        account["data"]["id"].as_str().unwrap()
    );
    let request = Request::post(&uri)
        .header("content-type", "application/octet-stream")
        .header("sec-fetch-site", "same-origin")
        .header("cookie", &session)
        .body(Body::from(ofx))
        .unwrap();
    let response = off.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let sent: Value = serde_json::from_slice(&bytes).unwrap();
    let id = sent["data"]["import"]["id"].as_str().unwrap();
    let uri = format!("{of_book}/statement-imports/{id}/confirmation");
    let line = json!({ "number": 1, "situation": "new", "category": income });
    let (status, done) = call(&off, &session, "POST", &uri, json!({ "lines": [line] })).await;
    assert_eq!(status, 200, "{done}");

    let list = format!("{of_book}/confirmed-imports");
    let one = format!("{list}/{id}");
    let undoing = format!("{one}/undoing");
    for (method, uri) in [("GET", &list), ("GET", &one), ("POST", &undoing)] {
        let (status, answer) = call(&off, &session, method, uri, Value::Null).await;
        assert_eq!(status, 404, "off: {method} {uri} {answer}");
        let (status, answer) = call(&on, &session, method, uri, Value::Null).await;
        assert_eq!(status, 200, "{method} {uri} {answer}");
    }
    let statuses: Vec<String> = sqlx::query_scalar("SELECT status FROM finance.entries")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(statuses, ["cancelled"]);

    for (router, shown) in [(&on, json!(true)), (&off, Value::Null)] {
        let (status, me) = get_as(router, &session, "/api/me").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(me["data"]["undo_import_enabled"], shown);
    }
    app.close().await;
}
