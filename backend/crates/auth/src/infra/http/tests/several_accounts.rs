use super::*;
use crate::test_support::{insert_agency, wait_for_a_blocked_query};

const CNPJS: [&str; 5] = [
    "11222333000181",
    "11444777000161",
    "12ABC34501DE35",
    "00000000000191",
    "33000167000101",
];
const CPF_C: &str = "39053344705";
const LAST_WITH_ONE_ACCOUNT: i64 = 20261223200000;
const PUBLISHED_INDEX: &str =
    "SELECT count(*) FROM pg_indexes WHERE schemaname = 'auth' AND indexname = 'members_user_key'";

async fn api_with_agencies(pool: &PgPool) -> Api {
    let mut context = context(pool.clone());
    context.config.agency_creation_enabled = true;
    Api::with(context).await
}

fn agency(cnpj: &str) -> Value {
    json!({ "kind": "agency", "name": "Imobiliária Inventada", "document_type": "cnpj", "document": cnpj })
}

#[sqlx::test(migrations = "./migrations")]
async fn parallel_requests_never_pass_the_agencies_of_a_day(pool: PgPool) {
    let api = api_with_agencies(&pool).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;

    let replies = all(CNPJS.map(|cnpj| {
        let api = api.clone();
        async move { api.post("/workspaces", ana, agency(cnpj)).await }
    }))
    .await;

    let created = replies.iter().filter(|r| r.status == StatusCode::CREATED);
    assert_eq!(created.count(), 3);
    for reply in replies.iter().filter(|r| r.status != StatusCode::CREATED) {
        assert_eq!(reply.error(), (429, "daily_limit_reached", None));
    }
    assert_eq!(api.count("SELECT count(*) FROM auth.workspaces").await, 3);
    let own = api.create_workspace(ana, CPF_A).await;
    assert_eq!(own.status, StatusCode::CREATED);
}

