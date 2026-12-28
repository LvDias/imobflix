use super::customer_ownership::{agency, member_of, register};
use super::*;
use axum::Extension;

const HIDDEN: &str = "A indicação deste cliente já foi registrada e você não pode mudar. Fale com o titular ou um administrador da conta.";

pub(super) fn switched(
    app: &PgPool,
    departures: DepartureSwitches,
    referrals_enabled: bool,
) -> Router {
    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let context = CustomersContext {
        departures,
        referrals_enabled,
        ..customers_context(app, &auth)
    };
    showing_the_active_account(http::router(
        app.clone(),
        auth,
        context,
        assistant_on(),
        roomy(),
        UploadLimits::default(),
        BodyLimits::default(),
    ))
}

/// Each one is turned on and off alone: what depends on the other stays as it was.
#[sqlx::test(migrations = false)]
async fn the_referrals_and_the_departures_are_turned_on_apart(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let plain = router(app.clone());
    let (_, [_, bia, _]) = agency(&pool).await;
    let session = bia.sign_in(&plain).await;
    let contact = register(&plain, &session, "Cliente que vai", Some("me")).await;
    for is_leaving in [false, true] {
        for has_referrals in [false, true] {
            let departures = DepartureSwitches {
                packages: is_leaving,
                originals: is_leaving,
                waits: is_leaving,
            };
            let router = switched(&app, departures, has_referrals);
            let case = format!("departures {is_leaving}, referrals {has_referrals}");
            let uri = format!("/api/contacts/{contact}/referral");
            let (status, _) = get_as(&router, &session, &uri).await;
            assert_eq!(status, if has_referrals { 200 } else { 404 }, "{case}");
            for path in ["", &format!("/customers/{contact}")] {
                let uri = format!("/api/departure-preview{path}");
                let (_, shown) = get_as(&router, &session, &uri).await;
                let told = shown["data"].get("has_referrals");
                assert_eq!(told, has_referrals.then_some(&json!(true)), "{case}");
                let days = if is_leaving { json!(30) } else { Value::Null };
                assert_eq!(shown["data"]["agency_copy_days"], days, "{case}");
            }
            let (_, shown) = get_as(&router, &session, "/api/departure-preview").await;
            assert_eq!(shown["data"]["is_delivery_paused"], !is_leaving, "{case}");
        }
    }
    app.close().await;
}

fn by(referrer: Uuid) -> Value {
    json!({ "referrer_id": referrer, "note": "Vizinha dela" })
}

