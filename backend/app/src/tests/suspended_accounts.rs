use sqlx::Row;
use sqlx::types::time::Date;

use super::account_closure::{everything, preview, run, script as closure};
use super::customer_ownership::{agency, wait_for_locks};
use super::*;

const SCRIPT: &str = include_str!("../../../../docs/ops/suspend-account.sql");
const ROLES: &str = include_str!("../../../../deploy/postgres/roles.sh");
const GUIDE: &str = include_str!("../../../../docs/ops/suspend-account.md");

/// The script as psql sends it, with the values of the command line in their places.
fn script(step: &str, workspace_id: Uuid) -> String {
    let mut sql = SCRIPT.to_string();
    for (name, value) in [("step", step), ("account", &workspace_id.to_string())] {
        let place = format!(":'{name}'");
        assert_eq!(sql.matches(&place).count(), 1, "{name}");
        sql = sql.replace(&place, &format!("'{value}'"));
    }
    sql
}

async fn suspend(pool: &PgPool, workspace_id: Uuid) {
    run(pool, script("suspend", workspace_id)).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_suspension_closes_only_that_account_and_lifting_it_gives_it_back(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let contacts = async |session: &str| get_as(&router, session, "/api/contacts").await.0;
    // The two commands of the guide, which send nothing where the last line is not whole.
    let sent: Vec<&str> = GUIDE
        .lines()
        .filter(|line| line.contains("docker exec -i"))
        .collect();
    assert_eq!(sent.len(), 2);
    for command in sent {
        assert!(
            command.starts_with("grep -qx 'COMMIT;' suspend-account.sql && "),
            "{command}"
        );
    }
    assert!(GUIDE.contains("sed -e 's/^COMMIT;$/ROLLBACK;/' suspend-account.sql"));
    assert_eq!(SCRIPT.matches("\nCOMMIT;\n").count(), 1);

    for (step, expected) in [("suspend", 403), ("lift", 200)] {
        let before = everything(&pool).await;
        let whole = script(step, ana.workspace_id);
        assert_eq!(run(&pool, preview(&whole)).await, Ok(1), "{step}");
        assert_eq!(everything(&pool).await, before, "{step}");

        run(&pool, whole.clone()).await.unwrap();

        let changed = everything(&pool).await;
        // Nobody is signed out, and no login closes.
        for table in ["auth.users", "auth.members", "auth.sessions"] {
            assert_eq!(changed[table], before[table], "{step} {table}");
        }
        let again = run(&pool, whole).await.unwrap_err();
        assert!(again.contains(" suspended"), "{step}: {again}");
        assert_eq!(everything(&pool).await, changed, "{step}");
        assert_eq!(contacts(&of_ana).await, expected, "{step}");
        assert_eq!(contacts(&of_bia).await, 200, "{step}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn the_suspension_refuses_an_agency_and_an_account_that_is_not_there(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let email = "dora@example.com";
    let dora = Person::insert(&pool, email, "+5562900000009", "52998224725", "owner").await;
    let (_, [owner, _, _]) = agency(&pool).await;
    let before = everything(&pool).await;
    for (step, account, reason) in [
        ("suspend", owner.workspace_id, "only an individual account"),
        ("suspend", Uuid::now_v7(), "no account has this id"),
        ("lift", dora.workspace_id, "not suspended"),
        ("erase", dora.workspace_id, "the step is suspend or lift"),
    ] {
        let error = run(&pool, script(step, account)).await.unwrap_err();
        assert!(error.contains(reason), "{reason}: {error}");
    }
    assert_eq!(everything(&pool).await, before);
    sqlx::query("UPDATE auth.workspaces SET deleted_at = now() WHERE id = $1")
        .bind(dora.workspace_id)
        .execute(&pool)
        .await
        .unwrap();
    let error = run(&pool, script("suspend", dora.workspace_id)).await;
    assert!(error.unwrap_err().contains("already erased"));
}

#[sqlx::test(migrations = false)]
async fn the_preview_shows_the_open_requests_to_erase_and_the_nearest_term(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let shown = async || -> (i64, i64, Option<Date>) {
        let sql = preview(&script("suspend", ana.workspace_id));
        let rows = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .fetch_all(&pool)
            .await
            .unwrap();
        let [row] = rows.as_slice() else {
            panic!("{} lines", rows.len());
        };
        (
            row.get("people"),
            row.get("open_requests_to_erase"),
            row.get("nearest_term"),
        )
    };
    assert_eq!(shown().await, (1, 0, None));
    // A contested one waits for the document until attach_until.
    let requests = format!(
        "SET session_replication_role = replica; \
         INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, broker_member_id, \
         requested_by_member_id, requested_by_user_id, created_at, contest_until, contested_at, \
         contested_by_member_id, contest_reason, attach_until, status, closed_at) \
         SELECT gen_random_uuid(), account::uuid, gen_random_uuid(), 'contact', broker, \
         gen_random_uuid(), gen_random_uuid(), now(), day::date, \
         CASE WHEN attach IS NOT NULL THEN now() END, CASE WHEN attach IS NOT NULL THEN broker END, \
         CASE WHEN attach IS NOT NULL THEN 'motivo inventado' END, attach::date, status, \
         CASE WHEN status <> 'open' THEN now() END \
         FROM (SELECT v.*, gen_random_uuid() AS broker FROM (VALUES ('{ana}', '2027-01-20', NULL, 'open'), ('{ana}', '2027-01-05', '2027-01-15', 'open'), \
         ('{ana}', '2027-01-02', NULL, 'applied'), ('{bia}', '2027-01-01', NULL, 'open')) \
         AS v (account, day, attach, status)) asked; \
         SET session_replication_role = origin",
        ana = ana.workspace_id,
        bia = bia.workspace_id,
    );
    run(&pool, requests).await.unwrap();
    let nearest = shown().await;
    assert_eq!((nearest.0, nearest.1), (1, 2));
    assert_eq!(nearest.2.unwrap().to_string(), "2027-01-15");
}

/// Or the e-mail would be free for a new sign-up in the moment between the two.
#[sqlx::test(migrations = false)]
async fn a_closure_waits_for_a_suspension_that_is_being_written(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let mut suspending = pool.begin().await.unwrap();
    sqlx::query("UPDATE auth.workspaces SET suspended_at = now() WHERE id = $1")
        .bind(ana.workspace_id)
        .execute(&mut *suspending)
        .await
        .unwrap();
    let closing = {
        let (pool, sql) = (
            pool.clone(),
            super::account_closure::script("close", &ana, "now"),
        );
        tokio::spawn(async move { run(&pool, sql).await })
    };
    wait_for_locks(&pool, 1).await;
    suspending.commit().await.unwrap();
    let refused = closing.await.unwrap().unwrap_err();
    assert!(refused.contains("the account is suspended"), "{refused}");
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

/// The database as roles.sh leaves it, with the tables of the owner, and connections that are the owner.
async fn owner_pool(pool: &PgPool) -> PgPool {
    let database: String = sqlx::query_scalar("SELECT quote_ident(current_database())")
        .fetch_one(pool)
        .await
        .unwrap();
    create_app_role(pool).await;
    let of_the_database: Vec<String> = ROLES
        .lines()
        .filter(|line| line.contains("ON DATABASE"))
        .map(|line| line.replace(":\"DBNAME\"", &database))
        .collect();
    assert_eq!(of_the_database.len(), 3);
    let sql = format!(
        "DO $$ BEGIN CREATE ROLE imobflix_owner; \
         EXCEPTION WHEN duplicate_object OR unique_violation THEN NULL; END $$; \
         {} \
         DO $$ DECLARE one record; BEGIN \
         FOR one IN SELECT oid::regnamespace AS name FROM pg_namespace \
             WHERE nspname NOT LIKE 'pg\\_%' AND nspname NOT IN ('information_schema', 'public') LOOP \
             EXECUTE format('ALTER SCHEMA %s OWNER TO imobflix_owner', one.name); END LOOP; \
         FOR one IN SELECT c.oid::regclass AS name FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
             WHERE c.relkind IN ('r', 'p') AND n.nspname NOT LIKE 'pg\\_%' AND n.nspname <> 'information_schema' LOOP \
             EXECUTE format('ALTER TABLE %s OWNER TO imobflix_owner', one.name); END LOOP; \
         END $$;",
        of_the_database.join(" ")
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
    let options = (*pool.connect_options())
        .clone()
        .options([("role", "imobflix_owner")]);
    PgPoolOptions::new().connect_with(options).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_owner_of_the_tables_closes_erases_and_suspends_without_the_superuser(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let owner = owner_pool(&pool).await;
    let is_superuser: bool =
        sqlx::query_scalar("SELECT rolsuper FROM pg_roles WHERE rolname = current_user")
            .fetch_one(&owner)
            .await
            .unwrap();
    assert!(!is_superuser);

    for step in ["suspend", "lift"] {
        let whole = script(step, ana.workspace_id);
        assert_eq!(run(&owner, preview(&whole)).await, Ok(1), "{step}");
        assert_eq!(run(&owner, whole).await, Ok(1), "{step}");
    }
    for step in ["close", "reopen", "close", "erase"] {
        let whole = closure(step, &ana, "2020-01-10 09:00-03");
        let shown = run(&owner, preview(&whole)).await;
        assert!(shown.is_ok(), "{step}: {shown:?}");
        let done = run(&owner, whole).await;
        assert!(done.is_ok(), "{step}: {done:?}");
    }
    let is_erased: bool = sqlx::query_scalar(
        "SELECT erased_at IS NOT NULL FROM auth.account_closures WHERE withdrawn_at IS NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(is_erased);
    owner.close().await;
}
