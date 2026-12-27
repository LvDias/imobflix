// Of part B1 of `docs/product/creci-review.md`, section 10. It uses `insert_entry` and `entered_until`, and changes nothing in them.
#![allow(
    dead_code,
    reason = "part B1 of the CRECI check uses it; this line leaves with it"
)]

use shared_kernel::{SignedInUser, UseCaseError};
use sqlx::PgConnection;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::departure::spend_identity;
use crate::application::identity::ConfirmedIdentity;

const ENTRY_LASTS: Duration = Duration::hours(4);

/// The end of the entry, in one transaction with the code that it spends. Unlike in a departure, the password
/// alone is never enough, and the enrolment has to be the one that we wrote in the row of the team, now and not
/// when the request began. An error takes the transaction back, and with it the code.
pub async fn insert_entry(
    conn: &mut PgConnection,
    identity: &ConfirmedIdentity,
    now: OffsetDateTime,
) -> Result<OffsetDateTime, UseCaseError> {
    let Some(second) = &identity.second else {
        return Err(UseCaseError::TwoFactorRequired);
    };
    spend_identity(conn, identity, now).await?;
    let expires_at = now + ENTRY_LASTS;
    let inserted = sqlx::query(
        "INSERT INTO auth.platform_entries (id, user_id, session_id, entered_at, expires_at) \
         SELECT $1, user_id, $3, $4, $5 FROM auth.platform_members \
         WHERE user_id = $2 AND removed_at IS NULL AND two_factor_id = $6",
    )
    .bind(Uuid::now_v7())
    .bind(identity.user.id())
    .bind(identity.session_id)
    .bind(now)
    .bind(expires_at)
    .bind(second.two_factor_id)
    .execute(conn)
    .await?;
    match inserted.rows_affected() {
        0 => Err(UseCaseError::TwoFactorRequired),
        _ => Ok(expires_at),
    }
}

