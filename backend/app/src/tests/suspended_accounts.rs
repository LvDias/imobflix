use super::*;

async fn suspend(pool: &PgPool, workspace_id: Uuid) {
    sqlx::query("UPDATE auth.workspaces SET suspended_at = now() WHERE id = $1")
        .bind(workspace_id)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn every_route_of_a_suspended_account_is_closed_and_the_ones_of_the_person_stay_open(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &ana, bia.workspace_id).await;
    let session = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let switch = async |workspace_id| {
        let body = json!({ "workspace_id": workspace_id });
        call(&router, &session, "PUT", "/api/active-workspace", body)
            .await
            .0
    };
    assert_eq!(switch(ana.workspace_id).await, 200);
    assert_eq!(get_as(&router, &session, "/api/contacts").await.0, 200);

    suspend(&pool, ana.workspace_id).await;

    for (route, status, body) in answers_of_every_account_route(&router, &session, None).await {
        let answer = (status, &body["error"]["code"]);
        assert_eq!(answer, (403, &json!("account_suspended")), "{route}");
    }
    let another = Some(bia.workspace_id);
    let bare = bare_router(
        app.clone(),
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    for (route, status, _) in answers_of_every_account_route(&bare, &session, another).await {
        assert_eq!(status, 409, "{route}");
    }

    let (_, me) = get_as(&router, &session, "/api/me").await;
    assert_eq!(me["data"]["workspace"]["id"], json!(ana.workspace_id));
    let accounts = me["data"]["workspaces"].as_array().unwrap().iter();
    let suspended: Vec<_> = accounts
        .filter(|account| account["is_suspended"] == json!(true))
        .map(|account| account["id"].clone())
        .collect();
    assert_eq!(suspended, [json!(ana.workspace_id)]);
    for uri in [
        "/api/sessions",
        "/api/me/security-events",
        "/api/me/data-copy",
        "/api/two-factor",
    ] {
        let (status, body) = get_as(&router, &session, uri).await;
        assert_eq!(status, 200, "{uri} {body}");
    }
    let asked = call(&router, &session, "POST", "/api/me/data-copy", json!({})).await;
    assert_ne!(asked.1["error"]["code"], "account_suspended", "{asked:?}");

    assert_eq!(get_as(&router, &of_bia, "/api/contacts").await.0, 200);
    assert_eq!(switch(bia.workspace_id).await, 200);
    assert_eq!(get_as(&router, &session, "/api/contacts").await.0, 200);
    assert_eq!(switch(ana.workspace_id).await, 200);
    assert_eq!(get_as(&router, &session, "/api/contacts").await.0, 403);
    let again = ana.sign_in(&router).await;
    let ended = call(&router, &again, "POST", "/api/sign-out", json!({})).await;
    assert!((200..300).contains(&ended.0), "{ended:?}");
}

#[sqlx::test(migrations = false)]
async fn the_api_never_changes_whether_an_account_is_suspended(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    suspend(&pool, ana.workspace_id).await;
    for sql in [
        "UPDATE auth.workspaces SET suspended_at = now()",
        "UPDATE auth.workspaces SET suspended_at = NULL",
    ] {
        let refused = sqlx::query(sql).execute(&app).await.unwrap_err();
        assert!(
            refused.to_string().contains("permission denied"),
            "{refused}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_suspended_account_sends_no_reminder_of_charges(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &ana, bia.workspace_id).await;
    suspend(&pool, ana.workspace_id).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let mailer = EmailChargeMailer {
        pool: pool.clone(),
        email_gateway: emails.clone(),
        web_url: "https://imobflix.example".into(),
    };

    for (workspace_id, sent) in [(ana.workspace_id, 0), (bia.workspace_id, 1)] {
        let email = finance::ChargeNoticeEmail {
            id: Uuid::now_v7(),
            workspace_id,
            user_id: ana.user_id,
            charges: Vec::new(),
        };
        let answer = finance::ChargeMailer::send(&mailer, &email).await;
        assert_eq!(matches!(answer, Err(UseCaseError::NotFound(_))), sent == 0);
        assert_eq!(emails.sent().len(), sent);
    }
}
