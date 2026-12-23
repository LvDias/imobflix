use super::assistant_locks::contexts;
use super::*;

const URI: &str = "/api/assistant";

#[sqlx::test(migrations = false)]
async fn the_owner_turns_the_chat_on_for_one_account_and_each_person_accepts(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let web = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let sessions = [ana.sign_in(&web).await, bia.sign_in(&web).await];
    let read = async |session: &str| get_as(&web, session, URI).await.1["data"].clone();
    let off = json!({ "status": "off", "text_version": 1, "accepted": false, "can_manage": true });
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

    let accepted =
        json!({ "status": "on", "text_version": 1, "accepted": true, "can_manage": true });
    assert_eq!(read(&sessions[0]).await, accepted);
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
    assert_eq!(
        get_as(&web, &admin, URI).await.1["data"]["can_manage"],
        false
    );

    let (auth, customers) = contexts(&pool);
    let without_the_key = http::router(pool.clone(), auth, customers, None);
    let without_the_key = showing_the_active_account(without_the_key);
    let acceptances = format!("{URI}/acceptances");
    for (method, uri, body) in [
        ("GET", URI, json!({})),
        ("PUT", URI, on),
        ("POST", acceptances.as_str(), json!({ "text_version": 1 })),
    ] {
        let (status, _) = call(&without_the_key, &admin, method, uri, body).await;
        assert_eq!(status, 404, "{method} {uri}");
    }
}