#[sqlx::test(migrations = false)]
async fn nothing_of_the_referrals_is_there_while_they_are_off(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let on = router(app.clone());
    let session = ana.sign_in(&on).await;
    let rosa = register(&on, &session, "Rosa Indica", None).await;
    let davi = register(&on, &session, "Davi Chega", None).await;
    let uri = format!("/api/contacts/{davi}/referral");
    assert_eq!(call(&on, &session, "PUT", &uri, by(rosa)).await.0, 204);
    let list = "/api/contacts?referrals=made";
    let (_, shown) = get_as(&on, &session, &format!("/api/contacts/{davi}")).await;
    assert_eq!(shown["data"]["has_referrals"], true);
    let (_, found) = get_as(&on, &session, list).await;
    assert_eq!(found["has_referrals"], true);
    assert_eq!(found["meta"]["total"], 1);
    assert_eq!(found["data"][0]["id"], json!(rosa));

    let off = switched(&app, DepartureSwitches::default(), false);
    for (router, told) in [(&on, Some(&json!(true))), (&off, None)] {
        let body = json!({ "name": "Rui Novo", "whatsapp": "62999990077" });
        let (status, new) = call(router, &session, "POST", "/api/contacts", body).await;
        assert_eq!((status, new["data"].get("has_referrals")), (201, told));
        let uri = format!("/api/contacts/{}", new["data"]["id"].as_str().unwrap());
        assert_eq!(get_as(router, &session, &uri).await.1["data"], new["data"]);
    }
    for (method, uri, body) in [
        ("GET", uri.clone(), json!({})),
        ("PUT", uri.clone(), by(rosa)),
        (
            "POST",
            format!("{uri}/remove"),
            json!({ "version": 1, "reason": "Engano" }),
        ),
        (
            "PUT",
            format!("{uri}/validity"),
            json!({ "version": 1, "is_valid": true }),
        ),
        (
            "GET",
            format!("/api/contacts/{rosa}/referrals-made"),
            json!({}),
        ),
    ] {
        let (status, answer) = call(&off, &session, method, &uri, body).await;
        assert_eq!(status, 404, "{method} {uri} {answer}");
    }
    let (_, shown) = get_as(&off, &session, &format!("/api/contacts/{davi}")).await;
    assert_eq!(shown["data"].get("has_referrals"), None);
    let (_, listed) = get_as(&off, &session, "/api/contacts").await;
    assert_eq!(
        (listed.get("has_referrals"), &listed["meta"]["total"]),
        (None, &json!(4))
    );
    let (status, refused) = get_as(&off, &session, list).await;
    assert_eq!(status, 422);
    assert_eq!(refused["error"]["field"], "referrals");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_referral_is_recorded_read_changed_and_removed(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rosa = register(&router, &session, "Rosa Indica", None).await;
    let bento = register(&router, &session, "Bento Indica", None).await;
    let davi = register(&router, &session, "Davi Chega", None).await;
    let uri = format!("/api/contacts/{davi}/referral");
    let send = async |method: &str, end: &str, body: Value| {
        call(&router, &session, method, &format!("{uri}{end}"), body).await
    };
    let read = async || get_as(&router, &session, &uri).await.1["data"].clone();
    assert_eq!(read().await, Value::Null);

    assert_eq!(send("PUT", "", by(rosa)).await.0, 204);
    let shown = read().await;
    let recorded_at = shown["details"]["recorded_at"].clone();
    assert!(recorded_at.is_string());
    let expected = json!({ "details": {
        "version": 1, "state": "received", "referrer": { "id": rosa, "name": "Rosa Indica" },
        "note": "Vizinha dela", "invalid_reason": null, "recorded_at": recorded_at,
        "recorded_by": "Pessoa Inventada", "registered_on": null, "is_old": false,
    } });
    assert_eq!(shown, expected);

    let long = json!({ "referrer_id": rosa, "version": 1, "note": "a".repeat(501) });
    let (status, answer) = send("PUT", "", long).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("note")));
    let change = json!({ "referrer_id": bento, "version": 1 });
    let (status, answer) = send("PUT", "", change).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("reason")));
    let change = json!({ "referrer_id": bento, "version": 1, "reason": "Disse o nome errado" });
    assert_eq!(send("PUT", "", change.clone()).await.0, 204);
    let (status, answer) = send("PUT", "", change).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (409, &json!("conflict"))
    );

    let mark = json!({ "version": 2, "is_valid": false });
    let (status, answer) = send("PUT", "/validity", mark).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("reason")));
    let mark = json!({ "version": 2, "is_valid": false, "reason": "Já era cliente" });
    assert_eq!(send("PUT", "/validity", mark).await.0, 204);
    let (_, made) = get_as(
        &router,
        &session,
        &format!("/api/contacts/{bento}/referrals-made"),
    )
    .await;
    assert_eq!(made["data"][0]["name"], "Davi Chega");
    assert_eq!(made["data"][0]["state"], "invalid");
    assert_eq!(
        (&made["succeeded"], &made["meta"]["total"]),
        (&json!(0), &json!(1))
    );

    // The first date stays, and what was said of the one before does not go to the other.
    let change = json!({ "referrer_id": rosa, "version": 3, "reason": "Era ela mesma" });
    assert_eq!(send("PUT", "", change).await.0, 204);
    let shown = read().await;
    assert_eq!(shown["details"]["referrer"]["id"], json!(rosa), "{shown}");
    assert_eq!(shown["details"]["recorded_at"], recorded_at);
    assert_eq!(shown["details"]["invalid_reason"], Value::Null);
    assert_ne!(shown["state"], "invalid");

    let (status, answer) = send("POST", "/remove", json!({ "version": 4 })).await;
    assert_eq!((status, &answer["error"]["field"]), (422, &json!("reason")));
    let removal = json!({ "version": 4, "reason": "Engano" });
    assert_eq!(send("POST", "/remove", removal).await.0, 204);
    assert_eq!(read().await, Value::Null);

    let (_, timeline) = get_as(&router, &session, &format!("/api/contacts/{davi}/timeline")).await;
    let timeline = timeline["data"].to_string();
    assert_eq!(timeline.matches("referral_changed").count(), 2);
    assert!(timeline.contains("referral_removed"));
    dispatch_all(&pool).await;
    let audit: String =
        sqlx::query_scalar("SELECT string_agg(changes::text, ' ') FROM audit.records")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(audit.contains(&bento.to_string()));
    for typed in ["Vizinha", "errado", "Engano", "Já era", "mesma", "Indica"] {
        assert!(
            !timeline.contains(typed) && !audit.contains(typed),
            "{typed} {timeline} {audit}"
        );
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn restoring_either_customer_brings_the_referral_back_as_it_was(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rosa = register(&router, &session, "Rosa Indica", None).await;
    let davi = register(&router, &session, "Davi Chega", None).await;
    let uri = format!("/api/contacts/{davi}/referral");
    let send = async |method: &str, uri: &str, body: Value| {
        call(&router, &session, method, uri, body).await.0
    };
    let read = async || get_as(&router, &session, &uri).await;
    assert_eq!(send("PUT", &uri, by(rosa)).await, 204);
    let before = read().await;

    for (customer, without) in [(rosa, 200), (davi, 404)] {
        let record = format!("/api/contacts/{customer}");
        assert_eq!(send("DELETE", &record, Value::Null).await, 200);
        let (status, removed) = read().await;
        assert_eq!(status, without);
        assert_eq!(removed["data"]["details"]["referrer"]["id"], Value::Null);
        let restored = send("POST", &format!("{record}/restoration"), Value::Null).await;
        assert_eq!(restored, 204);
        assert_eq!(read().await, before);
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_referral_follows_the_role_and_stays_in_its_account(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let session = Person::ana(&pool).await.sign_in(&router).await;
    let rosa = register(&router, &session, "Rosa Indica", None).await;
    let davi = register(&router, &session, "Davi Chega", None).await;
    let uri = format!("/api/contacts/{davi}/referral");
    assert_eq!(call(&router, &session, "PUT", &uri, by(rosa)).await.0, 204);
    let requests = [
        ("GET", uri.clone(), json!({})),
        (
            "PUT",
            uri.clone(),
            json!({ "referrer_id": rosa, "version": 1 }),
        ),
        (
            "POST",
            format!("{uri}/remove"),
            json!({ "version": 1, "reason": "Engano" }),
        ),
        (
            "PUT",
            format!("{uri}/validity"),
            json!({ "version": 1, "is_valid": false, "reason": "Não" }),
        ),
        (
            "GET",
            format!("/api/contacts/{rosa}/referrals-made"),
            json!({}),
        ),
    ];
    let bia = Person::bia(&pool, "owner").await;
    let of_bia = bia.sign_in(&router).await;
    for (role, expected) in [
        ("owner", 404),
        ("admin", 404),
        ("broker", 404),
        ("finance", 403),
    ] {
        sqlx::query("UPDATE auth.members SET role = $2 WHERE user_id = $1")
            .bind(bia.user_id)
            .bind(role)
            .execute(&pool)
            .await
            .unwrap();
        for (method, uri, body) in &requests {
            let (status, answer) = call(&router, &of_bia, method, uri, body.clone()).await;
            assert_eq!(status, expected, "{role} {method} {uri} {answer}");
        }
        let (status, found) = get_as(&router, &of_bia, "/api/contacts?referrals=made").await;
        match role {
            "finance" => assert_eq!(status, 403),
            _ => assert_eq!(found["meta"]["total"], 0, "{found}"),
        }
    }
    let (_, untouched) = get_as(&router, &session, &uri).await;
    assert_eq!(untouched["data"]["details"]["version"], 1);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_broker_who_does_not_see_who_referred_is_told_nothing_about_them(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let rosa = register(&router, &of_caio, "Rosa do Caio", Some("me")).await;
    let davi = register(&router, &of_bia, "Davi da Bia", Some("me")).await;
    let uri = format!("/api/contacts/{davi}/referral");
    let (status, refused) = call(&router, &of_bia, "PUT", &uri, by(rosa)).await;
    assert_eq!(
        (status, &refused["error"]["field"]),
        (422, &json!("referrer_id"))
    );
    let nobody = call(&router, &of_bia, "PUT", &uri, by(Uuid::now_v7())).await;
    assert_eq!(nobody, (422, refused));
    assert_eq!(call(&router, &of_ana, "PUT", &uri, by(rosa)).await.0, 204);

    let (_, shown) = get_as(&router, &of_bia, &uri).await;
    assert_eq!(shown, json!({ "data": { "details": null } }));
    let (status, answer) = call(&router, &of_bia, "PUT", &uri, by(davi)).await;
    assert_eq!((status, &answer["error"]["message"]), (409, &json!(HIDDEN)));
    let (_, shown) = get_as(&router, &of_ana, &uri).await;
    assert_eq!(shown["data"]["details"]["referrer"]["name"], "Rosa do Caio");

    // The broker of who referred learns neither the customer nor that there is one.
    let (_, made) = get_as(
        &router,
        &of_caio,
        &format!("/api/contacts/{rosa}/referrals-made"),
    )
    .await;
    assert_eq!(
        (&made["data"], &made["meta"]["total"]),
        (&json!([]), &json!(0))
    );
    let filter = "/api/contacts?referrals=made";
    assert_eq!(
        get_as(&router, &of_caio, filter).await.1["meta"]["total"],
        0
    );
    assert_eq!(get_as(&router, &of_ana, filter).await.1["meta"]["total"], 1);

    // Nor does the referral move with either of them when the customer is seen by the other one.
    let caio_id = member_of(&pool, &caio).await;
    sqlx::query("UPDATE customers.contacts SET assignee_member_id = $2 WHERE id = $1")
        .bind(davi)
        .bind(caio_id)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        get_as(&router, &of_caio, filter).await.1["meta"]["total"],
        1
    );
    let (_, shown) = get_as(&router, &of_caio, &uri).await;
    assert_eq!(shown["data"]["details"]["referrer"]["id"], json!(rosa));
    app.close().await;
}

/// The chat reads the customer and the history, and neither says that there is a referral.
#[sqlx::test(migrations = false)]
async fn the_chat_does_not_learn_of_the_referrals(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let rosa = register(&router, &session, "Rosa Indica", None).await;
    let davi = register(&router, &session, "Davi Chega", None).await;
    let uri = format!("/api/contacts/{davi}/referral");
    assert_eq!(call(&router, &session, "PUT", &uri, by(rosa)).await.0, 204);
    let removal = json!({ "version": 1, "reason": "Engano" });
    assert_eq!(
        call(&router, &session, "POST", &format!("{uri}/remove"), removal)
            .await
            .0,
        204
    );
    assert_eq!(call(&router, &session, "PUT", &uri, by(rosa)).await.0, 204);

    let permissions = ["customer:read", "customer:read_all"].map(String::from);
    let actor = Actor::new(
        ana.user_id,
        ana.workspace_id,
        permissions.to_vec(),
        Channel::Assistant,
    );
    let chat = assistant_reading::api(&app).layer(Extension(actor));
    for uri in [
        format!("/api/contacts/{davi}"),
        format!("/api/contacts/{davi}/timeline"),
        "/api/contacts".to_string(),
    ] {
        let (status, answer) = get_as(&chat, "", &uri).await;
        assert_eq!(status, 200, "{uri} {answer}");
        assert!(!answer.to_string().contains("referral"), "{uri} {answer}");
    }
    let (status, _) = get_as(&chat, "", "/api/contacts?referrals=made").await;
    assert_eq!(status, 422);
    let (status, _) = get_as(&chat, "", &uri).await;
    assert_eq!(status, 403);
    let (_, timeline) = get_as(&router, &session, &format!("/api/contacts/{davi}/timeline")).await;
    assert!(timeline.to_string().contains("referral_removed"));
    app.close().await;
}
