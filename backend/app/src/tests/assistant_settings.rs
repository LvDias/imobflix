use super::assistant_locks::contexts;
use super::*;

const URI: &str = "/api/assistant";
const ON_SCREEN: &str = include_str!("../../../../frontend/features/assistant/text-version.ts");

#[sqlx::test(migrations = false)]
async fn the_owner_turns_the_chat_on_for_one_account_and_each_person_accepts(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let sessions = [ana.sign_in(&web).await, bia.sign_in(&web).await];
    let read = async |session: &str| get_as(&web, session, URI).await.1["data"].clone();
    let off = json!({
        "status": "off", "text_version": 1, "accepted": false, "can_manage": true,
        "has_conversations": false, "enabled_at": null, "enabled_by_name": null,
        "personal_books": { "exists": false, "enabled": false }, "used_percent": 0,
    });
    assert_eq!(read(&sessions[0]).await, off);

    let accept = async || {
        let uri = format!("{URI}/acceptances");
        let text = json!({ "text_version": 1 });
        call(&web, &sessions[0], "POST", &uri, text).await.0
    };
    assert_eq!(accept().await, 409);
    let on = json!({ "enabled": true, "text_version": 1 });
    let (status, answer) = call(&web, &sessions[0], "PUT", URI, on.clone()).await;
    assert_eq!((status, &answer["data"]["status"]), (200, &json!("on")));
    assert_eq!([accept().await, accept().await], [204, 204]);

    let shown = read(&sessions[0]).await;
    assert_eq!(
        (&shown["status"], &shown["accepted"]),
        (&json!("on"), &json!(true))
    );
    assert!(shown["enabled_at"].is_string() && shown["enabled_by_name"].is_string());
    sqlx::query(
        "INSERT INTO assistant.model_calls (id, workspace_id, user_id, answer_id, model, \
         business_day, reserved_micros, started_at) VALUES ($1, $2, $3, $1, 'invented', \
         (now() AT TIME ZONE 'America/Sao_Paulo')::date, 2100000, now())",
    )
    .bind(Uuid::now_v7())
    .bind(ana.workspace_id)
    .bind(ana.user_id)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(read(&sessions[0]).await["used_percent"], 42);
    assert_eq!(read(&sessions[1]).await, off);
    dispatch_all(&app).await;
    let (_, audit) = get_as(&web, &sessions[0], "/api/audit-records").await;
    let entities: Vec<&str> = audit["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["entity"].as_str().unwrap())
        .collect();
    assert_eq!(entities, ["assistant.acceptance", "assistant.settings"]);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn only_the_owner_turns_it_on_and_without_the_key_it_does_not_exist(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let admin = Person::bia(&pool, "admin").await.sign_in(&web).await;
    let on = json!({ "enabled": true, "text_version": 1 });
    let (status, _) = call(&web, &admin, "PUT", URI, on.clone()).await;
    assert_eq!(status, 403);
    let shown = get_as(&web, &admin, URI).await.1["data"].clone();
    assert_eq!(shown["can_manage"], false);
    assert_eq!(shown["used_percent"], Value::Null);

    let (auth, customers) = contexts(&pool);
    let without_the_key = http::router(
        pool.clone(),
        auth,
        customers,
        None,
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    );
    let without_the_key = showing_the_active_account(without_the_key);
    let acceptances = format!("{URI}/acceptances");
    let conversation = format!("{URI}/conversations/{}", Uuid::now_v7());
    for (method, uri, body) in [
        ("GET", URI, json!({})),
        ("PUT", URI, on),
        ("GET", "/api/assistant/conversations?page=x", json!({})),
        ("GET", conversation.as_str(), json!({})),
        ("DELETE", conversation.as_str(), json!({})),
        ("PUT", URI, json!({ "enabled": "x" })),
        (
            "PUT",
            "/api/assistant/personal-books",
            json!({ "enabled": "x" }),
        ),
        ("POST", acceptances.as_str(), json!([])),
        ("POST", "/api/assistant/messages", json!([])),
        ("POST", "/api/assistant/text-improvements", json!([])),
        ("POST", acceptances.as_str(), json!({ "text_version": 1 })),
    ] {
        let (status, _) = call(&without_the_key, &admin, method, uri, body).await;
        assert_eq!(status, 404, "{method} {uri}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_last_choice_of_the_owner_counts_and_a_broker_only_accepts(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let web = router(pool.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "broker").await;
    sqlx::query("UPDATE auth.members SET workspace_id = $1 WHERE user_id = $2")
        .bind(ana.workspace_id)
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let owner = ana.sign_in(&web).await;
    let broker = bia.sign_in(&web).await;
    let state = async || get_as(&web, &broker, URI).await.1["data"].clone();
    let choose = async |session: &str, enabled: bool| {
        let body = json!({ "enabled": enabled, "text_version": 1 });
        call(&web, session, "PUT", URI, body).await.0
    };
    let accept = async || {
        let uri = format!("{URI}/acceptances");
        call(&web, &broker, "POST", &uri, json!({ "text_version": 1 }))
            .await
            .0
    };

    assert_eq!(choose(&broker, true).await, 403);
    for (enabled, status) in [(true, "on"), (false, "off"), (true, "on"), (false, "off")] {
        assert_eq!(choose(&owner, enabled).await, 200);
        assert_eq!(state().await["status"], status);
        if !enabled {
            assert_eq!(accept().await, 409);
        }
    }

    sqlx::query(
        "INSERT INTO assistant.account_choices \
         (id, workspace_id, member_id, enabled, text_version, chosen_at) \
         SELECT $1, workspace_id, member_id, true, 2, now() + interval '1 second' \
         FROM assistant.account_choices LIMIT 1",
    )
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(state().await["status"], "new_text");
    assert_eq!(accept().await, 409);
    sqlx::query("UPDATE assistant.account_choices SET chosen_at = chosen_at - interval '1 hour'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(choose(&owner, true).await, 200);
    let current = state().await;
    assert_eq!(current["status"], "on");
    assert_eq!(current["can_manage"], false);

    let (first, second) = tokio::join!(accept(), accept());
    assert_eq!([first, second], [204, 204]);
    assert_eq!(state().await["accepted"], true);
    let recorded: (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM assistant.person_acceptances), \
         (SELECT count(*) FROM kernel.outbox WHERE payload->>'entity' = 'assistant.acceptance')",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(recorded, (1, 1));

    let version = &current["text_version"];
    let on_screen = format!("assistantTextVersion = {version};");
    assert!(ON_SCREEN.contains(&on_screen), "{on_screen} {ON_SCREEN}");
}

#[sqlx::test(migrations = false)]
async fn only_the_owner_turns_their_personal_books_on_and_no_admin_hears_of_it(pool: PgPool) {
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
    let choose = async |session: &str, enabled: bool| {
        let uri = format!("{URI}/personal-books");
        let (status, answer) =
            call(&web, session, "PUT", &uri, json!({ "enabled": enabled })).await;
        (status, answer["data"]["personal_books"].clone())
    };
    assert_eq!(choose(&owner, true).await.0, 409);
    let on = json!({ "enabled": true, "text_version": 1 });
    assert_eq!(call(&web, &owner, "PUT", URI, on).await.0, 200);
    let book = json!({ "action_id": Uuid::now_v7(), "name": "Particular", "kind": "personal" });
    let (status, _) = call(&web, &owner, "POST", "/api/finance/books", book).await;
    assert_eq!(status, 201);
    for enabled in [true, false, true] {
        assert_eq!(choose(&admin, enabled).await.0, 403);
        let books = json!({ "exists": true, "enabled": enabled });
        assert_eq!(choose(&owner, enabled).await, (200, books));
    }
    let (_, shown) = get_as(&web, &admin, URI).await;
    for hidden in ["enabled_at", "enabled_by_name", "personal_books"] {
        assert_eq!(shown["data"][hidden], Value::Null, "{hidden}");
    }
    for enabled in [false, true] {
        let chat = json!({ "enabled": enabled, "text_version": 1 });
        let (status, answer) = call(&web, &owner, "PUT", URI, chat).await;
        let books = json!({ "exists": true, "enabled": false });
        assert_eq!((status, &answer["data"]["personal_books"]), (200, &books));
    }
    let books = json!({ "exists": true, "enabled": true });
    assert_eq!(choose(&owner, true).await, (200, books));
    dispatch_all(&app).await;
    for (session, records) in [(&owner, 4), (&admin, 0)] {
        let (_, audit) = get_as(&web, session, "/api/audit-records").await;
        let audit = audit["data"].as_array().unwrap().iter();
        let changes = audit.filter(|record| record["entity"] == "finance.assistant_personal_books");
        assert_eq!(changes.count(), records);
    }
    app.close().await;
}
