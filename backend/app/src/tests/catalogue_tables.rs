use super::account_closure::{self, ASKED};
use super::restore::{KEEP, empty_database, run};
use super::*;

/// An open request for the property of this code, which is also the last part of the ids.
fn asked(code: u32, captor: Uuid, asker: Uuid) -> String {
    format!(
        "INSERT INTO catalogue.address_requests (id, action_id, offer_id, property_code, captor_workspace_id, \
         asker_workspace_id, asked_by_member_id, asker_name, asker_creci, asker_whatsapp, reason, status, asked_at, \
         expires_at, reader_epoch, captor_epoch, asker_epoch, version) \
         VALUES ('{id}', '{id}', '{id}', {code}, '{captor}', '{asker}', gen_random_uuid(), 'Pessoa Inventada', \
         'GO-00000', '+5562900000001', 'customer', 'open', now(), now() + interval '7 days', 0, 0, 0, 1)",
        id = Uuid::from_u128(code.into()),
    )
}

const RELEASED: &str = "status = 'released', answered_at = now(), answered_by_member_id = gen_random_uuid(), \
     owner_agreed_version = 1, released_until = (now() AT TIME ZONE 'America/Sao_Paulo')::date + 30";
const REFUSED: &str = "status = 'refused', asker_whatsapp = NULL, answered_at = now(), \
     answered_by_member_id = gen_random_uuid()";

fn changed(code: u32, set: &str) -> String {
    let id = Uuid::from_u128(code.into());
    format!("UPDATE catalogue.address_requests SET {set} WHERE id = '{id}'")
}

fn opened(code: u32) -> String {
    let id = Uuid::from_u128(code.into());
    format!(
        "INSERT INTO catalogue.address_openings VALUES ('{id}', '2027-01-10', gen_random_uuid())"
    )
}

/// The constraint that refused it.
async fn refused_by(pool: &PgPool, sql: &str) -> Option<String> {
    let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(pool)
        .await
        .err()?;
    let error = error.into_database_error().unwrap();
    Some(error.constraint().unwrap_or(error.message()).to_string())
}

async fn lines(pool: &PgPool, sql: &'static str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_a_request_that_does_not_make_sense(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    run(&pool, &asked(1, ana, bia)).await;
    let ended = "status = 'ended', asker_whatsapp = NULL, ended_at = now(), end_cause = 'captor'";
    let without_the_owner = RELEASED.replace("owner_agreed_version = 1, ", "");
    let too_long = RELEASED.replace("+ 30", "+ 31");
    let already_over = RELEASED.replace("+ 30", "- 1");
    for (set, constraint) in [
        ("captor_workspace_id = asker_workspace_id", "two_accounts"),
        ("asked_by_member_id = NULL", "asker_is_whole"),
        (
            "asker_workspace_id = NULL, asked_by_member_id = NULL",
            "live_has_asker",
        ),
        ("property_code = 0", "property_code_check"),
        ("asker_whatsapp = '62 90000-0001'", "asker_whatsapp_check"),
        ("reason = 'other'", "reason_check"),
        ("status = 'paused', asker_whatsapp = NULL", "status_check"),
        ("status = 'withdrawn'", "whatsapp_only_while_live"),
        ("status = 'refused'", "whatsapp_only_while_live"),
        ("expires_at = asked_at", "expires_after_asked"),
        ("end_cause = 'captor'", "end_has_cause"),
        (
            "status = 'cancelled', asker_whatsapp = NULL, ended_at = now()",
            "end_has_cause",
        ),
        (
            "status = 'cancelled', asker_whatsapp = NULL, ended_at = now(), end_cause = 'other'",
            "end_cause_check",
        ),
        (
            "status = 'cancelled', asker_whatsapp = NULL, end_cause = 'date'",
            "end_has_day",
        ),
        ("ended_at = now()", "end_has_day"),
        (ended, "released_is_whole"),
        (without_the_owner.as_str(), "released_is_whole"),
        (too_long.as_str(), "release_is_short"),
        (already_over.as_str(), "release_is_short"),
    ] {
        let refused = refused_by(&pool, &changed(1, set)).await;
        let expected = Some(format!("address_requests_{constraint}"));
        assert_eq!(refused, expected, "{set}");
    }

    let again = asked(2, ana, bia).replace(
        &format!("'{0}', '{0}', '{0}'", Uuid::from_u128(2)),
        &format!(
            "'{}', '{}', '{}'",
            Uuid::from_u128(2),
            Uuid::from_u128(2),
            Uuid::from_u128(1)
        ),
    );
    let live = Some("address_requests_live_key".to_string());
    assert_eq!(refused_by(&pool, &again).await, live);
    assert_eq!(refused_by(&pool, &changed(1, RELEASED)).await, None);
    assert_eq!(refused_by(&pool, &again).await, live);
    assert_eq!(refused_by(&pool, &changed(1, ended)).await, None);
    assert_eq!(refused_by(&pool, &again).await, None);
    let same_action = format!("action_id = '{}'", Uuid::from_u128(1));
    assert_eq!(
        refused_by(&pool, &changed(2, &same_action))
            .await
            .as_deref(),
        Some("address_requests_action_key")
    );
}

