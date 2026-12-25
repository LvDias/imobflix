use sqlx::Connection;
use sqlx::types::time::OffsetDateTime;

use super::customer_ownership::{agency, member_of, wait_for_locks};
use super::site_forms::create_form;
use super::*;

const SCRIPT: &str = include_str!("../../../../docs/ops/erase-account.sql");
const GUIDE: &str = include_str!("../../../../docs/ops/erase-account.md");

/// The script as psql sends it, with the values of the command line in their places.
fn script(step: &str, person: &Person, asked_at: &str) -> String {
    let person = person.user_id.to_string();
    let mut sql = SCRIPT.to_string();
    for (name, value) in [("step", step), ("person", &person), ("asked_at", asked_at)] {
        let place = format!(":'{name}'");
        assert_eq!(sql.matches(&place).count(), 1, "{name}");
        sql = sql.replace(&place, &format!("'{value}'"));
    }
    sql
}

/// In a connection of its own, as psql: what fails leaves nothing open. Answers with how many lines it showed.
async fn run(pool: &PgPool, sql: String) -> Result<usize, String> {
    let mut connection = pool.acquire().await.unwrap().detach();
    let answer = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .fetch_all(&mut connection)
        .await
        .map(|rows| rows.len())
        .map_err(|error| error.to_string());
    connection.close().await.unwrap();
    answer
}

async fn step(pool: &PgPool, step: &str, person: &Person) -> Result<usize, String> {
    run(pool, script(step, person, "now")).await
}

async fn change(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(pool)
        .await
        .unwrap();
}

/// Every row the script may touch, whole.
async fn everything(pool: &PgPool) -> Value {
    let mut rows = serde_json::Map::new();
    for table in [
        "auth.users",
        "auth.workspaces",
        "auth.members",
        "auth.sessions",
        "auth.invitations",
        "auth.account_closures",
        "customers.lead_forms",
    ] {
        let sql =
            format!("SELECT coalesce(jsonb_agg(to_jsonb(t) ORDER BY t.id), '[]') FROM {table} t");
        let content: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(pool)
            .await
            .unwrap();
        rows.insert(table.into(), content);
    }
    rows.into()
}

fn rows_of(everything: &Value, table: &str, column: &str, id: Uuid) -> Vec<Value> {
    let rows = everything[table].as_array().unwrap().iter();
    rows.filter(|row| row[column] == json!(id))
        .cloned()
        .collect()
}

