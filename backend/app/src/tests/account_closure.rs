use std::collections::{BTreeMap, BTreeSet};

use sqlx::types::time::OffsetDateTime;
use sqlx::{Connection, Row};

use super::customer_ownership::{agency, member_of, register, wait_for_locks};
use super::site_forms::create_form;
use super::*;

const SCRIPT: &str = include_str!("../../../../docs/ops/erase-account.sql");
const GUIDE: &str = include_str!("../../../../docs/ops/erase-account.md");
const FILL: &str = include_str!("account_closure/fill.sql");
/// A request whose wait is over.
pub(super) const ASKED: &str = "2020-01-10 09:00-03";

/// The script as psql sends it, with the values of the command line in their places.
pub(super) fn script(step: &str, person: &Person, asked_at: &str) -> String {
    let person = person.user_id.to_string();
    let mut sql = SCRIPT.to_string();
    for (name, value) in [("step", step), ("person", &person), ("asked_at", asked_at)] {
        let place = format!(":'{name}'");
        assert_eq!(sql.matches(&place).count(), 1, "{name}");
        sql = sql.replace(&place, &format!("'{value}'"));
    }
    sql
}

/// What the `sed` of the guide makes of a step.
pub(super) fn preview(sql: &str) -> String {
    let lines = sql.lines().filter(|line| !line.starts_with("LOCK TABLE "));
    let kept: Vec<&str> = lines
        .map(|line| if line == "COMMIT;" { "ROLLBACK;" } else { line })
        .collect();
    kept.join("\n")
}

/// In a connection of its own, as psql: what fails leaves nothing open. Answers with how many lines it showed.
pub(super) async fn run(pool: &PgPool, sql: String) -> Result<usize, String> {
    let mut connection = pool.acquire().await.unwrap().detach();
    let answer = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .fetch_all(&mut connection)
        .await
        .map(|rows| rows.len())
        .map_err(|error| error.to_string());
    connection.close().await.unwrap();
    answer
}

/// The number that the script shows beside this text.
async fn shown(pool: &PgPool, sql: String, what: &str) -> Option<i64> {
    let rows = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .fetch_all(pool)
        .await
        .unwrap();
    rows.iter()
        .find(|row| {
            row.try_get::<String, _>("what")
                .is_ok_and(|text| text == what)
        })
        .map(|row| row.get("how_many"))
}

async fn step(pool: &PgPool, step: &str, person: &Person) -> Result<usize, String> {
    run(pool, script(step, person, "now")).await
}

pub(super) async fn change(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(pool)
        .await
        .unwrap();
}

