use sqlx::Row;

use super::account_closure::{self, preview, run};
use super::*;

const SCRIPT: &str = include_str!("../../../../docs/ops/platform-team.sql");
const TEAM: &str = include_str!("../../../../docs/ops/platform-team.md");
const CRECI: &str = include_str!("../../../../docs/ops/creci-check.md");

/// As psql sends it, with the values of the command line in their places.
pub(super) fn with(sql: &str, values: &[(&str, &str)]) -> String {
    let mut sql = sql.to_string();
    for (name, value) in values {
        let place = format!(":'{name}'");
        assert!(sql.contains(&place), "{name}");
        sql = sql.replace(&place, &format!("'{value}'"));
    }
    sql
}

/// `two_steps` is the enrolment that the guide shows in step 3. Empty to remove.
fn script(step: &str, person: Uuid, two_steps: &str) -> String {
    let person = person.to_string();
    let values = [
        ("step", step),
        ("person", &person),
        ("two_steps", two_steps),
    ];
    with(SCRIPT, &values)
}

/// The only block of the guide with this text, without the commands of psql.
pub(super) fn block(guide: &str, text: &str) -> String {
    let blocks = guide.split("<<'SQL'\n").skip(1).map(|rest| {
        let lines = rest.lines().take_while(|line| line.trim() != "SQL");
        let lines: Vec<&str> = lines
            .filter(|line| !line.trim().starts_with('\\'))
            .collect();
        lines.join("\n")
    });
    let found: Vec<String> = blocks.filter(|block| block.contains(text)).collect();
    let [only] = found.as_slice() else {
        panic!("{} blocks with {text}", found.len());
    };
    only.clone()
}

/// The first column of each line that it shows.
async fn shown(pool: &PgPool, sql: String) -> Vec<String> {
    let rows = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .fetch_all(pool)
        .await
        .unwrap();
    rows.iter().map(|row| row.get(0)).collect()
}

async fn change(pool: &PgPool, sql: &str) {
    run(pool, sql.to_string()).await.unwrap();
}

