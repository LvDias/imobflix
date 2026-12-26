use super::*;
use crate::test_support::wait_for_a_blocked_query;

const HEADER: &str = "x-workspace-id";
const CPFS: [&str; 3] = ["52998224725", "11144477735", "39053344705"];

async fn audit_payloads(pool: &PgPool) -> Vec<(Uuid, Value)> {
    sqlx::query_as("SELECT workspace_id, payload FROM kernel.outbox ORDER BY occurred_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

struct Accounts {
    ana: Uuid,
    own: Uuid,
    broker: Uuid,
    admin: Uuid,
}

async fn three_accounts(pool: &PgPool) -> Accounts {
    let ana = database(pool).await;
    let mut ids = Vec::new();
    for (cpf, role) in CPFS
        .into_iter()
        .zip([Role::Owner, Role::Broker, Role::Admin])
    {
        let id = insert_workspace(pool, cpf).await;
        insert_member(pool, id, ana, role).await;
        ids.push(id);
    }
    Accounts {
        ana,
        own: ids[0],
        broker: ids[1],
        admin: ids[2],
    }
}

async fn one_account(pool: &PgPool, role: Role) -> (Uuid, Uuid) {
    let ana = database(pool).await;
    let workspace = insert_workspace(pool, CPFS[0]).await;
    insert_member(pool, workspace, ana, role).await;
    (ana, workspace)
}

async fn leave(pool: &PgPool, user_id: Uuid, workspace_id: Uuid) {
    sqlx::query(
        "UPDATE auth.members SET deleted_at = now() WHERE user_id = $1 AND workspace_id = $2",
    )
    .bind(user_id)
    .bind(workspace_id)
    .execute(pool)
    .await
    .unwrap();
}

async fn remove_account(pool: &PgPool, workspace_id: Uuid) {
    sqlx::query("UPDATE auth.workspaces SET deleted_at = now() WHERE id = $1")
        .bind(workspace_id)
        .execute(pool)
        .await
        .unwrap();
}

async fn recorded(pool: &PgPool) -> Vec<Option<Uuid>> {
    sqlx::query_scalar("SELECT active_workspace_id FROM auth.sessions ORDER BY created_at, id")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

impl Browser {
    async fn switch(&mut self, workspace_id: Uuid) -> Reply {
        let body = json!({ "workspace_id": workspace_id });
        self.write("PUT", "/active-workspace", Some(body)).await
    }

    async fn showing(
        &mut self,
        method: &str,
        uri: &str,
        shown: &str,
        body: Option<Value>,
    ) -> Reply {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("sec-fetch-site", "same-origin")
            .header(HEADER, shown);
        self.send(request, body).await
    }
}

fn code(reply: &Reply) -> (u16, &str) {
    (
        reply.status,
        reply.body["error"]["code"].as_str().unwrap_or_default(),
    )
}

const CHOICE: (u16, &str) = (403, "workspace_choice_required");
const CHANGED: (u16, &str) = (409, "workspace_changed");

#[sqlx::test(migrations = "./migrations")]
async fn the_single_account_is_recorded_on_the_first_use_and_survives_the_rotation(pool: PgPool) {
    let (_, workspace) = one_account(&pool, Role::Owner).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    assert_eq!(recorded(&pool).await, [None]);

    let mut tabs = JoinSet::new();
    for _ in 0..8 {
        let mut tab = browser.clone();
        tabs.spawn(async move { tab.get("/business").await.status });
    }
    assert_eq!(tabs.join_all().await, [200; 8]);
    assert_eq!(recorded(&pool).await, [Some(workspace)]);

    assert_eq!(browser.refresh().await.status, 204);
    assert_eq!(browser.get("/business").await.status, 200);
    assert_eq!(recorded(&pool).await, [Some(workspace)]);
    let me = browser.get("/me").await.body;
    assert_eq!(me["data"]["workspace"]["id"], json!(workspace));
    assert_eq!(
        me["data"]["workspaces"],
        json!([{ "id": workspace, "name": "Conta Inventada", "kind": "individual", "role": "owner", "is_suspended": false }])
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_person_with_three_accounts_chooses_and_only_that_one_answers(pool: PgPool) {
    let accounts = three_accounts(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    let mut other_device = signed_in(&pool, "ana@example.com").await;

    for _ in 0..3 {
        assert_eq!(code(&browser.get("/business").await), CHOICE);
    }
    assert_eq!(recorded(&pool).await, [None, None]);
    let me = browser.get("/me").await.body;
    assert_eq!(me["data"]["workspace"], Value::Null);
    assert_eq!(me["data"]["workspaces"].as_array().unwrap().len(), 3);
    assert_eq!(browser.get("/sessions").await.status, 200);

    for (workspace, role, invitations) in [
        (accounts.own, "owner", 200),
        (accounts.broker, "broker", 403),
        (accounts.admin, "admin", 200),
    ] {
        let switched = browser.switch(workspace).await;
        assert_eq!(switched.status, 200);
        assert_eq!(switched.body["data"]["id"], json!(workspace));
        assert_eq!(switched.body["data"]["role"], role);
        for _ in 0..5 {
            let me = browser.get("/me").await.body;
            assert_eq!(me["data"]["workspace"], switched.body["data"]);
            assert_eq!(browser.get("/invitations").await.status, invitations);
            let members = browser.get("/members").await.body;
            assert_eq!(members["meta"]["total"], 1);
            assert_eq!(members["data"][0]["role"], role);
        }
        assert_eq!(browser.refresh().await.status, 204);
        let me = browser.get("/me").await.body;
        assert_eq!(me["data"]["workspace"]["id"], json!(workspace));
        assert_eq!(code(&other_device.get("/business").await), CHOICE);
    }

    let stranger = insert_workspace(&pool, "12345678062").await;
    for unknown in [stranger, Uuid::now_v7()] {
        assert_eq!(code(&browser.switch(unknown).await), (404, "not_found"));
    }
    let malformed = json!({ "workspace_id": "x" });
    let refused = browser
        .write("PUT", "/active-workspace", Some(malformed))
        .await;
    assert_eq!(refused.status, 422);
    assert_eq!(recorded(&pool).await, [Some(accounts.admin), None]);
    assert_eq!(browser.write("POST", "/sign-out", None).await.status, 204);
    assert_eq!(browser.switch(accounts.own).await.status, 401);
    assert_eq!(audit_payloads(&pool).await, []);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_member_of_both_accounts_reaches_only_the_active_one(pool: PgPool) {
    let accounts = three_accounts(&pool).await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
    let member = insert_member(&pool, accounts.admin, bia, Role::Broker).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    let path = format!("/members/{member}");
    let change = || {
        Some(
            json!({ "role": "assistant", "shown": { "role": "broker", "finance_granted": false } }),
        )
    };

    assert_eq!(browser.switch(accounts.own).await.status, 200);
    let refused = browser.write("PATCH", &path, change()).await;
    assert_eq!(code(&refused), (404, "not_found"));
    let refused = browser.write("DELETE", &path, None).await;
    assert_eq!(code(&refused), (404, "not_found"));
    assert_eq!(audit_payloads(&pool).await, []);

    assert_eq!(browser.switch(accounts.admin).await.status, 200);
    for _ in 0..3 {
        assert_eq!(browser.write("PATCH", &path, change()).await.status, 200);
    }
    let audited = audit_payloads(&pool).await;
    assert!(!audited.is_empty());
    assert!(audited.iter().all(|(id, _)| *id == accounts.admin));
}

#[sqlx::test(migrations = "./migrations")]
async fn losing_the_active_account_never_moves_the_person_to_another(pool: PgPool) {
    let accounts = three_accounts(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    browser.switch(accounts.admin).await;
    leave(&pool, accounts.ana, accounts.admin).await;
    assert_eq!(code(&browser.get("/business").await), CHOICE);

    leave(&pool, accounts.ana, accounts.broker).await;
    for _ in 0..3 {
        assert_eq!(code(&browser.get("/business").await), CHOICE);
    }
    assert_eq!(recorded(&pool).await, [Some(accounts.admin)]);
    let me = browser.get("/me").await.body;
    assert_eq!(me["data"]["workspace"], Value::Null);
    assert_eq!(me["data"]["workspaces"][0]["id"], json!(accounts.own));
    assert_eq!(code(&browser.switch(accounts.admin).await).0, 404);

    let consent = json!({ "granted": true, "version": "0.1" });
    let given = browser
        .write("PUT", "/marketing-consent", Some(consent))
        .await;
    assert_eq!(given.status, 200);
    assert_eq!(audit_payloads(&pool).await, []);
    assert_eq!(
        person_events(&pool, accounts.ana).await,
        ["session_started", "marketing_consent_granted"]
    );

    assert_eq!(browser.switch(accounts.own).await.status, 200);
    assert_eq!(browser.get("/business").await.status, 200);

    leave(&pool, accounts.ana, accounts.own).await;
    let refused = browser.get("/business").await;
    assert_eq!(code(&refused), (403, "workspace_required"));
    assert_eq!(code(&browser.switch(accounts.own).await).0, 404);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_removed_account_opens_for_none_of_its_members(pool: PgPool) {
    let accounts = three_accounts(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    browser.switch(accounts.admin).await;
    assert_eq!(browser.get("/business").await.status, 200);

    remove_account(&pool, accounts.admin).await;
    assert_eq!(code(&browser.get("/business").await), CHOICE);
    assert_eq!(code(&browser.switch(accounts.admin).await).0, 404);
    let me = browser.get("/me").await.body;
    assert_eq!(me["data"]["workspace"], Value::Null);
    let listed = me["data"]["workspaces"].as_array().unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|one| one["id"] != json!(accounts.admin)));

    assert_eq!(browser.switch(accounts.own).await.status, 200);
    assert_eq!(browser.get("/business").await.status, 200);
    remove_account(&pool, accounts.broker).await;
    remove_account(&pool, accounts.own).await;
    let refused = browser.get("/business").await;
    assert_eq!(code(&refused), (403, "workspace_required"));
}

#[sqlx::test(migrations = "./migrations")]
async fn an_old_tab_showing_another_account_neither_reads_nor_writes(pool: PgPool) {
    let accounts = three_accounts(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    let (old, active) = (accounts.own.to_string(), accounts.admin.to_string());
    let invitation = || Some(json!({ "email": "nova@example.com", "role": "broker" }));
    let refused = browser.showing("GET", "/business", &old, None).await;
    assert_eq!(code(&refused), CHOICE);
    browser.switch(accounts.own).await;
    let shown = browser.showing("GET", "/business", &old, None).await;
    assert_eq!(shown.status, 200);
    browser.switch(accounts.admin).await;

    for shown in [old.as_str(), "x", ""] {
        let read = browser.showing("GET", "/members", shown, None).await;
        assert_eq!(code(&read), CHANGED);
        let written = browser
            .showing("POST", "/invitations", shown, invitation())
            .await;
        assert_eq!(code(&written), CHANGED);
    }
    assert_eq!(
        count(&pool, "SELECT count(*) FROM auth.invitations").await,
        0
    );
    assert_eq!(recorded(&pool).await, [Some(accounts.admin)]);
    let me = browser.showing("GET", "/me", &old, None).await.body;
    assert_eq!(me["data"]["workspace"]["id"], json!(accounts.admin));

    let written = browser
        .showing("POST", "/invitations", &active, invitation())
        .await;
    assert_eq!(written.status, 201);
    let workspaces: Vec<Uuid> = sqlx::query_scalar("SELECT workspace_id FROM auth.invitations")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(workspaces, [accounts.admin]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_write_without_the_header_is_refused_and_reads_and_routes_of_the_person_go_on(
    pool: PgPool,
) {
    let (_, workspace) = one_account(&pool, Role::Owner).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    let context = context(pool.clone());
    browser.router = protect(auth_router(context.clone()), &context);

    let body = json!({ "email": "nova@example.com", "role": "broker" });
    let refused = browser.write("POST", "/invitations", Some(body)).await;
    assert_eq!(refused.status, 422);
    assert_eq!(
        refused.body,
        json!({ "error": {
            "code": "page_outdated",
            "message": "Atualize a página para continuar.",
            "field": null
        } })
    );
    assert_eq!(
        count(&pool, "SELECT count(*) FROM auth.invitations").await,
        0
    );

    for read in ["/members", "/me", "/sessions"] {
        assert_eq!(browser.get(read).await.status, 200);
    }
    assert_eq!(browser.switch(workspace).await.status, 200);
    assert_eq!(browser.refresh().await.status, 204);
    assert_eq!(browser.write("POST", "/sign-out", None).await.status, 204);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_switch_between_the_check_and_the_write_keeps_the_account_that_was_shown(pool: PgPool) {
    let accounts = three_accounts(&pool).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    browser.switch(accounts.own).await;
    let context = context(pool.clone());
    let mut other_tab = browser.clone();
    let mut slow_tab = browser.clone();
    let next = accounts.admin;
    let switching = Router::new().route(
        "/slow",
        post(async move |actor: Actor| {
            let switched = other_tab.switch(next).await;
            Json(json!({ "switched": switched.status, "written_in": actor.workspace_id() }))
        }),
    );
    slow_tab.router = protect(switching, &context);

    let shown = accounts.own.to_string();
    let written = slow_tab.showing("POST", "/slow", &shown, None).await;

    assert_eq!(
        written.body,
        json!({ "switched": 200, "written_in": accounts.own })
    );
    assert_eq!(recorded(&pool).await, [Some(accounts.admin)]);
    let again = slow_tab.showing("POST", "/slow", &shown, None).await;
    assert_eq!(code(&again), CHANGED);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_sign_in_of_an_assistant_stays_out_of_the_audit_of_the_account(pool: PgPool) {
    let (ana, _) = one_account(&pool, Role::Assistant).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    assert_eq!(browser.write("POST", "/sign-out", None).await.status, 204);

    assert_eq!(audit_payloads(&pool).await, []);
    assert_eq!(
        person_events(&pool, ana).await,
        ["session_started", "session_ended"]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_choice_made_during_the_first_use_is_not_overwritten(pool: PgPool) {
    let (ana, first) = one_account(&pool, Role::Owner).await;
    let second = insert_workspace(&pool, CPFS[1]).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;

    let mut choosing = pool.begin().await.unwrap();
    sqlx::query("UPDATE auth.sessions SET active_workspace_id = $1")
        .bind(second)
        .execute(&mut *choosing)
        .await
        .unwrap();
    let mut tab = browser.clone();
    let first_use = tokio::spawn(async move { tab.get("/business").await });
    wait_for_a_blocked_query(&pool).await;
    insert_member(&pool, second, ana, Role::Admin).await;
    choosing.commit().await.unwrap();

    assert_eq!(code(&first_use.await.unwrap()), CHOICE);
    assert_eq!(recorded(&pool).await, [Some(second)]);
    let me = browser.get("/me").await.body;
    assert_eq!(me["data"]["workspace"]["id"], json!(second));
    assert_ne!(first, second);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_session_ended_during_the_first_use_answers_401(pool: PgPool) {
    one_account(&pool, Role::Owner).await;
    let browser = signed_in(&pool, "ana@example.com").await;

    let mut ending = pool.begin().await.unwrap();
    sqlx::query("UPDATE auth.sessions SET ended_at = now()")
        .execute(&mut *ending)
        .await
        .unwrap();
    let mut tab = browser.clone();
    let first_use = tokio::spawn(async move { tab.get("/business").await });
    wait_for_a_blocked_query(&pool).await;
    ending.commit().await.unwrap();

    assert_eq!(first_use.await.unwrap().status, 401);
    assert_eq!(recorded(&pool).await, [None]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_repeated_header_is_refused_unless_every_value_is_the_active_account(pool: PgPool) {
    let (_, workspace) = one_account(&pool, Role::Owner).await;
    let mut browser = signed_in(&pool, "ana@example.com").await;
    let (active, other) = (workspace.to_string(), Uuid::now_v7().to_string());

    for (shown, expected) in [
        ([&active, &active], 200),
        ([&active, &other], 409),
        ([&other, &active], 409),
    ] {
        let request = Request::get("/business")
            .header(HEADER, shown[0])
            .header(HEADER, shown[1]);
        assert_eq!(browser.send(request, None).await.status, expected);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn another_device_of_who_changed_accounts_asks_until_it_switches(pool: PgPool) {
    let (ana, left) = one_account(&pool, Role::Admin).await;
    let mut phone = signed_in(&pool, "ana@example.com").await;
    assert_eq!(phone.get("/business").await.status, 200);
    leave(&pool, ana, left).await;
    assert_eq!(
        code(&phone.get("/business").await),
        (403, "workspace_required")
    );
    let joined = insert_workspace(&pool, CPFS[1]).await;
    insert_member(&pool, joined, ana, Role::Admin).await;

    assert_eq!(code(&phone.get("/business").await), CHOICE);
    let me = phone.get("/me").await.body;
    assert_eq!(me["data"]["workspace"], Value::Null);
    assert_eq!(me["data"]["workspaces"][0]["id"], json!(joined));
    let mut laptop = signed_in(&pool, "ana@example.com").await;
    assert_eq!(laptop.get("/business").await.status, 200);

    assert_eq!(phone.switch(joined).await.status, 200);
    assert_eq!(phone.get("/business").await.status, 200);
}
