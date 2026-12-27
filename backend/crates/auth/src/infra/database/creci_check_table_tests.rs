//! The rules that the tables of the check of the CRECI hold by themselves, whatever the code says.

use sqlx::PgPool;
use uuid::Uuid;

use crate::test_support::insert_user;

const EMPTY: &str = "asked_at = NULL, card_workspace_id = NULL, card_key = NULL, decision = NULL, reason = NULL, \
    message = NULL, source = NULL, decided_at = NULL, decided_by_user_id = NULL, check_again_on = NULL, barred_at = NULL";
const WAITING: &str = "asked_at = now(), card_workspace_id = gen_random_uuid(), card_key = 'x'";
const APPROVED: &str = "decision = 'approved', source = 'council_search', decided_at = now(), \
    decided_by_user_id = gen_random_uuid(), check_again_on = '2027-01-01'";
const REFUSED: &str =
    "decision = 'refused', decided_at = now(), decided_by_user_id = gen_random_uuid()";
const SUSPENDED: &str =
    "decision = 'suspended', decided_at = now(), decided_by_user_id = gen_random_uuid()";

/// The later assignments take the place of the ones with the same name in `EMPTY`.
fn set(parts: &[&str]) -> String {
    let mut columns: Vec<(&str, &str)> = Vec::new();
    for part in [&[EMPTY][..], parts].concat() {
        for (name, value) in part.split(", ").filter_map(|one| one.split_once(" = ")) {
            columns.retain(|(known, _)| *known != name.trim());
            columns.push((name.trim(), value));
        }
    }
    let columns = columns
        .iter()
        .map(|(name, value)| format!("{name} = {value}"));
    let columns = columns.collect::<Vec<_>>().join(", ");
    format!("UPDATE auth.creci_checks SET {columns}")
}

/// The code of the error, or nothing when it was accepted.
async fn answer(pool: &PgPool, sql: String) -> Option<String> {
    let error = sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .err()?;
    let code = error.as_database_error().and_then(|error| error.code());
    Some(code.unwrap().into_owned())
}

async fn insert_waiting(pool: &PgPool) -> Uuid {
    let ana = insert_user(pool, "ana@example.com", "62900000001").await;
    sqlx::query(
        "INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, creci_number, \
         creci_state, creci_type, card_workspace_id, card_key, asked_at, version, created_at, updated_at) \
         VALUES ($1, 'Ana Exemplo', 'Ana', 'cpf', '52998224725', '00000', 'GO', 'individual', $1, 'x', now(), 1, now(), now())",
    )
    .bind(ana)
    .execute(pool)
    .await
    .unwrap();
    ana
}