async fn stored(pool: &PgPool, table: &str) -> Value {
    let sql = format!("SELECT coalesce(jsonb_agg(to_jsonb(t) ORDER BY t), '[]') FROM {table} t");
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn team(pool: &PgPool) -> Value {
    stored(pool, "auth.platform_members").await
}

/// The id of the enrolment.
async fn turn_on_two_steps(pool: &PgPool, person: Uuid) -> String {
    let id = Uuid::now_v7().to_string();
    let sql = format!(
        "INSERT INTO auth.two_factors (id, user_id, encrypted_secret, last_used_step, created_at, enabled_at) \
         VALUES ('{id}', '{person}', 'x', 1, now(), now())"
    );
    change(pool, &sql).await;
    id
}

#[test]
fn the_commands_of_the_guide_send_nothing_when_the_file_was_cut() {
    let sent: Vec<&str> = TEAM
        .lines()
        .map(str::trim)
        .filter(|line| line.contains("platform-team.sql |") || line.contains("cat platform-team"))
        .collect();
    assert_eq!(sent.len(), 4);
    for command in sent {
        assert!(
            command.starts_with("grep -qx 'COMMIT;' platform-team.sql && "),
            "{command}"
        );
        // The next use does not take the person of this one by mistake.
        let forgets = command.ends_with("imobflix && PERSON='' TWO_STEPS=''");
        assert_eq!(forgets, command.contains("APPLIED"), "{command}");
    }
    // What somebody else wrote never goes inside a command.
    for name in ["E_MAIL", "PHONE"] {
        assert!(
            TEAM.contains(&format!("```\nread -r {name}\n```")),
            "{name}"
        );
        assert!(!TEAM.contains(&format!("{name}=")), "{name}");
    }
    let undone = "sed -e 's/^COMMIT;$/ROLLBACK;/' platform-team.sql";
    assert_eq!(TEAM.matches(undone).count(), 2);
    assert_eq!(SCRIPT.matches("\nCOMMIT;\n").count(), 1);
}

#[sqlx::test(migrations = false)]
async fn only_who_has_everything_confirmed_enters_the_team_and_twice_is_once(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await.user_id;
    let refused = async |step: &str, person: Uuid, two_steps: &str, reasons: &[&str]| {
        let before = team(&pool).await;
        let error = run(&pool, script(step, person, two_steps))
            .await
            .unwrap_err();
        for reason in reasons {
            assert!(error.contains(reason), "{reason}: {error}");
        }
        assert_eq!(team(&pool).await, before);
    };
    let nothing_confirmed =
        "UPDATE auth.users SET email_verified_at = NULL, phone_verified_at = NULL";
    change(&pool, nothing_confirmed).await;
    let all = [
        "e-mail is not confirmed",
        "phone is not confirmed",
        "two steps are off",
    ];
    refused("add", ana, "", &all).await;
    change(&pool, "UPDATE auth.users SET email_verified_at = now()").await;
    refused("add", ana, "", &all[1..]).await;
    change(&pool, "UPDATE auth.users SET phone_verified_at = now()").await;
    refused("add", ana, "", &all[2..]).await;
    let first = turn_on_two_steps(&pool, ana).await;
    change(&pool, "UPDATE auth.two_factors SET enabled_at = NULL").await;
    refused("add", ana, &first, &all[2..]).await;
    change(&pool, "UPDATE auth.two_factors SET enabled_at = now()").await;
    change(&pool, "UPDATE auth.users SET deleted_at = now()").await;
    refused("add", ana, &first, &["the login is closed"]).await;
    change(&pool, "UPDATE auth.users SET deleted_at = NULL").await;
    refused("add", Uuid::now_v7(), &first, &["nobody has this id"]).await;
    refused("give", ana, &first, &["the step is add or remove"]).await;
    let another = Uuid::now_v7().to_string();
    for two_steps in ["", &another] {
        let reason = ["the two steps are not the ones of step 3"];
        refused("add", ana, two_steps, &reason).await;
    }

    let (already, was_not) = (
        "was already in the team, nothing to do",
        "was not in the team, nothing to do",
    );
    for (step, two_steps, done, again) in [
        ("add", first.as_str(), "added", already),
        ("remove", "", "removed", was_not),
        ("add", first.as_str(), "added", already),
    ] {
        let sql = script(step, ana, two_steps);
        let before = team(&pool).await;
        assert_eq!(shown(&pool, preview(&sql)).await, [done]);
        assert_eq!(team(&pool).await, before);
        assert_eq!(shown(&pool, sql.clone()).await, [done]);
        let after = team(&pool).await;
        assert_ne!(after, before);
        assert_eq!(shown(&pool, sql.clone()).await, [again]);
        assert_eq!(team(&pool).await, after);
    }
    let rows = team(&pool).await;
    assert_eq!(rows.as_array().unwrap().len(), 2);

    // Whoever has the mailbox and the password may do the same.
    change(&pool, "DELETE FROM auth.two_factors").await;
    let second = turn_on_two_steps(&pool, ana).await;
    let who = block(TEAM, "AS can_enter");
    let can_enter = async || -> bool {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT can_enter FROM ({}) AS now",
            who.trim_end().trim_end_matches(';')
        )))
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    assert!(!can_enter().await);
    refused("add", ana, &second, &["set up again since"]).await;
    change(&pool, &script("remove", ana, "")).await;
    change(&pool, &script("add", ana, &second)).await;
    assert!(can_enter().await);

    // Also with the login closed: a restore may bring somebody back to the team.
    change(&pool, "UPDATE auth.users SET deleted_at = now()").await;
    assert_eq!(shown(&pool, script("remove", ana, "")).await, ["removed"]);
}

