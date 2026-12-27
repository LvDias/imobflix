use super::commissions::business_book;
use super::*;

/// With the role of the API in the database, and off as it goes to production.
#[sqlx::test(migrations = false)]
async fn a_marked_charge_enters_the_book_with_the_role_of_the_api_and_only_once_on(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let on = router(app.clone());
    let config = AuthConfig {
        auto_charges_enabled: false,
        ..auth_config()
    };
    let off = properties::configured(&app, config);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&on).await;
    for (router, shown) in [(&on, json!(true)), (&off, Value::Null)] {
        let (status, me) = get_as(router, &session, "/api/me").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(me["data"]["auto_charges_enabled"], shown);
    }

    let (book, _) = business_book(&on, &session).await;
    let of_book = format!("/api/finance/books/{}", book.as_str().unwrap());
    let (_, catalog) = get_as(&on, &session, &format!("{of_book}/catalog")).await;
    let mut categories = catalog["data"]["categories"].as_array().unwrap().iter();
    let category = categories.find(|category| category["group"] == "expense");
    let (_, listed) = get_as(&on, &session, &format!("{of_book}/charges")).await;
    let today = clock::business_date(clock::now());
    let charge = json!({
        "action_id": Uuid::now_v7(), "name": "Internet", "payment_method": "pix", "amount": 9_990,
        "frequency": "monthly", "due_day": today.day(), "notice_day": today.day(),
        "category": category.unwrap()["id"], "responsible": listed["responsibles"][0]["id"],
        "notify": true, "enters_on_due": true,
    });
    let uri = format!("{of_book}/charges");
    let (status, refused) = call(&off, &session, "POST", &uri, charge.clone()).await;
    assert_eq!(status, 422, "{refused}");
    let (status, made) = call(&on, &session, "POST", &uri, charge).await;
    assert_eq!(status, 201, "{made}");

    let auth = auth_context(
        app.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let finance = FinanceContext::new(app.clone(), Arc::new(AuthFinanceMembers(auth)));
    let run = async || {
        let request = finance::EnterChargesRequest {
            workspace_id: ana.workspace_id,
            today,
        };
        let entering = finance::charge_entering(&finance);
        entering.handle(request).await.unwrap();
    };
    tokio::join!(run(), run());
    let entries = format!("{of_book}/entries");
    let (_, entered) = get_as(&off, &session, &entries).await;
    let entered = entered["data"].as_array().unwrap();
    assert_eq!(entered.len(), 1);
    assert_eq!(entered[0]["status"], "pending");
    assert_eq!(entered[0]["date"], today.to_string());

    let uri = format!("{uri}/{}/end", made["data"]["id"].as_str().unwrap());
    let body = json!({ "version": 2 });
    let (status, ended) = call(&off, &session, "POST", &uri, body).await;
    assert_eq!(status, 200, "{ended}");
    let (_, left) = get_as(&off, &session, &entries).await;
    assert_eq!(left["data"], json!([]));
    app.close().await;
}
