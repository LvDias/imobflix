use async_trait::async_trait;
use shared_kernel::{SignedInUser, UseCaseError};
use sqlx::{PgConnection, PgPool};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::departure::spend_identity;
use super::postgres_platform_access;
use crate::application::current_password::CurrentPasswordCheck;
use crate::application::identity::ConfirmedIdentity;
use crate::application::repositories::traits::platform_entry_repository::{
    PlatformEntryRepository, PlatformStanding,
};

const ENTRY_LASTS: Duration = Duration::hours(4);

pub struct PostgresPlatformEntryRepository {
    pool: PgPool,
}

impl PostgresPlatformEntryRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PlatformEntryRepository for PostgresPlatformEntryRepository {
    async fn standing(
        &self,
        user: &SignedInUser,
        now: OffsetDateTime,
    ) -> Result<Option<PlatformStanding>, UseCaseError> {
        postgres_platform_access::standing(&self.pool, user, now).await
    }

    async fn enter(
        &self,
        identity: &ConfirmedIdentity,
        now: OffsetDateTime,
    ) -> Result<OffsetDateTime, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let expires_at = insert_entry(&mut tx, identity, now).await?;
        tx.commit().await?;
        Ok(expires_at)
    }
}

/// The end of the entry, in one transaction with the code that it spends. Unlike in a departure, the password
/// alone is never enough, and the enrolment has to be the one that we wrote in the row of the team, now and not
/// when the request began. An error takes the transaction back, and with it the code.
async fn insert_entry(
    conn: &mut PgConnection,
    identity: &ConfirmedIdentity,
    now: OffsetDateTime,
) -> Result<OffsetDateTime, UseCaseError> {
    let Some(second) = &identity.second else {
        return Err(UseCaseError::TwoFactorRequired);
    };
    // Held until the end: a new password waits for this entry, or this entry does not open with the old one.
    let user = sqlx::query(
        "SELECT 1 FROM auth.users WHERE id = $1 AND password_hash = $2 AND deleted_at IS NULL FOR SHARE",
    )
    .bind(identity.user.id())
    .bind(identity.user.password_hash())
    .fetch_optional(&mut *conn)
    .await?;
    if user.is_none() {
        return Err(CurrentPasswordCheck::wrong());
    }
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
}
