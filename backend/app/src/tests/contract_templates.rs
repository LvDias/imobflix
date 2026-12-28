use super::customer_ownership::agency;
use super::*;

const URI: &str = "/api/contract-templates";

fn sale(action_id: Uuid) -> Value {
    json!({
        "action_id": action_id,
        "name": " Venda reservada ",
        "kind": "contract",
        "text": "Vendedor reservado: {vendedor}\n\n<b>{valor}</b>",
    })
}

async fn rows(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_template_is_saved_once_changed_by_version_and_removed_with_its_text(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let send =
        async |method: &str, uri: &str, body| call(&router, &session, method, uri, body).await;

    assert_eq!(
        send("GET", URI, json!({})).await,
        (200, json!({ "data": [] }))
    );
    let action_id = Uuid::now_v7();
    let (first, again) = tokio::join!(
        send("POST", URI, sale(action_id)),
        send("POST", URI, sale(action_id))
    );
    assert_eq!(first.0, 201, "{}", first.1);
    assert_eq!(first, again);
    let id = first.1["data"]["id"].as_str().unwrap().to_string();
    let one = format!("{URI}/{id}");
    let saved = json!({ "data": {
        "id": id,
        "version": 1,
        "name": "Venda reservada",
        "kind": "contract",
        "text": "Vendedor reservado: {vendedor}\n\n<b>{valor}</b>",
    } });
    assert_eq!(send("GET", &one, json!({})).await, (200, saved));
    let listed = json!({ "data": [{ "id": id, "name": "Venda reservada", "kind": "contract" }] });
    assert_eq!(send("GET", URI, json!({})).await, (200, listed));

    let change = |version: i64, text: &str| json!({ "version": version, "name": "Venda reservada", "kind": "authorization", "text": text });
    let (one_answer, other_answer) = tokio::join!(
        send("PUT", &one, change(1, "Mudança reservada")),
        send("PUT", &one, change(1, "Mudança reservada"))
    );
    assert_eq!(one_answer.0, 200, "{}", one_answer.1);
    assert_eq!(one_answer, other_answer);
    assert_eq!(one_answer.1["data"]["version"], 2);
    let (status, refused) = send("PUT", &one, change(1, "De outra pessoa")).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (409, &json!("conflict"))
    );
    let (_, now) = send("GET", &one, json!({})).await;
    assert_eq!(now["data"]["text"], "Mudança reservada");

    for (body, field) in [
        (json!({ "name": "" }), "name"),
        (json!({ "name": "n".repeat(81) }), "name"),
        (json!({ "text": " \n" }), "text"),
        (json!({ "text": "ç".repeat(30_001) }), "text"),
        (json!({ "kind": "lease" }), "kind"),
    ] {
        let mut wrong = sale(Uuid::now_v7());
        for (name, value) in body.as_object().unwrap() {
            wrong[name] = value.clone();
        }
        let (status, answer) = send("POST", URI, wrong).await;
        assert_eq!(status, 422, "{answer}");
        assert_eq!(answer["error"]["field"], field, "{answer}");
    }
    let mut longest = sale(Uuid::now_v7());
    longest["text"] = json!("ç".repeat(30_000));
    let (status, answer) = send("POST", URI, longest).await;
    assert_eq!(status, 201, "{answer}");

    assert_eq!(send("DELETE", &one, json!({})).await.0, 200);
    assert_eq!(send("DELETE", &one, json!({})).await.0, 404);
    assert_eq!(send("GET", &one, json!({})).await.0, 404);
    assert_eq!(send("POST", URI, sale(action_id)).await.0, 404);
    let emptied = "SELECT count(*) FROM customers.contract_templates \
                   WHERE deleted_at IS NOT NULL AND name = '' AND text = ''";
    assert_eq!(rows(&pool, emptied).await, 1);

    let audited =
        "SELECT count(*) FROM kernel.outbox WHERE payload->>'entity' = 'contract_template'";
    assert_eq!(rows(&pool, audited).await, 4);
    dispatch_all(&pool).await;
    let kept = "SELECT count(*) FROM audit.records WHERE entity = 'contract_template'";
    assert_eq!(rows(&pool, kept).await, 4);
    let leaked = "SELECT (SELECT count(*) FROM kernel.outbox o WHERE o::text ~* 'reservad') \
                  + (SELECT count(*) FROM audit.records r WHERE r::text ~* 'reservad')";
    assert_eq!(rows(&pool, leaked).await, 0);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn an_account_never_reaches_the_templates_of_another(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let bia = Person::bia(&pool, "owner").await.sign_in(&router).await;
    let action_id = Uuid::now_v7();
    let (_, of_ana) = call(&router, &ana, "POST", URI, sale(action_id)).await;
    let id = of_ana["data"]["id"].as_str().unwrap();
    let one = format!("{URI}/{id}");
    let change = json!({ "version": 1, "name": "Minha", "kind": "contract", "text": "Meu" });

    let (_, listed) = call(&router, &bia, "GET", URI, json!({})).await;
    assert_eq!(listed, json!({ "data": [] }));
    let nowhere = format!("{URI}/{}", Uuid::now_v7());
    for (method, body) in [("GET", json!({})), ("PUT", change), ("DELETE", json!({}))] {
        let foreign = call(&router, &bia, method, &one, body.clone()).await;
        assert_eq!(foreign.0, 404, "{method}");
        let unknown = call(&router, &bia, method, &nowhere, body).await;
        assert_eq!(foreign, unknown, "{method}");
    }
    let (status, of_bia) = call(&router, &bia, "POST", URI, sale(action_id)).await;
    assert_eq!(status, 201);
    assert_ne!(of_bia["data"]["id"], of_ana["data"]["id"]);
    let (_, still) = call(&router, &ana, "GET", &one, json!({})).await;
    assert_eq!(still, of_ana);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn in_an_agency_the_managers_edit_and_who_attends_only_uses(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let owner = ana.sign_in(&router).await;
    let (status, saved) = call(&router, &owner, "POST", URI, sale(Uuid::now_v7())).await;
    assert_eq!(status, 201, "{saved}");
    let one = format!("{URI}/{}", saved["data"]["id"].as_str().unwrap());
    let member = bia.sign_in(&router).await;
    let mut version = 1;
    for (role, uses, edits) in [
        ("admin", true, true),
        ("broker", true, false),
        ("assistant", true, false),
        ("finance", false, false),
    ] {
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(bia.user_id)
            .execute(&pool)
            .await
            .unwrap();
        for uri in [URI, one.as_str()] {
            let (status, _) = call(&router, &member, "GET", uri, json!({})).await;
            assert_eq!(status, if uses { 200 } else { 403 }, "{role} {uri}");
        }
        let change = json!({ "version": version, "name": role, "kind": "contract", "text": role });
        let (status, _) = call(&router, &member, "PUT", &one, change).await;
        assert_eq!(status, if edits { 200 } else { 403 }, "{role}");
        version += i64::from(edits);
        let (status, created) = call(&router, &member, "POST", URI, sale(Uuid::now_v7())).await;
        assert_eq!(status, if edits { 201 } else { 403 }, "{role}");
        let target = match edits {
            true => format!("{URI}/{}", created["data"]["id"].as_str().unwrap()),
            false => one.clone(),
        };
        let (status, _) = call(&router, &member, "DELETE", &target, json!({})).await;
        assert_eq!(status, if edits { 200 } else { 403 }, "{role}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_templates_exist_only_with_their_switch_and_wait_while_it_is_off(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    for (is_on, total) in [(true, 1), (false, 1), (true, 2)] {
        let config = AuthConfig {
            contract_templates_enabled: is_on,
            ..auth_config()
        };
        let router = properties::configured(&pool, config);
        let session = ana.sign_in(&router).await;
        let (_, me) = get_as(&router, &session, "/api/me").await;
        assert_eq!(me["data"]["contract_templates_enabled"], is_on);
        let sent = call(&router, &session, "POST", URI, sale(Uuid::now_v7())).await;
        assert_eq!(sent.0, if is_on { 201 } else { 404 }, "{}", sent.1);
        let (status, _) = get_as(&router, &session, URI).await;
        assert_eq!(status, if is_on { 200 } else { 404 });
        let saved = "SELECT count(*) FROM customers.contract_templates";
        assert_eq!(rows(&pool, saved).await, total);
    }
}

#[sqlx::test(migrations = false)]
async fn the_extra_fields_count_only_with_the_templates_on(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    for (templates, extra_fields, shown) in [
        (true, true, Some(true)),
        (true, false, None),
        (false, true, None),
    ] {
        let config = AuthConfig {
            contract_templates_enabled: templates,
            contract_extra_fields_enabled: extra_fields,
            ..auth_config()
        };
        let router = properties::configured(&pool, config);
        let session = ana.sign_in(&router).await;
        let (_, me) = get_as(&router, &session, "/api/me").await;
        let field = me["data"].get("contract_extra_fields_enabled");
        assert_eq!(field.and_then(Value::as_bool), shown);
        assert_eq!(field.is_some(), shown.is_some());
    }
}