/// Every row the script may touch, whole.
pub(super) async fn everything(pool: &PgPool) -> Value {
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
    // The command of the guide that makes the preview, and the two lines it touches.
    assert!(
        GUIDE.contains("sed -e '/^LOCK TABLE /d' -e 's/^COMMIT;$/ROLLBACK;/' erase-account.sql")
    );
    assert_eq!(SCRIPT.matches("\nLOCK TABLE ").count(), 1);
    // Where that line is not whole, as with the line ends of Windows, neither command sends anything.
    let sent: Vec<&str> = GUIDE
        .lines()
        .filter(|line| line.contains("| docker exec -i"))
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
        let shown = run(&pool, preview(&script(name, &ana, "now"))).await;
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
async fn a_preview_waits_for_no_other_account_and_a_step_does(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    for name in ["close", "reopen", "erase"] {
        let mut theirs = pool.begin().await.unwrap();
        let saved = "UPDATE auth.members SET updated_at = now() WHERE user_id = $1";
        let saved = sqlx::query(saved).bind(bia.user_id).execute(&mut *theirs);
        assert_eq!(saved.await.unwrap().rows_affected(), 1);
        let whole = script(name, &ana, ASKED).replace("'10s'", "'200ms'");
        let shown = run(&pool, preview(&whole)).await;
        assert!(
            shown.as_ref().is_ok_and(|lines| *lines > 0),
            "{name}: {shown:?}"
        );
        let error = run(&pool, whole).await.unwrap_err();
        assert!(error.contains("lock timeout"), "{name}: {error}");
        theirs.rollback().await.unwrap();
        run(&pool, script(name, &ana, ASKED)).await.unwrap();
        if name == "reopen" {
            run(&pool, script("close", &ana, ASKED)).await.unwrap();
        }
    }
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
    refused("wipe", &dora, "now", "the step is close, reopen or erase").await;
    refused("erase", &dora, ASKED, "no account waiting").await;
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
        (
            format!("UPDATE auth.workspaces SET suspended_at = now() WHERE id = '{account}'"),
            "UPDATE auth.workspaces SET suspended_at = NULL",
            "the account is suspended",
        ),
        (
            format!(
                "INSERT INTO auth.platform_members VALUES (gen_random_uuid(), '{person}', gen_random_uuid(), now(), NULL)"
            ),
            "UPDATE auth.platform_members SET removed_at = now()",
            "the person is in our team",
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
    let dora = Person::insert(pool, email, "+5562900000009", "12345678909", "owner").await;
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

/// Where the ids of an erased person stay, without a name: in their own emptied rows, and in what they recorded in
/// accounts of others. A new column with a person comes here or into the script.
const STAYS: &[&str] = &[
    "assistant.account_choices.member_id",
    "audit.records.actor_id",
    "auth.account_closures.member_ids",
    "auth.account_closures.user_id",
    "auth.account_exports.user_id",
    "auth.creci_case_views.team_user_id",
    "auth.creci_check_events.team_user_id",
    "auth.creci_checks.decided_by_user_id",
    "auth.invitations.invited_by",
    "auth.members.id",
    "auth.members.user_id",
    "auth.rule_acceptances.member_id",
    "auth.users.id",
    "catalogue.address_openings.opened_by_member_id",
    "catalogue.address_requests.answered_by_member_id",
    "catalogue.address_requests.asked_by_member_id",
    "catalogue.participants.rules_accepted_by_member_id",
    "catalogue.readings.member_id",
    "customers.activities.action_user_id",
    "customers.activities.author_id",
    "customers.broker_requests.answered_by_member_id",
    "customers.broker_requests.answered_by_user_id",
    "customers.contact_data_facts.member_id",
    "customers.contact_documents.sender_member_id",
    "customers.contacts.assignee_member_id",
    "customers.contacts.owner_member_id",
    "customers.deal_assignees.user_id",
    "customers.deals.action_user_id",
    "customers.departure_commissions.recorded_by_member_id",
    "customers.departure_contests.answered_by_member_id",
    "customers.departure_requests.recorded_by_member_id",
    "customers.departure_requests.recorded_by_user_id",
    "customers.departures.ended_by_member_id",
    "customers.departures.member_id",
    "customers.departures.user_id",
    "customers.erasure_closings.closed_by_member_id",
    "customers.erasure_closings.confirmed_by_member_id",
    "customers.erasure_request_emails.member_id",
    "customers.erasure_requests.attached_by_member_id",
    "customers.erasure_requests.broker_member_id",
    "customers.erasure_requests.cancelled_by_member_id",
    "customers.erasure_requests.closing_refused_by_member_id",
    "customers.erasure_requests.contested_by_member_id",
    "customers.erasure_requests.requested_by_member_id",
    "customers.erasure_requests.requested_by_user_id",
    "customers.follow_ups.action_user_id",
    "customers.follow_ups.assignee_id",
    "customers.hold_facts.ended_by_member_id",
    "customers.hold_facts.member_id",
    "customers.owner_notice_emails.member_id",
    "customers.owner_notices.actor_member_id",
    "customers.owner_notices.member_id",
    "customers.owner_notices.removed_user_ids",
    "customers.ownership_requests.answered_by_member_id",
    "customers.ownership_requests.from_member_id",
    "customers.ownership_requests.requested_by_member_id",
    "customers.ownership_requests.to_member_id",
    "customers.property_searches.recorded_by_user_id",
    "customers.referrals.recorded_by_user_id",
    "finance.actions.user_id",
    "finance.book_access.member_id",
    "finance.charge_emails.user_id",
    "finance.recurring_charges.responsible_id",
    "finance.statement_imports.user_id",
    "properties.authorization_events.member_id",
    "properties.authorizations.registered_by_member_id",
    "properties.catalogue_offers.offered_by_member_id",
    "properties.catalogue_offers.partners_confirmed_by_member_id",
    "properties.development_files.sent_by_member_id",
    "properties.development_history.changed_by_member_id",
    "properties.developments.registered_by_member_id",
    "properties.developments.removed_by_member_id",
    "properties.documents.sent_by_member_id",
    "properties.floor_plans.added_by_member_id",
    "properties.history.changed_by_member_id",
    "properties.owners.linked_by_member_id",
    "properties.photos.sent_by_member_id",
    "properties.price_changes.changed_by_member_id",
    "properties.price_list_changes.changed_by_member_id",
    "properties.price_lists.saved_by_member_id",
    "properties.properties.captor_member_id",
    "properties.properties.registered_by_member_id",
    "properties.properties.removed_by_member_id",
    "properties.referrals.recorded_by_member_id",
    "properties.rental_controls.turned_on_by_member_id",
    "properties.rental_earlier_amounts.member_id",
    "properties.rental_events.member_id",
    "properties.rental_files.sent_by_member_id",
    "properties.rental_month_events.member_id",
    "properties.rental_month_records.recorded_by_member_id",
    "properties.rental_month_records.removed_by_member_id",
    "properties.rentals.registered_by_member_id",
    "properties.side_requests.answered_by_member_id",
    "properties.side_requests.captor_member_id",
    "properties.side_requests.requested_by_member_id",
    "properties.site_listings.checked_by_member_id",
    "properties.unit_history.changed_by_member_id",
    "properties.unit_reservations.reserved_by_member_id",
    "properties.units.added_by_member_id",
    "properties.units.removed_by_member_id",
    "sites.sites.user_id",
];

/// What stays of an erased account. No row has anything that the person wrote.
const STAYS_OF_THE_ACCOUNT: [&str; 6] = [
    "assistant.model_calls.workspace_id",
    "auth.account_closures.workspace_id",
    "auth.members.workspace_id",
    "auth.workspaces.id",
    "customers.erased_accounts.workspace_id",
    "properties.code_counters.workspace_id",
];

type Tables = BTreeMap<String, Vec<Value>>;

/// Every row of every table.
async fn whole_database(pool: &PgPool) -> Tables {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT oid::regclass::text FROM pg_class WHERE relkind = 'r' AND relname <> '_sqlx_migrations' \
         AND relnamespace::regnamespace::text NOT IN ('pg_catalog', 'information_schema')",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut tables = Tables::new();
    for name in names {
        let sql = format!("SELECT to_jsonb(t) FROM {name} t ORDER BY to_jsonb(t)::text");
        let rows = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_all(pool);
        tables.insert(name, rows.await.unwrap());
    }
    tables
}

fn mentions(value: &Value, ids: &[Uuid]) -> bool {
    let text = value.to_string();
    ids.iter().any(|id| text.contains(&id.to_string()))
}

fn columns_with(tables: &Tables, ids: &[Uuid]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (table, rows) in tables {
        for (column, value) in rows.iter().flat_map(|row| row.as_object().unwrap()) {
            if mentions(value, ids) {
                found.insert(format!("{table}.{column}"));
            }
        }
    }
    found
}

fn only(tables: &Tables, keep: impl Fn(&str, &Value) -> bool) -> Tables {
    let kept = tables.iter().map(|(table, rows)| {
        let rows = rows.iter().filter(|row| keep(table, row)).cloned();
        (table.clone(), rows.collect())
    });
    kept.collect()
}

/// The filler writes any text in any column.
pub(super) async fn without_checks(pool: &PgPool) {
    change(
        pool,
        "DO $$ DECLARE c record; BEGIN \
         FOR c IN SELECT conrelid::regclass AS target, conname FROM pg_constraint WHERE contype = 'c' AND conrelid <> 0 \
         AND connamespace::regnamespace::text NOT IN ('pg_catalog', 'information_schema') LOOP \
         EXECUTE format('ALTER TABLE %s DROP CONSTRAINT %I', c.target, c.conname); END LOOP; END $$",
    )
    .await;
}

/// One row in every table, of this person in this account.
pub(super) async fn fill(pool: &PgPool, account: Uuid, person: &Person) {
    let person = person.user_id;
    let sql = format!(
        "BEGIN; CREATE TEMP TABLE filling ON COMMIT DROP AS \
         SELECT '{account}'::uuid AS account, '{person}'::uuid AS person; {FILL}; COMMIT;"
    );
    run(pool, sql).await.unwrap();
}

/// What the guide runs before the step that erases.
async fn erase_site(pool: &PgPool, person: &Person) {
    let account = [person.workspace_id.to_string()];
    let encryption = super::sites::encryption();
    let storage = InMemoryStorage::default();
    crate::erase_site::run(&account, pool, &encryption, &storage)
        .await
        .unwrap();
}

async fn members_of(pool: &PgPool, person: &Person) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1")
        .bind(person.user_id)
        .fetch_all(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn erasing_leaves_only_what_is_declared_and_touches_nothing_of_others(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &ana, bia.workspace_id).await;
    without_checks(&pool).await;
    run(&pool, script("close", &ana, ASKED)).await.unwrap();
    fill(&pool, ana.workspace_id, &ana).await;
    // First Ana: where an account has only one row, it is the one that has to stay without her name.
    fill(&pool, bia.workspace_id, &ana).await;
    fill(&pool, bia.workspace_id, &bia).await;
    // Ana was of our team, and checked Bia.
    change(
        &pool,
        &format!(
            "UPDATE auth.creci_checks SET decided_by_user_id = '{0}' WHERE user_id = '{1}'; \
             UPDATE auth.creci_check_events SET team_user_id = '{0}' WHERE user_id = '{1}'; \
             UPDATE auth.creci_case_views SET team_user_id = '{0}' WHERE user_id = '{1}'",
            ana.user_id, bia.user_id
        ),
    )
    .await;
    let filled = whole_database(&pool).await;
    let refused = run(&pool, script("erase", &ana, ASKED)).await.unwrap_err();
    assert!(refused.contains("the account has a site"), "{refused}");
    assert_eq!(whole_database(&pool).await, filled);
    erase_site(&pool, &ana).await;
    let before = whole_database(&pool).await;
    let of_the_site = ["sites.sites", "sites.addresses", "sites.templates"];
    for table in of_the_site {
        assert_eq!(filled[table].len() - before[table].len(), 1, "{table}");
    }
    assert_eq!(before["sites.retired_addresses"].len(), 1);
    let empty: Vec<&String> = before
        .iter()
        .filter(|(_, rows)| rows.is_empty())
        .map(|(table, _)| table)
        .collect();
    assert_eq!(
        empty,
        [
            "assistant.spend_warnings",
            "auth.rate_limits",
            "customers.erased_accounts"
        ]
    );
    let of_ana = members_of(&pool, &ana).await;
    let person = [&[ana.user_id][..], &of_ana].concat();

    let ending = |end: &str| script("erase", &ana, ASKED).replace("\nCOMMIT;\n", end);
    let seen = run(&pool, preview(&script("erase", &ana, ASKED))).await;
    assert!(seen.unwrap() > 100);
    assert_eq!(whole_database(&pool).await, before);
    let cut = run(&pool, ending("\nSELECT 1 / 0;\n")).await.unwrap_err();
    assert!(cut.contains("division by zero"), "{cut}");
    assert_eq!(whole_database(&pool).await, before);

    run(&pool, script("erase", &ana, ASKED)).await.unwrap();

    let after = whole_database(&pool).await;
    assert_eq!(
        columns_with(&after, &[ana.workspace_id]),
        BTreeSet::from(STAYS_OF_THE_ACCOUNT.map(String::from))
    );
    assert_eq!(
        columns_with(&after, &person),
        STAYS
            .iter()
            .map(|column| column.to_string())
            .collect::<BTreeSet<_>>()
    );
    for known in [ana.email, "+5562900000001", "52998224725"] {
        let has = |tables: &Tables| {
            let mut rows = tables.values().flatten();
            rows.any(|row| row.to_string().contains(known))
        };
        assert!(has(&before) && !has(&after), "{known}");
    }
    let (name, password): (String, String) =
        sqlx::query_as("SELECT name, password_hash FROM auth.users WHERE id = $1")
            .bind(ana.user_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((name.as_str(), password.as_str()), ("Pessoa removida", ""));

    let all = [&[ana.workspace_id][..], &person].concat();
    // Rows that only their parent links to the person: what is left of these is of Bia.
    let children = [
        "assistant.messages",
        "assistant.conversation_records",
        "auth.push_devices",
        "auth.refresh_tokens",
        "auth.recovery_codes",
    ];
    for table in children {
        assert_eq!((before[table].len(), after[table].len()), (3, 1), "{table}");
    }
    let of_nobody_else = |tables: &Tables| {
        only(tables, |table, row| {
            !mentions(row, &all) && !children.contains(&table) && table != "assistant.model_calls"
        })
    };
    assert_eq!(of_nobody_else(&after), of_nobody_else(&before));
    let recorded_there = |tables: &Tables| {
        only(tables, |table, row| {
            row["workspace_id"] == json!(bia.workspace_id)
                && !table.starts_with("assistant.")
                && !["auth.members", "auth.invitations"].contains(&table)
                // The dashboard that the person arranged there goes with the person.
                && !(table == "dashboards.dashboards" && mentions(row, &person))
        })
    };
    assert_eq!(recorded_there(&after), recorded_there(&before));

    run(&pool, script("erase", &ana, ASKED)).await.unwrap();
    assert_eq!(whole_database(&pool).await, after);

    // A restore brings the data back and keeps the row that says it was erased.
    fill(&pool, ana.workspace_id, &ana).await;
    erase_site(&pool, &ana).await;
    let account = format!("WHERE id = '{}'", ana.workspace_id);
    let emptied_at: String = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT updated_at::text FROM auth.workspaces {account}"
    )))
    .fetch_one(&pool)
    .await
    .unwrap();
    change(
        &pool,
        &format!("UPDATE auth.workspaces SET name = 'Conta da Ana', holder_document = '52998224725' {account}"),
    )
    .await;
    assert_ne!(whole_database(&pool).await, after);
    run(&pool, script("erase", &ana, ASKED)).await.unwrap();
    // Emptied again, a moment later than the first time.
    change(
        &pool,
        &format!("UPDATE auth.workspaces SET updated_at = '{emptied_at}' {account}"),
    )
    .await;
    // The address that came back was another one, and is kept from everybody too.
    let but_the_cost = |tables: &Tables| {
        only(tables, |table, _| {
            !["assistant.model_calls", "sites.retired_addresses"].contains(&table)
        })
    };
    assert_eq!(
        but_the_cost(&whole_database(&pool).await),
        but_the_cost(&after)
    );

    // The e-mail, the phone and the document are free.
    let again = Person::ana(&pool).await;
    assert_eq!(sign_in_status(&router, &again).await, 200);
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn each_reason_to_keep_the_data_erases_nothing(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    run(&pool, script("close", &ana, ASKED)).await.unwrap();
    step(&pool, "reopen", &ana).await.unwrap();
    let refused = async |asked_at: &str, reason: &str| {
        let before = whole_database(&pool).await;
        let sql = script("erase", &ana, asked_at);
        let error = run(&pool, sql).await.unwrap_err();
        assert!(error.contains(reason), "{reason}: {error}");
        assert_eq!(whole_database(&pool).await, before, "{reason}");
    };
    refused(ASKED, "no account waiting").await;

    without_checks(&pool).await;
    run(&pool, script("close", &ana, ASKED)).await.unwrap();
    fill(&pool, ana.workspace_id, &ana).await;
    // The later of the two days counts: the table of a restored copy may have an earlier request.
    refused("now", "the wait ends on").await;
    let today = "(now() AT TIME ZONE 'America/Sao_Paulo')::date";
    for (table, holds, frees, reason) in [
        (
            "auth.users",
            "deleted_at = NULL".to_string(),
            "deleted_at = now()",
            "the login is open",
        ),
        (
            "auth.account_closures",
            "asked_at = now()".into(),
            "asked_at = '2020-01-10 09:00-03'",
            "the wait ends on",
        ),
        (
            "auth.workspaces",
            "suspended_at = now()".into(),
            "suspended_at = NULL",
            "the account is suspended",
        ),
        (
            "auth.platform_members",
            "removed_at = NULL".into(),
            "removed_at = now()",
            "the person is in our team",
        ),
        (
            "kernel.outbox",
            "processed_at = NULL".into(),
            "processed_at = now()",
            "not delivered yet",
        ),
        (
            "customers.erasure_requests",
            "status = 'open'".into(),
            "status = 'applied'",
            "open request to be erased",
        ),
        (
            "customers.deals",
            format!("closed_on = ({today} - interval '5 years')::date + 1"),
            "closed_on = NULL",
            "a deal closed less than 5 years ago",
        ),
        (
            "customers.activities",
            "kind = 'deal_closed', occurred_at = now(), deleted_at = NULL".into(),
            "kind = 'note'",
            "a deal closed less than 5 years ago",
        ),
        (
            "customers.closing_owners",
            "recorded_at = now()".into(),
            "recorded_at = '2001-01-01'",
            "a deal closed less than 5 years ago",
        ),
        (
            "properties.rentals",
            "ended_on = NULL".into(),
            "ended_on = '2001-01-01'",
            "a rental is in force",
        ),
        (
            "properties.rentals",
            format!("ended_on = ({today} - interval '5 years')::date + 1"),
            "ended_on = '2001-01-01'",
            "a rental is in force",
        ),
    ] {
        change(&pool, &format!("UPDATE {table} SET {holds}")).await;
        refused(ASKED, reason).await;
        change(&pool, &format!("UPDATE {table} SET {frees}")).await;
    }

    // Five years to the day.
    change(
        &pool,
        &format!(
            "UPDATE customers.deals SET closed_on = {today} - interval '5 years'; \
             UPDATE properties.rentals SET ended_on = {today} - interval '5 years'"
        ),
    )
    .await;
    refused(ASKED, "nothing changed: the account has a site").await;
    erase_site(&pool, &ana).await;
    run(&pool, script("erase", &ana, ASKED)).await.unwrap();
    let error = step(&pool, "reopen", &ana).await.unwrap_err();
    assert!(error.contains("no account waiting"), "{error}");
}

#[sqlx::test(migrations = false)]
async fn who_is_erased_leaves_the_accounts_of_others_and_their_invitations(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let caio = Person::insert(
        &pool,
        "caio@example.com",
        "+5562900000003",
        "39053344705",
        "owner",
    )
    .await;
    let dora = without_an_account(&pool).await;
    for (person, account) in [(&ana, &bia), (&ana, &caio), (&dora, &caio)] {
        join_too(&pool, person, account.workspace_id).await;
    }
    let invite = async |token: &str, account: &Person, by: &Person, to: &str, accepted: &str| {
        change(
            &pool,
            &format!(
                "INSERT INTO auth.invitations (id, workspace_id, email, email_normalized, role, token_hash, invited_by, \
                 expires_at, accepted_at, created_at, updated_at) VALUES (gen_random_uuid(), '{}', '{to}', '{to}', 'broker', \
                 '{token}', '{}', now() + interval '7 days', {accepted}, now(), now())",
                account.workspace_id, by.user_id
            ),
        )
        .await;
    };
    invite("a", &caio, &caio, ana.email, "now()").await;
    invite("b", &caio, &caio, ana.email, "NULL").await;
    invite("c", &caio, &ana, "nova@example.com", "NULL").await;
    invite("d", &caio, &caio, "antigo@example.com", "now()").await;
    invite("f", &caio, &caio, "ana.antiga@gmail.com", "now()").await;
    change(
        &pool,
        &format!(
            "INSERT INTO auth.previous_emails (user_id, email, replaced_at) VALUES ('{0}', 'antigo@example.com', now()), \
             ('{0}', 'Ana.Antiga@gmail.com', now()); \
             UPDATE auth.invitations SET email_normalized = 'anaantiga@gmail.com' WHERE token_hash = 'f'; \
             INSERT INTO kernel.outbox (id, workspace_id, event_type, payload, occurred_at) \
             VALUES (gen_random_uuid(), '{1}', 'x', '{{}}', now())",
            ana.user_id, caio.workspace_id
        ),
    )
    .await;
    for person in [&ana, &dora] {
        run(&pool, script("close", person, ASKED)).await.unwrap();
    }
    step(&pool, "close", &bia).await.unwrap();
    // Sent after the login of Ana closed: it may be for who signs up with this address now.
    invite("e", &bia, &bia, ana.email, "NULL").await;
    assert_eq!(members_in(&pool, caio.workspace_id).await, 3);

    run(&pool, script("erase", &ana, ASKED)).await.unwrap();

    assert_eq!(members_in(&pool, caio.workspace_id).await, 2);
    let invitations: Vec<(String, String, bool)> = sqlx::query_as(
        "SELECT token_hash, email, deleted_at IS NOT NULL FROM auth.invitations ORDER BY token_hash",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let removed = "removida@example.invalid";
    let expected = [
        ("a", removed, false),
        ("b", removed, true),
        ("c", "nova@example.com", true),
        ("d", removed, false),
        ("e", ana.email, false),
        ("f", removed, false),
    ];
    assert_eq!(
        invitations,
        expected.map(|(token, email, gone)| (token.to_string(), email.to_string(), gone))
    );

    // Without an account there is nothing else to erase, and what waits in the one of Caio holds nothing.
    run(&pool, script("erase", &dora, ASKED)).await.unwrap();
    assert_eq!(members_in(&pool, caio.workspace_id).await, 1);
    let (accounts, removed, waiting): (Vec<Uuid>, i64, i64) = sqlx::query_as(
        "SELECT (SELECT array_agg(workspace_id) FROM customers.erased_accounts), \
         (SELECT count(*) FROM auth.users WHERE name = 'Pessoa removida'), (SELECT count(*) FROM kernel.outbox)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((accounts, removed, waiting), (vec![ana.workspace_id], 2, 1));

    // Bia changes her mind, and Ana does not come back with her account.
    step(&pool, "reopen", &bia).await.unwrap();
    assert_eq!(members_in(&pool, bia.workspace_id).await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_withdrawal_and_the_erasure_at_once_do_only_the_first(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    for (person, first, second) in [(&ana, "erase", "reopen"), (&bia, "reopen", "erase")] {
        run(&pool, script("close", person, ASKED)).await.unwrap();
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM auth.account_closures FOR UPDATE")
            .execute(&mut *held)
            .await
            .unwrap();
        let later = async {
            wait_for_locks(&pool, 1).await;
            run(&pool, script(second, person, ASKED)).await
        };
        let release = async {
            wait_for_locks(&pool, 2).await;
            held.commit().await.unwrap();
        };
        let (done, late, ()) =
            tokio::join!(run(&pool, script(first, person, ASKED)), later, release);
        done.unwrap_or_else(|error| panic!("{first}: {error}"));
        let late = late.unwrap_err();
        assert!(late.contains("no account waiting"), "{first}: {late}");
        assert_eq!(
            members_in(&pool, person.workspace_id).await,
            i64::from(first == "reopen")
        );
    }
}

/// As after a restore to a version from before the table, and then back to this one.
#[sqlx::test(migrations = false)]
async fn a_closed_account_without_its_row_is_written_down_again(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &bia, ana.workspace_id).await;
    let lose_the_row = "DELETE FROM auth.account_closures";
    let write_again = async || {
        change(&pool, lose_the_row).await;
        let error = run(&pool, script("erase", &ana, ASKED)).await.unwrap_err();
        assert!(error.contains("no account waiting"), "{error}");
        run(&pool, script("close", &ana, ASKED)).await.unwrap();
        let account: Uuid = sqlx::query_scalar("SELECT workspace_id FROM auth.account_closures")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(account, ana.workspace_id);
    };

    run(&pool, script("close", &ana, ASKED)).await.unwrap();
    write_again().await;
    step(&pool, "reopen", &ana).await.unwrap();
    assert_eq!(members_in(&pool, ana.workspace_id).await, 1);

    run(&pool, script("close", &ana, ASKED)).await.unwrap();
    run(&pool, script("erase", &ana, ASKED)).await.unwrap();
    write_again().await;
    let error = step(&pool, "reopen", &ana).await.unwrap_err();
    assert!(error.contains("already erased"), "{error}");
    run(&pool, script("erase", &ana, ASKED)).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_profile_files_of_others_in_the_folder_of_the_account_are_counted_and_stay(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let caio = Person::bia(&pool, "owner").await;
    join_too(&pool, &caio, ana.workspace_id).await;
    for person in [&ana, &caio] {
        change(
            &pool,
            &format!(
                "INSERT INTO auth.broker_profiles (user_id, photo_workspace_id, photo_key, creci_card_workspace_id, \
                 creci_card_key, created_at, updated_at) \
                 VALUES ('{0}', '{1}', 'photo', '{1}', 'card', now(), now())",
                person.user_id, ana.workspace_id
            ),
        )
        .await;
    }
    run(&pool, script("close", &ana, ASKED)).await.unwrap();
    let theirs = "profile files of other people in the folder, which stay";
    let erase = script("erase", &ana, ASKED);
    let preview = preview(&erase);
    assert_eq!(shown(&pool, preview.clone(), theirs).await, Some(2));
    assert_eq!(shown(&pool, erase, theirs).await, Some(2));
    let left: Vec<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM auth.broker_profiles WHERE photo_key = 'photo' AND creci_card_key = 'card'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(left, [caio.user_id]);

    // Days later one of them was replaced, in another account.
    let replaced = format!(
        "UPDATE auth.broker_profiles SET photo_workspace_id = '{}'",
        caio.workspace_id
    );
    change(&pool, &replaced).await;
    assert_eq!(shown(&pool, preview, theirs).await, Some(1));
}

/// Step 4 of the plain restore takes out who had left, and the login of the copy is open.
#[sqlx::test(migrations = false)]
async fn an_account_that_a_restore_left_without_its_owner_is_closed_and_erased_too(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &bia, ana.workspace_id).await;
    let nobody_in = format!(
        "UPDATE auth.members SET deleted_at = now() WHERE workspace_id = '{}'",
        ana.workspace_id
    );
    change(&pool, &nobody_in).await;
    run(&pool, script("close", &ana, ASKED)).await.unwrap();
    let account: Option<Uuid> =
        sqlx::query_scalar("SELECT workspace_id FROM auth.account_closures")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(account, Some(ana.workspace_id));
    step(&pool, "reopen", &ana).await.unwrap();
    assert_eq!(members_in(&pool, ana.workspace_id).await, 1);

    change(&pool, &nobody_in).await;
    run(&pool, script("close", &ana, ASKED)).await.unwrap();
    run(&pool, script("erase", &ana, ASKED)).await.unwrap();
    let name: String = sqlx::query_scalar("SELECT name FROM auth.workspaces WHERE id = $1")
        .bind(ana.workspace_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "Conta removida");
    assert_eq!(members_in(&pool, bia.workspace_id).await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_referrals_of_an_erased_account_are_counted_and_go_and_the_others_stay(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    for person in [&ana, &bia] {
        let session = person.sign_in(&router).await;
        let rosa = register(&router, &session, "Rosa Indica", None).await;
        for name in ["Davi Chega", "Lia Chega"] {
            let referred = register(&router, &session, name, None).await;
            let uri = format!("/api/contacts/{referred}/referral");
            let body = json!({ "referrer_id": rosa, "note": "Vizinha dela" });
            let (status, answer) = call(&router, &session, "PUT", &uri, body).await;
            assert_eq!(status, 204, "{answer}");
        }
    }
    change(&pool, "UPDATE kernel.outbox SET processed_at = now()").await;
    run(&pool, script("close", &ana, ASKED)).await.unwrap();
    let before = whole_database(&pool).await;
    assert_eq!(before["customers.referrals"].len(), 4);

    let erase = script("erase", &ana, ASKED);
    for sql in [preview(&erase), erase.clone()] {
        assert_eq!(shown(&pool, sql, "customers.referrals").await, Some(2));
    }

    let left = &whole_database(&pool).await["customers.referrals"];
    let of_bia = |row: &&Value| row["workspace_id"] == json!(bia.workspace_id);
    let kept: Vec<&Value> = before["customers.referrals"]
        .iter()
        .filter(of_bia)
        .collect();
    assert_eq!(left.iter().collect::<Vec<_>>(), kept);
    app.close().await;
}