#[sqlx::test(migrations = "./migrations")]
async fn a_check_is_only_in_a_state_that_exists(pool: PgPool) {
    let ana = insert_waiting(&pool).await;
    let barred = "barred_at = now()";
    let of_the_number = "reason = 'not_found'";
    let own = format!("decided_by_user_id = '{ana}'");
    let own = own.as_str();
    for accepted in [
        &[WAITING][..],
        &[APPROVED],
        // Asked again, after an approval that a change of the data ended.
        &[APPROVED, WAITING, barred],
        &[REFUSED, "reason = 'card_unreadable'"],
        &[REFUSED, of_the_number, barred],
        &[REFUSED, of_the_number, barred, WAITING],
        &[
            SUSPENDED,
            "reason = 'other', message = 'dez letras'",
            barred,
        ],
    ] {
        assert_eq!(answer(&pool, set(accepted)).await, None, "{accepted:?}");
    }
    for refused in [
        &[EMPTY][..],
        &[WAITING, barred, "card_key = NULL"],
        &[
            APPROVED,
            "card_key = 'x', card_workspace_id = gen_random_uuid()",
        ],
        &[APPROVED, barred],
        &[APPROVED, WAITING],
        &[APPROVED, "check_again_on = NULL"],
        &[APPROVED, "source = NULL"],
        &[APPROVED, "decided_by_user_id = NULL"],
        &[APPROVED, "decided_at = NULL"],
        &[APPROVED, of_the_number],
        &[APPROVED, own],
        &[WAITING, "check_again_on = '2027-01-01'"],
        &[WAITING, "decided_at = now()"],
        &[WAITING, of_the_number],
        &[WAITING, "creci_type = 'intern'"],
        &[REFUSED, barred],
        &[REFUSED, of_the_number],
        &[REFUSED, "reason = 'reported'", barred],
        &[REFUSED, "reason = 'other'", barred],
        &[REFUSED, "reason = 'other', message = 'nove let.'", barred],
        &[REFUSED, of_the_number, "message = 'dez letras'", barred],
        &[SUSPENDED, of_the_number],
        &[SUSPENDED, "reason = 'card_unreadable'", barred],
        &[SUSPENDED, "reason = 'invented'", barred],
    ] {
        let code = answer(&pool, set(refused)).await;
        assert_eq!(code.as_deref(), Some("23514"), "{refused:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_event_says_who_did_it_and_nobody_acts_on_their_own(pool: PgPool) {
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let own = format!("'{ana}'");
    let event = async |team: &str, event: &str, reason: &str, message: &str, source: &str| {
        // The version of the text that the person read, only when it was the person.
        let sql = format!(
            "INSERT INTO auth.creci_check_events VALUES (gen_random_uuid(), '{ana}', {team}, {event}, '00000', 'GO', \
             {reason}, {message}, {source}, CASE WHEN {event} = 'asked' THEN 1 END, gen_random_uuid(), now())"
        );
        answer(&pool, sql).await
    };
    let team = "gen_random_uuid()";
    for (who, what, reason, message, source) in [
        ("NULL", "'asked'", "NULL", "NULL", "NULL"),
        (team, "'card_opened'", "NULL", "NULL", "NULL"),
        (team, "'card_shown'", "NULL", "NULL", "NULL"),
        (team, "'approved'", "NULL", "NULL", "'council_contact'"),
        (team, "'refused'", "'not_active'", "NULL", "NULL"),
        (team, "'suspended'", "'other'", "'dez letras'", "NULL"),
    ] {
        let code = event(who, what, reason, message, source).await;
        assert_eq!(code, None, "{what}");
    }
    for (who, what, reason, message, source) in [
        (team, "'asked'", "NULL", "NULL", "NULL"),
        ("NULL", "'card_opened'", "NULL", "NULL", "NULL"),
        (own.as_str(), "'card_opened'", "NULL", "NULL", "NULL"),
        (team, "'approved'", "NULL", "NULL", "NULL"),
        (team, "'refused'", "NULL", "NULL", "NULL"),
        (team, "'refused'", "'other'", "NULL", "NULL"),
        (team, "'suspended'", "'not_found'", "'dez letras'", "NULL"),
        (team, "'refused'", "'reported'", "NULL", "NULL"),
        (team, "'suspended'", "'card_unreadable'", "NULL", "NULL"),
        (team, "'looked'", "NULL", "NULL", "NULL"),
    ] {
        let code = event(who, what, reason, message, source).await;
        assert_eq!(code.as_deref(), Some("23514"), "{who} {what} {reason}");
    }
    for wrong in [
        "consent_version = NULL WHERE event = 'asked'",
        "consent_version = 1 WHERE event = 'card_opened'",
    ] {
        let changed = format!("UPDATE auth.creci_check_events SET {wrong}");
        let code = answer(&pool, changed).await;
        assert_eq!(code.as_deref(), Some("23514"), "{wrong}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_person_is_in_the_team_once_and_may_come_back(pool: PgPool) {
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
    let enter = format!(
        "INSERT INTO auth.platform_members VALUES (gen_random_uuid(), '{ana}', gen_random_uuid(), now(), NULL)"
    );
    assert_eq!(answer(&pool, enter.clone()).await, None);
    let twice = answer(&pool, enter.clone()).await;
    assert_eq!(twice.as_deref(), Some("23505"));
    let leave = "UPDATE auth.platform_members SET removed_at = now()";
    assert_eq!(answer(&pool, leave.into()).await, None);
    assert_eq!(answer(&pool, enter).await, None);

    for (lasts, code) in [
        ("4 hours", None),
        ("4 hours 1 second", Some("23514")),
        ("0 hours", Some("23514")),
    ] {
        let entry = format!(
            "INSERT INTO auth.platform_entries VALUES (gen_random_uuid(), '{ana}', gen_random_uuid(), now(), now() + interval '{lasts}')"
        );
        assert_eq!(answer(&pool, entry).await.as_deref(), code, "{lasts}");
    }
}
