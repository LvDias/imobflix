use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_notice_repository::insert_notice;
use super::postgres_person_event_repository::insert_person_event;
use crate::application::repositories::traits::TwoFactorRepository;
use crate::enterprise::entities::{Notice, PersonEvent, RecoveryCode, SecondFactor, TwoFactor};

pub struct PostgresTwoFactorRepository {
    pool: PgPool,
}

impl PostgresTwoFactorRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// `ticket_hash` is of the sign-in attempt. Anything else that takes a code gives none, and then it works only once.
pub(super) async fn consume(
    conn: &mut PgConnection,
    id: Uuid,
    factor: SecondFactor,
    ticket_hash: Option<&str>,
    now: OffsetDateTime,
) -> Result<Option<u64>, UseCaseError> {
    let enabled = sqlx::query(
        "SELECT 1 FROM auth.two_factors WHERE id = $1 AND enabled_at IS NOT NULL FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    if enabled.is_none() {
        return Ok(None);
    }
    let consumed = match factor {
        SecondFactor::Totp { step } => sqlx::query(
            "UPDATE auth.two_factors SET last_used_step = $2 WHERE id = $1 AND last_used_step < $2",
        )
        .bind(id)
        .bind(step)
        .execute(&mut *conn)
        .await?,
        SecondFactor::RecoveryCode { id: code_id } => {
            sqlx::query(
                "UPDATE auth.recovery_codes SET used_at = $3, used_ticket_hash = $4 \
                 WHERE id = $2 AND two_factor_id = $1 AND used_at IS NULL",
            )
            .bind(id)
            .bind(code_id)
            .bind(now)
            .bind(ticket_hash)
            .execute(&mut *conn)
            .await?
        }
    };
    if consumed.rows_affected() == 0 {
        return Ok(None);
    }
    let left: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM auth.recovery_codes WHERE two_factor_id = $1 AND used_at IS NULL",
    )
    .bind(id)
    .fetch_one(conn)
    .await?;
    Ok(Some(left.unsigned_abs()))
}

#[async_trait]
impl TwoFactorRepository for PostgresTwoFactorRepository {
    async fn find_by_user_id(&self, user_id: Uuid) -> Result<Option<TwoFactor>, UseCaseError> {
        let found: Option<(Uuid, Vec<u8>, bool)> = sqlx::query_as(
            "SELECT id, encrypted_secret, enabled_at IS NOT NULL FROM auth.two_factors WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some((id, encrypted_secret, enabled)) = found else {
            return Ok(None);
        };
        let codes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, code_hash FROM auth.recovery_codes \
             WHERE two_factor_id = $1 AND used_at IS NULL ORDER BY id",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        let codes = codes
            .into_iter()
            .map(|(id, hash)| RecoveryCode { id, hash })
            .collect();
        Ok(Some(TwoFactor::restore(
            id,
            user_id,
            encrypted_secret,
            enabled,
            codes,
        )))
    }

    async fn start_setup(
        &self,
        two_factor: &TwoFactor,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let started = sqlx::query(
            "INSERT INTO auth.two_factors AS t (id, user_id, encrypted_secret, created_at) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (user_id) DO UPDATE \
             SET id = excluded.id, encrypted_secret = excluded.encrypted_secret, created_at = excluded.created_at \
             WHERE t.enabled_at IS NULL",
        )
        .bind(two_factor.id())
        .bind(two_factor.user_id())
        .bind(two_factor.encrypted_secret())
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(started.rows_affected() == 1)
    }

    async fn enable(
        &self,
        id: Uuid,
        used_step: i64,
        recovery_codes: &[RecoveryCode],
        now: OffsetDateTime,
        event: &PersonEvent,
        notice: &Notice,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let enabled = sqlx::query(
            "UPDATE auth.two_factors SET enabled_at = $2, last_used_step = $3 \
             WHERE id = $1 AND enabled_at IS NULL",
        )
        .bind(id)
        .bind(now)
        .bind(used_step)
        .execute(&mut *tx)
        .await?;
        if enabled.rows_affected() == 0 {
            return Ok(false);
        }
        for code in recovery_codes {
            sqlx::query(
                "INSERT INTO auth.recovery_codes (id, two_factor_id, code_hash, created_at) \
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(code.id)
            .bind(id)
            .bind(&code.hash)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        insert_person_event(&mut tx, event).await?;
        insert_notice(&mut tx, notice).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn find_used_by_ticket(
        &self,
        id: Uuid,
        ticket_hash: &str,
    ) -> Result<Vec<RecoveryCode>, UseCaseError> {
        let codes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, code_hash FROM auth.recovery_codes \
             WHERE two_factor_id = $1 AND used_ticket_hash = $2 ORDER BY id",
        )
        .bind(id)
        .bind(ticket_hash)
        .fetch_all(&self.pool)
        .await?;
        Ok(codes
            .into_iter()
            .map(|(id, hash)| RecoveryCode { id, hash })
            .collect())
    }

    async fn consume(
        &self,
        id: Uuid,
        factor: SecondFactor,
        ticket_hash: &str,
        now: OffsetDateTime,
        event: Option<&PersonEvent>,
    ) -> Result<Option<u64>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let Some(left) = consume(&mut tx, id, factor, Some(ticket_hash), now).await? else {
            return Ok(None);
        };
        if let Some(event) = event {
            insert_person_event(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(Some(left))
    }

    async fn disable(
        &self,
        id: Uuid,
        factor: SecondFactor,
        now: OffsetDateTime,
        event: &PersonEvent,
        notice: &Notice,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if consume(&mut tx, id, factor, None, now).await?.is_none() {
            return Ok(false);
        }
        sqlx::query("DELETE FROM auth.two_factors WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        insert_person_event(&mut tx, event).await?;
        insert_notice(&mut tx, notice).await?;
        tx.commit().await?;
        Ok(true)
    }
}
