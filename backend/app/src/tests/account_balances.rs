use super::commissions::business_book;
use super::*;

/// With the role of the API in the database, and off as it goes to production.
#[sqlx::test(migrations = false)]
async fn the_balance_of_an_account_works_with_the_role_of_the_api_and_only_once_on(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let on = router(app.clone());
    let config = AuthConfig {
        account_balances_enabled: false,
        ..auth_config()
    };
    let off = properties::configured(&app, config);
    let session = Person::ana(&pool).await.sign_in(&on).await;
    let (book, _) = business_book(&on, &session).await;
    let of_book = format!("/api/finance/books/{}", book.as_str().unwrap());
    let mut accounts = Vec::new();
    for name in ["Conta", "Poupança"] {
        let uri = format!("{of_book}/accounts");
        let body = json!({ "name": name });
        let (status, made) = call(&on, &session, "POST", &uri, body).await;
        assert!((200..300).contains(&status), "{made}");
        accounts.push(made["data"]["id"].clone());
    }
    let today = clock::business_date(clock::now());
    let balance = |amount: i64, version: Option<i32>| {
        let uri = format!(
            "accounts/{}/balances/{today}",
            accounts[0].as_str().unwrap()
        );
        let body = json!({ "amount": amount, "version": version });
        (uri, body)
    };
    for (amount, version) in [(1_000, None), (2_000, Some(1))] {
        let (path, body) = balance(amount, version);
        let uri = format!("{of_book}/{path}");
        let (status, answer) = call(&off, &session, "PUT", &uri, body.clone()).await;
        assert_eq!(status, 404, "off: {answer}");
        let (status, answer) = call(&on, &session, "PUT", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
    }
    let uri = format!("{of_book}/account-moves");
    let body = json!({
        "action_id": Uuid::now_v7(), "sender": accounts[0], "receiver": accounts[1],
        "date": today.to_string(), "amount": 300,
    });
    let (status, made) = call(&on, &session, "POST", &uri, body).await;
    assert_eq!(status, 201, "{made}");
    let uri = format!("{uri}/{}", made["data"]["id"].as_str().unwrap());
    let (status, removed) = call(&on, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(status, 200, "{removed}");
    let (path, _) = balance(0, None);
    let uri = format!("{of_book}/{path}?version=2");
    let (status, removed) = call(&on, &session, "DELETE", &uri, Value::Null).await;
    assert_eq!(status, 200, "{removed}");

    for (router, shown) in [(&on, json!(true)), (&off, Value::Null)] {
        let (status, me) = get_as(router, &session, "/api/me").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(me["data"]["account_balances_enabled"], shown);
    }
    app.close().await;
}