#[sqlx::test(migrations = "./migrations")]
async fn above_the_limits_a_free_and_a_used_document_answer_the_same(pool: PgPool) {
    let api = api_with_agencies(&pool).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    api.post("/workspaces", bia, agency(CNPJS[4])).await;
    for number in 0..10 {
        let id = insert_agency(&pool, &format!("closed-{number}")).await;
        insert_member(&pool, id, ana, Role::Owner).await;
    }
    sqlx::query("UPDATE auth.members SET deleted_at = now() WHERE user_id = $1")
        .bind(ana)
        .execute(&pool)
        .await
        .unwrap();
    let refused = async || {
        let mut answers = Vec::new();
        for cnpj in [CNPJS[0], CNPJS[4], "123"] {
            answers.push(api.post("/workspaces", ana, agency(cnpj)).await);
        }
        assert!(answers.iter().all(|answer| answer.body == answers[0].body));
        let (status, code, field) = answers[0].error();
        assert_eq!(field, None);
        (status, code.to_string())
    };

    assert_eq!(refused().await, (409, "refused".to_string()));
    sqlx::query("DELETE FROM auth.members WHERE user_id = $1 AND workspace_id IN (SELECT id FROM auth.workspaces WHERE holder_document > 'closed-2')")
        .bind(ana)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(refused().await, (429, "daily_limit_reached".to_string()));
    assert_eq!(api.count("SELECT count(*) FROM auth.workspaces").await, 11);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_same_agency_sent_twice_at_once_is_created_once(pool: PgPool) {
    let api = api_with_agencies(&pool).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    api.post("/workspaces", ana, agency(CNPJS[1])).await;

    let replies = all([(); 4].map(|()| {
        let api = api.clone();
        async move { api.post("/workspaces", ana, agency(CNPJS[0])).await }
    }))
    .await;

    for reply in &replies {
        assert_eq!(reply.status, StatusCode::CREATED);
        assert_eq!(reply.body, replies[0].body);
    }
    assert_eq!(api.count("SELECT count(*) FROM auth.workspaces").await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_document_already_in_use_never_says_whose_it_is(pool: PgPool) {
    let api = api_with_agencies(&pool).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    api.post("/workspaces", bia, agency(CNPJS[0])).await;
    let own = json!({ "name": "Conta da Ana", "document_type": "cnpj", "document": CNPJS[1] });
    assert_eq!(
        api.post("/workspaces", ana, own).await.status,
        StatusCode::CREATED
    );

    let of_another = api.post("/workspaces", ana, agency(CNPJS[0])).await;
    let of_the_same = api.post("/workspaces", ana, agency(CNPJS[1])).await;

    assert_eq!(
        of_another.error(),
        (422, "validation_error", Some("document"))
    );
    assert_eq!(of_the_same.body, of_another.body);
    assert_eq!(api.count("SELECT count(*) FROM auth.workspaces").await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_account_leaves_the_current_one_active_and_untold(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    api.create_workspace(bia, CPF_B).await;
    let caio = insert_user(&pool, "caio@example.com", "62900000003").await;
    api.invite(bia, "caio@example.com", "broker").await;
    let (token, _) = api.open_last_invitation(None).await;
    let cookie = format!("__Host-invitation={token}");
    let path = "/opened-invitation/accept";
    let another = json!({ "invitation_id": Uuid::now_v7() });
    let refused = api
        .call(Method::POST, path, Some(caio), Some(&cookie), another)
        .await;
    assert_eq!(refused.error(), (409, "invitation_changed", None));
    let joined = api
        .call(Method::POST, path, Some(caio), Some(&cookie), Value::Null)
        .await;
    assert_eq!(joined.status, StatusCode::OK);
    let session = api.session_cookie(caio).await;
    let send = |method, path: &'static str, body| {
        let (api, session) = (api.clone(), session.clone());
        async move { api.send(method, path, &session, "same-origin", body).await }
    };
    let active = send(Method::GET, "/me", Value::Null).await.body["data"]["workspace"].clone();
    let members = api.get("/members", bia).await.body;
    let of_bia = "SELECT count(*) FROM kernel.outbox WHERE workspace_id = \
         (SELECT id FROM auth.workspaces WHERE holder_document = '11144477735')";
    let audited = api.count(of_bia).await;

    let body = json!({ "name": "Conta do Caio", "document_type": "cpf", "document": CPF_C });
    let created = send(Method::POST, "/workspaces", body).await;

    assert_eq!(created.status, StatusCode::CREATED);
    let me = send(Method::GET, "/me", Value::Null).await.body;
    assert_eq!(me["data"]["workspace"], active);
    assert_eq!(me["data"]["workspaces"].as_array().unwrap().len(), 2);
    assert_eq!(api.get("/members", bia).await.body, members);
    assert_eq!(api.count(of_bia).await, audited);
}

#[sqlx::test(migrations = false)]
async fn a_busy_table_makes_the_migration_give_up_with_the_index_in_place(pool: PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    migrator.run_to(LAST_WITH_ONE_ACCOUNT, &pool).await.unwrap();
    let index = async || -> i64 {
        sqlx::query_scalar(PUBLISHED_INDEX)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let own = insert_workspace(&pool, CPF_A).await;
    insert_member(&pool, own, ana, Role::Owner).await;
    let mut busy = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM auth.members")
        .execute(&mut *busy)
        .await
        .unwrap();

    let refused = migrator.run(&pool).await.unwrap_err();

    assert!(refused.to_string().contains("lock timeout"), "{refused}");
    assert_eq!(index().await, 1);
    busy.rollback().await.unwrap();
    migrator.run(&pool).await.unwrap();
    assert_eq!(index().await, 0);
}

#[sqlx::test(migrations = false)]
async fn an_open_session_and_a_pending_invitation_outlive_the_index(pool: PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    migrator.run_to(LAST_WITH_ONE_ACCOUNT, &pool).await.unwrap();
    // What the API of today reads in every request, and its own migration adds.
    let column = "ALTER TABLE auth.workspaces ADD COLUMN suspended_at TIMESTAMPTZ";
    sqlx::query(column).execute(&pool).await.unwrap();
    let api = Api::new(pool.clone()).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    api.create_workspace(ana, CPF_A).await;
    api.create_workspace(bia, CPF_B).await;
    let session = api.session_cookie(ana).await;
    let me = || api.send(Method::GET, "/me", &session, "same-origin", Value::Null);
    let before = me().await.body;
    api.invite(bia, "ana@example.com", "broker").await;
    let (token, _) = api.open_last_invitation(None).await;

    let column = "ALTER TABLE auth.workspaces DROP COLUMN suspended_at";
    sqlx::query(column).execute(&pool).await.unwrap();
    migrator.run(&pool).await.unwrap();

    assert_eq!(me().await.body, before);
    let cookies = format!("{session}; __Host-invitation={token}");
    let accept = "/opened-invitation/accept";
    let joined = api
        .send(Method::POST, accept, &cookies, "same-origin", Value::Null)
        .await;
    assert_eq!(joined.status, StatusCode::OK);
    let after = me().await.body;
    assert_eq!(after["data"]["workspace"], before["data"]["workspace"]);
    assert_eq!(after["data"]["workspaces"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_second_individual_account_at_once_never_learns_about_the_document(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    api.create_workspace(bia, CPF_B).await;

    for (email, phone, first, document) in [
        ("ana@example.com", "62900000001", CPF_A, CPF_C),
        ("caio@example.com", "62900000003", "12345678909", CPF_B),
    ] {
        let person = insert_user(&pool, email, phone).await;
        let session = api.session_cookie(person).await;
        let mut creating_first = pool.begin().await.unwrap();
        for sql in [
            "SELECT 1 FROM auth.users WHERE id = $1 AND $2 <> '' FOR UPDATE",
            "INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at) \
             VALUES ($1, 'Primeira', 'cpf', $2, now(), now())",
            "INSERT INTO auth.members (id, workspace_id, user_id, role, created_at, updated_at) \
             SELECT gen_random_uuid(), $1, $1, 'owner', now(), now() WHERE $2 <> ''",
        ] {
            sqlx::query(sql)
                .bind(person)
                .bind(first)
                .execute(&mut *creating_first)
                .await
                .unwrap();
        }
        let creator = api.clone();
        let body = json!({ "name": "Segunda", "document_type": "cpf", "document": document });
        let creating_second = tokio::spawn(async move {
            creator
                .send(Method::POST, "/workspaces", &session, "same-origin", body)
                .await
        });
        wait_for_a_blocked_query(&pool).await;
        creating_first.commit().await.unwrap();

        let refused = creating_second.await.unwrap();
        assert_eq!(refused.error(), (409, "conflict", None), "{document}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn accepting_joins_only_the_account_of_the_invitation_the_page_shows(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let nova = insert_user(&pool, "nova@example.com", "62900000004").await;
    let mut opened = Vec::new();
    for cnpj in ["11222333000181", "11444777000161"] {
        let id = insert_agency(&pool, cnpj).await;
        insert_member(&pool, id, bia, Role::Owner).await;
        let session = api.session_cookie(bia).await;
        let choice = json!({ "workspace_id": id });
        api.send(
            Method::PUT,
            "/active-workspace",
            &session,
            "same-origin",
            choice,
        )
        .await;
        let invitation = json!({ "email": "nova@example.com", "role": "broker" });
        let invited = api
            .send(
                Method::POST,
                "/invitations",
                &session,
                "same-origin",
                invitation,
            )
            .await;
        assert_eq!(invited.status, StatusCode::CREATED, "{}", invited.body);
        let (token, reply) = api.open_last_invitation(None).await;
        opened.push((id, token, invited.body["data"]["id"].clone(), reply.body));
    }
    let [(_, _, first, _), (agency, token, second, _)] = &opened[..] else {
        panic!("two invitations");
    };
    let cookie = format!("__Host-invitation={token}");
    let accept = async |mut body: Value| {
        body["rule"] = json!({ "accepted": true, "text_version": 1, "hold_days": 90 });
        let path = "/opened-invitation/accept";
        api.call(Method::POST, path, Some(nova), Some(&cookie), body)
            .await
    };

    let other_tab = accept(json!({ "invitation_id": first })).await;

    assert_eq!(other_tab.error(), (409, "invitation_changed", None));
    assert!(other_tab.cookie.is_none());
    let old_page = accept(json!({})).await;
    assert_eq!(old_page.error(), (422, "page_outdated", None));
    let joined = "SELECT count(*) FROM auth.members WHERE role = 'broker'";
    assert_eq!(api.count(joined).await, 0);
    let recorded = "SELECT count(*) FROM auth.rule_acceptances";
    assert_eq!(api.count(recorded).await, 0);
    for (_, _, id, reply) in &opened {
        assert_eq!(&reply["data"]["id"], id);
    }
    let path = "/opened-invitation";
    let shown = api
        .call(Method::GET, path, Some(nova), Some(&cookie), Value::Null)
        .await;
    assert_eq!(&shown.body["data"]["id"], second);
    let right_tab = accept(json!({ "invitation_id": second })).await;
    assert_eq!(right_tab.status, StatusCode::OK);
    assert_eq!(right_tab.body["data"]["id"], json!(agency));
    assert_eq!(api.count(joined).await, 1);
    let again = accept(json!({ "invitation_id": first })).await;
    assert_eq!(again.error(), (409, "invitation_changed", None));
}