/// None without a valid entry of this session, or when the person is not of the team any more, or has another
/// enrolment of the two steps. An entry from before the person was put back in the team is over: it may be the one
/// of a stolen session.
pub async fn entered_until(
    conn: &mut PgConnection,
    user: &SignedInUser,
    now: OffsetDateTime,
) -> Result<Option<OffsetDateTime>, UseCaseError> {
    let until = sqlx::query_scalar(
        "SELECT max(e.expires_at) FROM auth.platform_entries e \
         JOIN auth.platform_members m ON m.user_id = e.user_id AND m.removed_at IS NULL AND m.added_at <= e.entered_at \
         JOIN auth.two_factors t ON t.id = m.two_factor_id AND t.user_id = m.user_id AND t.enabled_at IS NOT NULL \
         WHERE e.user_id = $1 AND e.session_id = $2 AND e.expires_at > $3",
    )
    .bind(user.user_id)
    .bind(user.session_id)
    .bind(now)
    .fetch_one(conn)
    .await?;
    Ok(until)
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use sqlx::PgPool;

    use super::*;
    use crate::infra::crypto::AwsLcTotp;
    use crate::test_support::{context, insert_user};

    async fn enter(pool: &PgPool, identity: &ConfirmedIdentity) -> Result<(), &'static str> {
        let mut tx = pool.begin().await.unwrap();
        match insert_entry(&mut tx, identity, clock::now()).await {
            Ok(_) => tx.commit().await.unwrap(),
            Err(UseCaseError::TwoFactorRequired) => return Err("two_factor_required"),
            Err(UseCaseError::CodeInvalid) => return Err("code_invalid"),
            Err(error) => panic!("{error}"),
        }
        Ok(())
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_entry_wants_the_enrolment_of_the_team_and_spends_its_code_once(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let context = context(pool.clone());
        let signed_in = SignedInUser {
            user_id: ana,
            session_id: Uuid::now_v7(),
        };
        let now = clock::now();
        let confirm = async |code: Option<&str>| {
            let identity = context.confirm_identity(&signed_in, "senhalonga1!", code, "ip", now);
            identity.await.unwrap()
        };
        let (setup, secret) = context.two_factor_codes().start(ana).unwrap();
        let of_the_team =
            "INSERT INTO auth.platform_members VALUES (gen_random_uuid(), $1, $2, now(), NULL)";
        sqlx::query(of_the_team)
            .bind(ana)
            .bind(setup.id())
            .execute(&pool)
            .await
            .unwrap();

        let password_alone = confirm(None).await;
        let refused = enter(&pool, &password_alone).await;
        assert_eq!(refused, Err("two_factor_required"));

        sqlx::query(
            "INSERT INTO auth.two_factors (id, user_id, encrypted_secret, created_at, enabled_at, last_used_step) \
             VALUES ($1, $2, $3, now(), now(), 0)",
        )
        .bind(setup.id())
        .bind(ana)
        .bind(setup.encrypted_secret())
        .execute(&pool)
        .await
        .unwrap();
        let code = AwsLcTotp::code(&secret, now.unix_timestamp() / 30);
        let identity = confirm(Some(&code)).await;

        // Another enrolment in the row of the team, and then nobody there.
        for change in [
            "UPDATE auth.platform_members SET two_factor_id = gen_random_uuid()",
            "UPDATE auth.platform_members SET two_factor_id = (SELECT id FROM auth.two_factors), removed_at = now()",
        ] {
            sqlx::query(change).execute(&pool).await.unwrap();
            let refused = enter(&pool, &identity).await;
            assert_eq!(refused, Err("two_factor_required"), "{change}");
        }

        let back = "UPDATE auth.platform_members SET removed_at = NULL";
        sqlx::query(back).execute(&pool).await.unwrap();
        // The refusals above did not spend it.
        assert_eq!(enter(&pool, &identity).await, Ok(()));
        assert_eq!(enter(&pool, &identity).await, Err("code_invalid"));
        let entries: Vec<(Uuid, Uuid)> =
            sqlx::query_as("SELECT user_id, session_id FROM auth.platform_entries")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(entries, [(ana, signed_in.session_id)]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn an_entry_ends_with_its_time_its_session_its_enrolment_and_its_place_in_the_team(
        pool: PgPool,
    ) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let signed_in = SignedInUser {
            user_id: ana,
            session_id: Uuid::now_v7(),
        };
        let run = async |sql: &'static str| {
            let query = sqlx::query(sql).bind(ana).bind(signed_in.session_id);
            query.execute(&pool).await.unwrap();
        };
        let entered = async |user: &SignedInUser, after: Duration| {
            let mut conn = pool.acquire().await.unwrap();
            let until = entered_until(&mut conn, user, clock::now() + after).await;
            until.unwrap().is_some()
        };
        run(
            "WITH setup AS (INSERT INTO auth.two_factors (id, user_id, encrypted_secret, created_at, enabled_at, last_used_step) \
             SELECT gen_random_uuid(), $1, 'x', now(), now(), 0 WHERE $2::uuid IS NOT NULL RETURNING id), \
             team AS (INSERT INTO auth.platform_members SELECT gen_random_uuid(), $1, id, now() - interval '1 day', NULL FROM setup) \
             INSERT INTO auth.platform_entries VALUES \
             (gen_random_uuid(), $1, $2, now() - interval '1 hour', now() + interval '3 hours')",
        )
        .await;
        assert!(entered(&signed_in, Duration::ZERO).await);

        assert!(!entered(&signed_in, Duration::hours(3)).await);
        let another = SignedInUser {
            session_id: Uuid::now_v7(),
            ..signed_in
        };
        assert!(!entered(&another, Duration::ZERO).await);

        // Removed and put back since, with the same enrolment.
        run("UPDATE auth.platform_members SET added_at = now() WHERE user_id = $1 AND $2::uuid IS NOT NULL").await;
        assert!(!entered(&signed_in, Duration::ZERO).await);
        run("UPDATE auth.platform_members SET added_at = now() - interval '1 day' WHERE user_id = $1 AND $2::uuid IS NOT NULL").await;
        assert!(entered(&signed_in, Duration::ZERO).await);
        for ends in [
            "UPDATE auth.platform_members SET removed_at = now() WHERE user_id = $1 AND $2::uuid IS NOT NULL",
            "UPDATE auth.platform_members SET removed_at = NULL, two_factor_id = $2 WHERE user_id = $1",
        ] {
            run(ends).await;
            assert!(!entered(&signed_in, Duration::ZERO).await, "{ends}");
        }
    }
}