#[sqlx::test(migrations = false)]
async fn the_guide_finds_the_person_without_showing_their_data(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    Person::bia(&pool, "owner").await;
    let two_steps = turn_on_two_steps(&pool, ana.user_id).await;
    let find = block(TEAM, "AS is_the_phone_called");
    for (phone, is_it) in [("+5562900000001", true), ("+5562900000002", false)] {
        let sql = with(&find, &[("email", "ANA@example.com"), ("phone", phone)]);
        let rows = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .fetch_all(&pool)
            .await
            .unwrap();
        let [row] = rows.as_slice() else {
            panic!("{} lines", rows.len());
        };
        assert_eq!(row.get::<Uuid, _>("id"), ana.user_id);
        assert_eq!(row.get::<bool, _>("is_the_phone_called"), is_it);
        assert!(row.get::<Option<String>, _>("two_steps_since").is_some());
        assert_eq!(row.get::<i64, _>("changes_in_7_days"), 0);
        assert!(!row.get::<bool, _>("in_the_team"));
        assert_eq!(row.get::<Uuid, _>("two_steps").to_string(), two_steps);
        assert_eq!(row.len(), 6);
    }

    change(&pool, &script("add", ana.user_id, &two_steps)).await;
    change(&pool, &block(TEAM, "UPDATE auth.platform_members")).await;
    assert!(!team(&pool).await[0]["removed_at"].is_null());
}

/// Why the team comes before the list of closed accounts in a restore.
#[sqlx::test(migrations = false)]
async fn who_a_copy_put_back_in_the_team_closes_after_everybody_is_taken_out(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let ana = Person::ana(&pool).await;
    let two_steps = turn_on_two_steps(&pool, ana.user_id).await;
    change(&pool, &script("add", ana.user_id, &two_steps)).await;
    change(&pool, &script("remove", ana.user_id, "")).await;
    let back = "UPDATE auth.platform_members SET removed_at = NULL";
    change(&pool, back).await;

    let close = account_closure::script("close", &ana, "now");
    let refused = run(&pool, close.clone()).await.unwrap_err();
    assert!(refused.contains("the person is in our team"), "{refused}");
    change(&pool, &block(TEAM, "UPDATE auth.platform_members")).await;
    change(&pool, &close).await;
    let closed = "SELECT deleted_at IS NOT NULL FROM auth.users WHERE id = $1";
    let closed = sqlx::query_scalar(closed).bind(ana.user_id);
    let closed: bool = closed.fetch_one(&pool).await.unwrap();
    assert!(closed);
}

/// Everybody has the six data but Dora: Ana and Bia are approved, and Caio never asked.
async fn brokers(pool: &PgPool) -> [Person; 4] {
    migrate(pool).await.unwrap();
    let ana = Person::ana(pool).await;
    let bia = Person::bia(pool, "owner").await;
    let caio = Person::insert(
        pool,
        "caio@example.com",
        "+5562900000003",
        "39053344705",
        "owner",
    )
    .await;
    let dora = Person::insert(
        pool,
        "dora@example.com",
        "+5562900000004",
        "12345678909",
        "owner",
    )
    .await;
    change(
        pool,
        "INSERT INTO auth.broker_profiles (user_id, full_name, professional_name, document_type, document, creci_number, \
         creci_state, creci_type, created_at, updated_at) \
         SELECT id, 'Pessoa Inventada', 'Inventada', 'cpf', '00000000000', '00000', \
         CASE WHEN email <> 'dora@example.com' THEN 'GO' END, 'individual', now(), now() FROM auth.users",
    )
    .await;
    change(
        pool,
        "INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, creci_number, creci_state, \
         creci_type, decision, source, decided_at, decided_by_user_id, check_again_on, version, created_at, updated_at) \
         SELECT u.id, full_name, professional_name, document_type, document, creci_number, creci_state, creci_type, 'approved', \
         'council_search', now(), gen_random_uuid(), current_date + 90, 1, now(), now() \
         FROM auth.broker_profiles p JOIN auth.users u ON u.id = p.user_id WHERE u.email IN ('ana@example.com', 'bia@example.com')",
    )
    .await;
    [ana, bia, caio, dora]
}