async fn members_in(pool: &PgPool, workspace_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM auth.members WHERE workspace_id = $1 AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn sign_in_status(router: &Router, person: &Person) -> u16 {
    let body = json!({ "email": person.email, "password": PASSWORD });
    call(router, "", "POST", "/api/sign-in", body).await.0
}

/// Ana and Bia, each with an account and a place in the one of the other, and two forms of Ana, one of them off.
async fn two_accounts(pool: &PgPool, router: &Router) -> (Person, Person, String) {
    let ana = Person::ana(pool).await;
    let session = ana.sign_in(router).await;
    create_form(router, &session).await;
    let off = create_form(router, &session).await;
    sqlx::query("UPDATE customers.lead_forms SET is_active = false WHERE id::text = $1")
        .bind(off["id"].as_str().unwrap())
        .execute(pool)
        .await
        .unwrap();
    let invitation = json!({ "email": "nova@example.com", "role": "broker" });
    let (status, body) = call(router, &session, "POST", "/api/invitations", invitation).await;
    assert_eq!(status, 201, "{body}");
    let bia = Person::bia(pool, "owner").await;
    join_too(pool, &ana, bia.workspace_id).await;
    join_too(pool, &bia, ana.workspace_id).await;
    (ana, bia, session)
}

#[sqlx::test(migrations = false)]
async fn closing_takes_the_account_from_everybody_and_a_withdrawal_gives_it_back(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (ana, bia, session) = two_accounts(&pool, &router).await;
    let before = everything(&pool).await;

    step(&pool, "close", &ana).await.unwrap();

    let (status, _) = get_as(&router, &session, "/api/me").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(sign_in_status(&router, &ana).await, 401);
    assert_eq!(members_in(&pool, ana.workspace_id).await, 0);
    let closed = everything(&pool).await;
    // The document stays reserved, and nothing changes in the account of somebody else.
    assert_eq!(closed["auth.workspaces"], before["auth.workspaces"]);
    for (table, column, id) in [
        ("auth.users", "id", bia.user_id),
        ("auth.members", "workspace_id", bia.workspace_id),
    ] {
        let rows = rows_of(&closed, table, column, id);
        assert!(!rows.is_empty());
        assert_eq!(rows, rows_of(&before, table, column, id), "{table}");
    }
    let turned_off: bool =
        sqlx::query_scalar("SELECT bool_and(NOT is_active) FROM customers.lead_forms")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(turned_off);
    let (members, forms, days): (i32, i32, bool) = sqlx::query_as(
        "SELECT cardinality(member_ids), cardinality(form_ids), \
         erase_from = asked_at + interval '30 days' FROM auth.account_closures",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((members, forms, days), (2, 1, true));

    let again = step(&pool, "close", &ana).await.unwrap_err();
    assert!(again.contains("already closed"), "{again}");
    assert_eq!(everything(&pool).await, closed);

    step(&pool, "reopen", &ana).await.unwrap();

    assert_eq!(members_in(&pool, ana.workspace_id).await, 2);
    assert_eq!(sign_in_status(&router, &ana).await, 200);
    let (active, live_sessions, pending): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM customers.lead_forms WHERE is_active), \
         (SELECT count(*) FROM auth.sessions WHERE ended_at IS NULL), \
         (SELECT count(*) FROM auth.invitations WHERE deleted_at IS NULL)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    // The session is the one just opened: neither the old one nor the invitation comes back.
    assert_eq!((active, live_sessions, pending), (1, 1, 0));
    let reopened = everything(&pool).await;
    let again = step(&pool, "reopen", &ana).await.unwrap_err();
    assert!(again.contains("no account waiting"), "{again}");
    assert_eq!(everything(&pool).await, reopened);

    // After a restore the wait goes on from the day of the request.
    let asked_at = "2026-01-10 09:00-03";
    run(&pool, script("close", &ana, asked_at)).await.unwrap();
    let erase_from: OffsetDateTime = sqlx::query_scalar(
        "SELECT erase_from FROM auth.account_closures WHERE withdrawn_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(clock::business_date(erase_from).to_string(), "2026-02-09");
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_preview_and_a_step_cut_in_the_middle_change_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (ana, _, _) = two_accounts(&pool, &router).await;
    // The command of the guide that makes the preview, and the one line it changes.
    assert!(GUIDE.contains("sed 's/^COMMIT;$/ROLLBACK;/' erase-account.sql"));
    // Where that line is not whole, as with the line ends of Windows, neither command sends anything.
    let sent: Vec<&str> = GUIDE
        .lines()
        .filter(|line| line.contains("docker exec -i"))
        .collect();
    assert_eq!(sent.len(), 2);
    for command in sent {
        assert!(
            command.starts_with("grep -qx 'COMMIT;' erase-account.sql && "),
            "{command}"
        );
    }
    assert_eq!(SCRIPT.matches("\nCOMMIT;\n").count(), 1);
    let ending = |sql: String, end: &str| sql.replace("\nCOMMIT;\n", end);

    for name in ["close", "reopen"] {
        let before = everything(&pool).await;
        let shown = run(&pool, ending(script(name, &ana, "now"), "\nROLLBACK;\n")).await;
        assert!(shown.unwrap() > 2, "{name}");
        assert_eq!(everything(&pool).await, before, "{name}");
        let cut = run(
            &pool,
            ending(script(name, &ana, "now"), "\nSELECT 1 / 0;\n"),
        )
        .await;
        assert!(cut.unwrap_err().contains("division by zero"), "{name}");
        assert_eq!(everything(&pool).await, before, "{name}");
        step(&pool, name, &ana).await.unwrap();
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn each_reason_to_refuse_changes_nothing(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let email = "dora@example.com";
    let dora = Person::insert(&pool, email, "+5562900000009", "52998224725", "owner").await;
    let [person, account] = [dora.user_id, dora.workspace_id];
    let (_, [_, broker, _]) = agency(&pool).await;
    let left = "UPDATE auth.members SET deleted_at = now() WHERE kind = 'agency'";
    let refused = async |step: &str, person: &Person, asked_at: &str, reason: &str| {
        let before = everything(&pool).await;
        let sql = script(step, person, asked_at);
        let error = run(&pool, sql).await.unwrap_err();
        assert!(error.contains(reason), "{reason}: {error}");
        assert_eq!(everything(&pool).await, before, "{reason}");
    };

    refused("close", &broker, "now", "is or was in an agency").await;
    change(&pool, left).await;
    refused("close", &broker, "now", "is or was in an agency").await;
    refused("close", &dora, "2999-01-01", "in the future").await;
    refused("erase", &dora, "now", "the step is close or reopen").await;
    refused("reopen", &dora, "now", "no account waiting").await;
    for (row, undo, reason) in [
        (
            format!(
                "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
                 VALUES (gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), '{person}', gen_random_uuid(), now())"
            ),
            "DELETE FROM customers.departures",
            "left an agency",
        ),
        (
            format!(
                "BEGIN; SET LOCAL session_replication_role = replica; \
                 INSERT INTO customers.arrivals (workspace_id, contact_id, package_id, arrived_at, changes, \
                 missing_files, files_may_name_others) \
                 VALUES ('{account}', gen_random_uuid(), gen_random_uuid(), now(), '{{}}', '{{}}', false); COMMIT"
            ),
            "DELETE FROM customers.arrivals",
            "from an agency",
        ),
        (
            format!(
                "BEGIN; SET LOCAL session_replication_role = replica; \
                 INSERT INTO properties.arrivals (workspace_id, property_id, package_id, arrived_at, missing_files) \
                 VALUES ('{account}', gen_random_uuid(), gen_random_uuid(), now(), '{{}}'); COMMIT"
            ),
            "DELETE FROM properties.arrivals",
            "from an agency",
        ),
    ] {
        change(&pool, &row).await;
        refused("close", &dora, "now", reason).await;
        change(&pool, undo).await;
    }

    step(&pool, "close", &dora).await.unwrap();
    for column in [
        "email = 'dora@example.com', email_normalized = 'dora@example.com'",
        "phone = '+5562900000009'",
    ] {
        let other = Person::insert(
            &pool,
            "x@example.com",
            "+5562900000077",
            "39053344705",
            "owner",
        )
        .await;
        change(
            &pool,
            &format!(
                "UPDATE auth.users SET {column} WHERE id = '{}'",
                other.user_id
            ),
        )
        .await;
        refused("reopen", &dora, "now", "already confirmed in another").await;
        change(
            &pool,
            &format!(
                "DELETE FROM auth.members WHERE user_id = '{0}'; DELETE FROM auth.users WHERE id = '{0}'; \
                 DELETE FROM auth.workspaces WHERE id = '{1}'",
                other.user_id, other.workspace_id
            ),
        )
        .await;
    }
    step(&pool, "reopen", &dora).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_api_neither_reads_who_closed_nor_runs_the_script(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let ana = Person::ana(&pool).await;
    let read = sqlx::query("SELECT 1 FROM auth.account_closures")
        .execute(&app)
        .await
        .unwrap_err()
        .to_string();
    assert!(read.contains("permission denied"), "{read}");
    let before = everything(&pool).await;
    let refused = step(&app, "close", &ana).await.unwrap_err();
    assert!(refused.contains("permission denied"), "{refused}");
    assert_eq!(everything(&pool).await, before);
    app.close().await;
}

/// Whichever comes first, nobody is left inside a closed account.
#[sqlx::test(migrations = false)]
async fn an_invitation_accepted_or_created_while_the_account_closes_lets_nobody_in(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
    let router = router_with(app.clone(), emails.clone(), whatsapp);
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let of_bia = bia.sign_in(&router).await;
    let invite = json!({ "email": bia.email, "role": "broker" });

    for (accepts, script_first) in [(true, true), (true, false), (false, true), (false, false)] {
        let case = format!("accepts {accepts}, script first {script_first}");
        let of_ana = ana.sign_in(&router).await;
        create_form(&router, &of_ana).await;
        let (uri, cookies, body) = if accepts {
            let (status, created) =
                call(&router, &of_ana, "POST", "/api/invitations", invite.clone()).await;
            assert_eq!(status, 201, "{case}: {created}");
            let text = emails.sent().pop().unwrap().text;
            let token = text.split_once("#token=").unwrap().1;
            let token = token.split_whitespace().next().unwrap();
            let cookies = format!("{of_bia}; __Host-invitation={token}");
            let body = json!({ "invitation_id": created["data"]["id"] });
            ("/api/opened-invitation/accept", cookies, body)
        } else {
            ("/api/invitations", of_ana.clone(), invite.clone())
        };
        let request = call(&router, &cookies, "POST", uri, body);

        // What the first of the two needs last, so that the other one arrives in the middle of it.
        let mut held = pool.begin().await.unwrap();
        let last = match (script_first, accepts) {
            (true, _) => "SELECT 1 FROM customers.lead_forms FOR UPDATE".to_string(),
            (false, true) => format!(
                "SELECT 1 FROM auth.users WHERE id = '{}' FOR UPDATE",
                bia.user_id
            ),
            // The same address, still pending: the invitation waits to know whether it stays.
            (false, false) => format!(
                "INSERT INTO auth.invitations (id, workspace_id, email, email_normalized, role, token_hash, \
                 invited_by, expires_at, created_at, updated_at) \
                 VALUES (gen_random_uuid(), '{}', '{2}', '{2}', 'broker', 'x', '{1}', now(), now(), now())",
                ana.workspace_id, ana.user_id, bia.email
            ),
        };
        sqlx::raw_sql(sqlx::AssertSqlSafe(last))
            .execute(&mut *held)
            .await
            .unwrap();
        let release = async {
            wait_for_locks(&pool, 2).await;
            held.rollback().await.unwrap();
        };
        let (closed, (status, answer)) = if script_first {
            let request = async {
                wait_for_locks(&pool, 1).await;
                request.await
            };
            let (closed, answer, ()) = tokio::join!(step(&pool, "close", &ana), request, release);
            (closed, answer)
        } else {
            let closing = async {
                wait_for_locks(&pool, 1).await;
                step(&pool, "close", &ana).await
            };
            let (answer, closed, ()) = tokio::join!(request, closing, release);
            (closed, answer)
        };

        closed.unwrap_or_else(|error| panic!("{case}: {error}"));
        assert_eq!(status < 300, !script_first, "{case}: {status} {answer}");
        assert_eq!(members_in(&pool, ana.workspace_id).await, 0, "{case}");
        let pending: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.invitations WHERE accepted_at IS NULL AND deleted_at IS NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(pending, 0, "{case}");
        step(&pool, "reopen", &ana).await.unwrap();
        // Bia leaves, so that the next case starts as this one did.
        change(
            &pool,
            &format!(
                "UPDATE auth.members SET deleted_at = now() WHERE user_id = '{}' AND workspace_id = '{}'",
                bia.user_id, ana.workspace_id
            ),
        )
        .await;
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn two_withdrawals_at_once_give_the_account_back_once(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let member_id = member_of(&pool, &ana).await;
    step(&pool, "close", &ana).await.unwrap();
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM auth.account_closures FOR UPDATE")
        .execute(&mut *held)
        .await
        .unwrap();
    let release = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let (one, other, ()) = tokio::join!(
        step(&pool, "reopen", &ana),
        step(&pool, "reopen", &ana),
        release
    );
    assert_eq!(
        [one.is_ok(), other.is_ok()]
            .iter()
            .filter(|ok| **ok)
            .count(),
        1
    );
    assert_eq!(member_of(&pool, &ana).await, member_id);
    assert_eq!(members_in(&pool, ana.workspace_id).await, 1);
}

/// Somebody who signed up and has no account of their own.
async fn without_an_account(pool: &PgPool) -> Person {
    let email = "dora@example.com";
    let dora = Person::insert(pool, email, "+5562900000009", "52998224725", "owner").await;
    change(
        pool,
        &format!(
            "DELETE FROM auth.members WHERE user_id = '{}'; DELETE FROM auth.workspaces WHERE id = '{}'",
            dora.user_id, dora.workspace_id
        ),
    )
    .await;
    dora
}

#[sqlx::test(migrations = false)]
async fn who_only_takes_part_in_accounts_of_others_closes_only_the_login(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let dora = without_an_account(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &dora, bia.workspace_id).await;
    let of_bia = bia.sign_in(&router).await;
    create_form(&router, &of_bia).await;
    let session = dora.sign_in(&router).await;
    let before = everything(&pool).await;

    // The count of the accounts of others is the one shown, also without an account to compare with.
    let counted = script("close", &dora, "now").replace(
        "SELECT what, how_many FROM done;",
        "DO $$ BEGIN ASSERT (SELECT how_many FROM done WHERE what LIKE 'accounts of others%') = 1; \
         ASSERT (SELECT min(how_many) FROM done) = 0; END $$;",
    );
    assert!(counted.contains("ASSERT"));
    run(&pool, counted).await.unwrap();

    assert_eq!(get_as(&router, &session, "/api/me").await.0, 401);
    assert_eq!(sign_in_status(&router, &dora).await, 401);
    let closed = everything(&pool).await;
    // Bia, the forms and the place of Dora there stay as they were.
    for table in [
        "auth.workspaces",
        "auth.members",
        "auth.invitations",
        "customers.lead_forms",
    ] {
        assert_eq!(closed[table], before[table], "{table}");
    }
    let row = &closed["auth.account_closures"][0];
    assert_eq!(
        (&row["workspace_id"], &row["member_ids"], &row["form_ids"]),
        (&Value::Null, &json!([]), &json!([]))
    );

    step(&pool, "reopen", &dora).await.unwrap();
    let session = dora.sign_in(&router).await;
    let (status, me) = get_as(&router, &session, "/api/me").await;
    assert_eq!(status, 200);
    assert_eq!(me["data"]["workspace"]["id"], json!(bia.workspace_id));
    app.close().await;
}

/// Whichever comes first, no account is left with a closed login as its owner.
#[sqlx::test(migrations = false)]
async fn an_account_created_while_the_login_closes_is_refused_or_closed_too(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let dora = without_an_account(&pool).await;
    let body = json!({
        "name": "Conta da Dora", "kind": "individual", "document_type": "cpf", "document": "529.982.247-25",
    });

    for script_first in [true, false] {
        let session = dora.sign_in(&router).await;
        let request = call(&router, &session, "POST", "/api/workspaces", body.clone());
        // The last row that both of them write, so that the other one arrives in the middle.
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM auth.sessions FOR UPDATE")
            .execute(&mut *held)
            .await
            .unwrap();
        let release = async {
            wait_for_locks(&pool, 2).await;
            held.rollback().await.unwrap();
        };
        let (closed, (status, answer)) = if script_first {
            let request = async {
                wait_for_locks(&pool, 1).await;
                request.await
            };
            let (closed, answer, ()) = tokio::join!(step(&pool, "close", &dora), request, release);
            (closed, answer)
        } else {
            let closing = async {
                wait_for_locks(&pool, 1).await;
                step(&pool, "close", &dora).await
            };
            let (answer, closed, ()) = tokio::join!(request, closing, release);
            (closed, answer)
        };

        closed.unwrap();
        assert_eq!(status, if script_first { 401 } else { 201 }, "{answer}");
        let (accounts, open): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM auth.workspaces), \
             (SELECT count(*) FROM auth.members WHERE deleted_at IS NULL)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((accounts, open), (i64::from(!script_first), 0));
        let known: bool = sqlx::query_scalar(
            "SELECT workspace_id IS NOT DISTINCT FROM (SELECT id FROM auth.workspaces) \
             FROM auth.account_closures WHERE withdrawn_at IS NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(known, "script first {script_first}");
        step(&pool, "reopen", &dora).await.unwrap();
    }
    app.close().await;
}