#[sqlx::test(migrations = false)]
async fn the_database_refuses_a_wrong_or_repeated_line_of_the_other_tables(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
    run(&pool, &asked(1, ana, bia)).await;
    run(&pool, &opened(1)).await;
    let participant = |whatsapp: &str, rules: u8| {
        format!(
            "INSERT INTO catalogue.participants VALUES ('{ana}', '{whatsapp}', {rules}, now(), gen_random_uuid(), 1)"
        )
    };
    let reading = format!(
        "INSERT INTO catalogue.readings VALUES ('{ana}', '{bia}', '2027-01-10', gen_random_uuid(), now())"
    );
    let showing = format!("INSERT INTO catalogue.showings VALUES ('{ana}', '{bia}', '2027-01-10')");
    let total = |pages: i8, shown: i8, opened: i8| {
        format!(
            "INSERT INTO catalogue.daily_totals VALUES ('{ana}', '2027-01-10', {pages}, {shown}, {opened})"
        )
    };
    for sql in [&reading, &showing, &total(1, 1, 1)] {
        run(&pool, sql).await;
    }
    for (sql, constraint) in [
        (opened(1), "address_openings_pkey"),
        (opened(2), "address_openings_request_id_fkey"),
        (
            participant("62900000001", 1),
            "participants_partner_whatsapp_check",
        ),
        (
            participant("+5562900000001", 0),
            "participants_rules_version_check",
        ),
        (reading, "readings_pkey"),
        (showing, "showings_pkey"),
        (total(1, 1, 1), "daily_totals_pkey"),
        (total(-1, 0, 0), "daily_totals_pages_check"),
        (total(0, -1, 0), "daily_totals_shown_check"),
        (total(0, 0, -1), "daily_totals_opened_check"),
    ] {
        let refused = refused_by(&pool, &sql).await;
        assert_eq!(refused.as_deref(), Some(constraint), "{sql}");
    }
}

/// Or an answer to one account could become one to another.
#[sqlx::test(migrations = false)]
async fn the_api_changes_only_the_answer_of_a_request(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    run(&app, &asked(1, Uuid::now_v7(), Uuid::now_v7())).await;
    for column in [
        "id",
        "action_id",
        "offer_id",
        "property_code",
        "captor_workspace_id",
        "asker_workspace_id",
        "asked_by_member_id",
        "asker_name",
        "asker_creci",
        "reason",
        "asked_at",
        "expires_at",
        "reader_epoch",
        "captor_epoch",
        "asker_epoch",
    ] {
        let sql = changed(1, &format!("{column} = {column}"));
        let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&app)
            .await
            .unwrap_err();
        let code = error.as_database_error().and_then(|error| error.code());
        assert_eq!(code.as_deref(), Some("42501"), "{column}: {error}");
    }
    run(&app, &changed(1, RELEASED)).await;
    run(&app, &opened(1)).await;
    let seen = "captor_seen_at = now(), asker_seen_at = now(), version = version + 1";
    run(&app, &changed(1, seen)).await;
    let ended = "status = 'ended', asker_whatsapp = NULL, ended_at = now(), end_cause = 'captor'";
    run(&app, &changed(1, ended)).await;
    let suspend = "UPDATE auth.workspaces SET access_epoch = access_epoch + 1";
    run(&app, suspend).await;
    app.close().await;
}

const REQUESTS: &str = "SELECT concat_ws(' ', property_code, status, end_cause, ended_at IS NOT NULL, asker_name, \
     asker_creci, reason, answered_at IS NOT NULL, \
     num_nulls(asker_workspace_id, asked_by_member_id, asker_whatsapp), \
     (SELECT count(*) || ':' || count(opened_by_member_id) FROM catalogue.address_openings WHERE request_id = r.id)) \
     FROM catalogue.address_requests r ORDER BY property_code";