#[sqlx::test(migrations = false)]
async fn after_a_restore_who_was_off_the_air_stays_off(pool: PgPool) {
    let [ana, bia, caio, dora] = brokers(&pool).await;
    let lost = Uuid::now_v7();
    let team_person = Uuid::now_v7();
    let keep = block(CRECI, "auth.creci_check_events");
    let off = [ana.user_id, caio.user_id, dora.user_id, lost].map(|id| id.to_string());
    let people = off.join(", ");
    let sql =
        |people: &str, team: Uuid| with(&keep, &[("people", people), ("team", &team.to_string())]);
    let before = stored(&pool, "auth.creci_checks").await;
    let own = run(&pool, sql(&people, ana.user_id)).await.unwrap_err();
    assert!(own.contains("on their own CRECI"), "{own}");
    assert_eq!(stored(&pool, "auth.creci_checks").await, before);

    let mut after = Value::Null;
    for time in 1..=2 {
        let mut situations = shown(&pool, sql(&people, team_person)).await;
        // The order of the letters is of each database.
        situations.sort();
        assert_eq!(
            situations,
            [
                "TAKE THE ACCOUNT OUT OF THE LISTS",
                "off the air",
                "off the air",
                "signed up after the copy, nothing to do",
            ],
            "{time}"
        );
        let rows = json!([
            stored(&pool, "auth.creci_checks").await,
            stored(&pool, "auth.creci_check_events").await
        ]);
        if time == 2 {
            assert_eq!(rows, after);
        }
        after = rows;
    }
    assert_eq!(after[1].as_array().unwrap().len(), 2);

    let list = shown_ids(&pool, block(CRECI, "AS since")).await;
    let mut barred = [ana.user_id, caio.user_id];
    barred.sort();
    assert_eq!(list, barred);
    let today: bool = sqlx::query_scalar(
        "SELECT barred_at IS NULL AND decision = 'approved' \
         AND check_again_on = (now() AT TIME ZONE 'America/Sao_Paulo')::date FROM auth.creci_checks WHERE user_id = $1",
    )
    .bind(bia.user_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(today);

    let accounts = block(CRECI, "AS person, m.workspace_id AS account");
    let accounts = with(&accounts, &[("people", &dora.user_id.to_string())]);
    assert_eq!(shown_ids(&pool, accounts).await, [dora.user_id]);
    // Nobody is off the air, and the approvals are still checked again today.
    run(&pool, sql("", team_person)).await.unwrap();
}

async fn shown_ids(pool: &PgPool, sql: String) -> Vec<Uuid> {
    let rows = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .fetch_all(pool)
        .await
        .unwrap();
    let mut ids: Vec<Uuid> = rows.iter().map(|row| row.get(0)).collect();
    ids.sort();
    ids
}

#[sqlx::test(migrations = false)]
async fn the_list_only_becomes_open_when_nobody_would_leave_the_air(pool: PgPool) {
    let [ana, bia, caio, _] = brokers(&pool).await;
    let count = block(CRECI, "NOT CHECKED");
    let accounts = [
        ana.workspace_id,
        bia.workspace_id,
        caio.workspace_id,
        Uuid::now_v7(),
    ];
    let accounts = accounts.map(|id| id.to_string()).join(", ");
    let count = with(&count, &[("accounts", &accounts)]);
    let situations = async || {
        let mut found = shown(&pool, count.clone()).await;
        found.sort();
        found
    };
    let unknown = "not an open individual account";
    assert_eq!(situations().await, ["NOT CHECKED", "checked", unknown]);

    let off_the_air = || shown_ids(&pool, block(CRECI, "AS since"));
    assert!(off_the_air().await.is_empty());
    let changed = format!(
        "UPDATE auth.broker_profiles SET creci_number = '00001' WHERE user_id = '{}'",
        ana.user_id
    );
    change(&pool, &changed).await;
    let all = ["NOT CHECKED", "checked", unknown, "off the air"];
    assert_eq!(situations().await, all);
    assert_eq!(off_the_air().await, [ana.user_id]);
}