#[sqlx::test(migrations = false)]
async fn an_erased_account_leaves_with_the_other_only_to_whom_the_address_was_given(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let [of_ana, of_bia, of_caio] = [ana.workspace_id, bia.workspace_id, Uuid::now_v7()];
    for (code, captor, asker) in [
        (1, of_ana, of_bia),
        (2, of_bia, of_ana),
        (3, of_bia, of_ana),
        (4, of_bia, of_ana),
        (5, of_bia, of_caio),
    ] {
        run(&pool, &asked(code, captor, asker)).await;
    }
    for code in [1, 2] {
        run(&pool, &changed(code, RELEASED)).await;
        run(&pool, &opened(code)).await;
    }
    run(&pool, &changed(4, REFUSED)).await;
    for account in [of_ana, of_bia] {
        run(
            &pool,
            &format!(
                "INSERT INTO catalogue.participants VALUES ('{account}', '+5562900000001', 1, now(), gen_random_uuid(), 1); \
                 INSERT INTO catalogue.readings VALUES ('{account}', '{account}', '2027-01-10', gen_random_uuid(), now()); \
                 INSERT INTO catalogue.showings VALUES ('{account}', '{account}', '2027-01-10'); \
                 INSERT INTO catalogue.daily_totals VALUES ('{account}', '2027-01-10', 1, 1, 1); \
                 INSERT INTO catalogue.blocks VALUES ('{account}', now())"
            ),
        )
        .await;
    }

    for step in ["close", "erase", "erase"] {
        let sql = account_closure::script(step, &ana, ASKED);
        account_closure::run(&pool, sql).await.unwrap();
    }

    assert_eq!(
        lines(&pool, REQUESTS).await,
        [
            "2 ended account_erased t Pessoa Inventada GO-00000 customer t 3 1:0",
            "3 cancelled account_erased t Pessoa Inventada GO-00000 customer f 3 0:0",
            "4 refused f Pessoa Inventada GO-00000 customer t 3 0:0",
            "5 open f Pessoa Inventada GO-00000 customer f 0 0:0",
        ]
    );
    let left = "SELECT workspace_id::text FROM catalogue.participants UNION ALL SELECT workspace_id::text FROM catalogue.readings \
                UNION ALL SELECT workspace_id::text FROM catalogue.showings UNION ALL SELECT workspace_id::text FROM catalogue.daily_totals \
                UNION ALL SELECT workspace_id::text FROM catalogue.blocks";
    assert_eq!(lines(&pool, left).await, vec![of_bia.to_string(); 5]);
}

#[sqlx::test(migrations = false)]
async fn a_suspension_raises_the_number_that_ends_the_addresses_and_lifting_it_does_not_lower_it(
    pool: PgPool,
) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let epoch = async |person: &Person| -> i64 {
        sqlx::query_scalar("SELECT access_epoch FROM auth.workspaces WHERE id = $1")
            .bind(person.workspace_id)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    for (step, expected) in [("suspend", 1), ("lift", 1), ("suspend", 2)] {
        let sql = suspended_accounts::script(step, ana.workspace_id);
        account_closure::run(&pool, sql).await.unwrap();
        assert_eq!((epoch(&ana).await, epoch(&bia).await), (expected, 0));
    }
}

#[sqlx::test(migrations = false)]
async fn going_back_opens_no_address_that_ended_and_lets_no_blocked_account_in(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let current: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (name, restored) = empty_database(&pool).await;
    migrate(&restored).await.unwrap();
    for database in [&pool, &restored] {
        run(database, include_str!("restore/backup.sql")).await;
        run(database, include_str!("restore/catalogue_backup.sql")).await;
    }
    run(&pool, include_str!("restore/catalogue_after.sql")).await;
    let everything = "SELECT concat_ws(' ', 'request', property_code, status, end_cause) FROM catalogue.address_requests \
         UNION ALL SELECT concat_ws(' ', 'opening', opened_on) FROM catalogue.address_openings \
         UNION ALL SELECT concat_ws(' ', 'participant', partner_whatsapp, version) FROM catalogue.participants \
         UNION ALL SELECT concat_ws(' ', 'reading', read_on) FROM catalogue.readings \
         UNION ALL SELECT concat_ws(' ', 'showing', shown_on) FROM catalogue.showings \
         UNION ALL SELECT concat_ws(' ', 'total', day, pages) FROM catalogue.daily_totals \
         UNION ALL SELECT concat_ws(' ', 'block', workspace_id = id('a', 2)) FROM catalogue.blocks \
         UNION ALL SELECT concat_ws(' ', 'epoch', access_epoch) FROM auth.workspaces WHERE id = id('a', 2) ORDER BY 1";
    let keep = format!(
        "{}; DISCARD TEMP",
        KEEP.replace("imobflix_before", &current)
    );

    run(&restored, &keep).await;

    // The request 2 is of an account that is lost, and stays with who gave the address. The 3 was to that account.
    assert_eq!(
        lines(&restored, everything).await,
        [
            "block t",
            "epoch 3",
            "opening 2027-01-10",
            "opening 2027-01-11",
            "participant +5562900000002 2",
            "reading 2027-01-11",
            "request 1 ended captor",
            "request 2 refused",
            "showing 2027-01-11",
            "total 2027-01-10 9",
        ]
    );

    // A copy from before the catalogue: no request comes back, and nothing stops.
    run(
        &restored,
        "DROP SCHEMA catalogue CASCADE; ALTER TABLE auth.workspaces DROP COLUMN access_epoch",
    )
    .await;
    run(&restored, &keep).await;
    let is_there = "SELECT 'catalogue' FROM pg_namespace WHERE nspname LIKE '%catalogue'";
    assert_eq!(lines(&restored, is_there).await, Vec::<String>::new());
    restored.close().await;
    run(&pool, &format!("DROP DATABASE {name}")).await;
}
