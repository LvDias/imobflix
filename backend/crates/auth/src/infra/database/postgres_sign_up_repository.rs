use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{Acquire, PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_person_event_repository::insert_person_event;
use crate::application::repositories::traits::{Confirmation, SignUpRepository};
use crate::enterprise::entities::{
    MARKETING_CONSENT_VERSION, MarketingConsent, PersonEvent, ResendBlock, SignUp,
    VerificationCode, VerificationCodeData,
};
use crate::enterprise::value_objects::{ContactAddress, ContactChannel, Phone};

pub struct PostgresSignUpRepository {
    pool: PgPool,
}

impl PostgresSignUpRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct CodeRow {
    id: Uuid,
    user_id: Uuid,
    channel: String,
    code_hash: String,
    attempts: i32,
    expires_at: Option<OffsetDateTime>,
    consumed_at: Option<OffsetDateTime>,
    resend_at: Option<OffsetDateTime>,
    resend_block: Option<String>,
}

impl TryFrom<CodeRow> for VerificationCode {
    type Error = UseCaseError;

    fn try_from(row: CodeRow) -> Result<Self, Self::Error> {
        Ok(VerificationCode::restore(
            row.id,
            VerificationCodeData {
                user_id: row.user_id,
                channel: ContactChannel::parse(&row.channel)?,
                code_hash: row.code_hash,
                attempts: row.attempts,
                expires_at: row.expires_at,
                is_consumed: row.consumed_at.is_some(),
                resend_at: row.resend_at,
                resend_block: row.resend_block.as_deref().and_then(ResendBlock::parse),
            },
        ))
    }
}

pub(super) async fn store_code(
    conn: &mut PgConnection,
    code: &VerificationCode,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO auth.verification_codes (user_id, channel, id, code_hash, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $5) \
         ON CONFLICT (user_id, channel) DO UPDATE SET id = EXCLUDED.id, code_hash = EXCLUDED.code_hash, \
         attempts = 0, expires_at = NULL, consumed_at = NULL, resend_at = NULL, resend_block = NULL, \
         created_at = EXCLUDED.created_at, updated_at = EXCLUDED.updated_at",
    )
    .bind(code.user_id())
    .bind(code.channel().as_str())
    .bind(code.id())
    .bind(code.code_hash())
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

pub(super) async fn consume_code(
    conn: &mut PgConnection,
    code_id: Uuid,
    now: OffsetDateTime,
) -> Result<bool, UseCaseError> {
    let consumed = sqlx::query(
        "UPDATE auth.verification_codes SET consumed_at = $2, updated_at = $2 \
         WHERE id = $1 AND consumed_at IS NULL",
    )
    .bind(code_id)
    .bind(now)
    .execute(conn)
    .await?
    .rows_affected();
    Ok(consumed == 1)
}

pub(super) async fn release_phone_of_unfinished_sign_ups(
    conn: &mut PgConnection,
    phone: &str,
    user_id: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('auth.users.phone:' || $1, 0))")
        .bind(phone)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE auth.users SET phone_verified_at = NULL, updated_at = $3 \
         WHERE phone = $1 AND id <> $2 AND phone_verified_at IS NOT NULL \
         AND email_verified_at IS NULL AND deleted_at IS NULL",
    )
    .bind(phone)
    .bind(user_id)
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

#[async_trait]
impl SignUpRepository for PostgresSignUpRepository {
    async fn create(
        &self,
        sign_up: &SignUp,
        password_hash: &str,
        codes: &[&VerificationCode],
    ) -> Result<(), UseCaseError> {
        let consent = sign_up.marketing_consent();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, \
             terms_version, terms_accepted_at, marketing_consent_version, marketing_consented_at, \
             created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $8, $8)",
        )
        .bind(sign_up.id())
        .bind(sign_up.name())
        .bind(sign_up.email().address())
        .bind(sign_up.email().normalized())
        .bind(sign_up.phone().as_e164())
        .bind(password_hash)
        .bind(sign_up.terms_version())
        .bind(sign_up.created_at())
        .bind(consent.then_some(MARKETING_CONSENT_VERSION))
        .bind(consent.then_some(sign_up.created_at()))
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO auth.terms_acceptances (user_id, version, accepted_at) VALUES ($1, $2, $3)",
        )
        .bind(sign_up.id())
        .bind(sign_up.terms_version())
        .bind(sign_up.created_at())
        .execute(&mut *tx)
        .await?;
        for code in codes {
            store_code(&mut tx, code, sign_up.created_at()).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn find_code(
        &self,
        user_id: Uuid,
        channel: ContactChannel,
    ) -> Result<Option<VerificationCode>, UseCaseError> {
        sqlx::query_as::<_, CodeRow>(
            "SELECT id, user_id, channel, code_hash, attempts, expires_at, consumed_at, resend_at, resend_block \
             FROM auth.verification_codes WHERE user_id = $1 AND channel = $2",
        )
        .bind(user_id)
        .bind(channel.as_str())
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn replace_code(
        &self,
        code: &VerificationCode,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        store_code(&mut conn, code, now).await
    }

    async fn replace_phone(
        &self,
        phone: &Phone,
        code: &VerificationCode,
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        store_code(&mut tx, code, now).await?;
        let updated = sqlx::query(
            "UPDATE auth.users SET phone = $2, updated_at = $3 \
             WHERE id = $1 AND phone_verified_at IS NULL AND deleted_at IS NULL",
        )
        .bind(code.user_id())
        .bind(phone.as_e164())
        .bind(now)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if updated == 0 {
            return Ok(false);
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn mark_sent(
        &self,
        code_id: Uuid,
        expires_at: OffsetDateTime,
        resend_at: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE auth.verification_codes SET expires_at = $2, resend_at = $3 WHERE id = $1",
        )
        .bind(code_id)
        .bind(expires_at)
        .bind(resend_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn delay_resend(
        &self,
        user_id: Uuid,
        channel: ContactChannel,
        resend_at: OffsetDateTime,
        block: Option<ResendBlock>,
    ) -> Result<(), UseCaseError> {
        sqlx::query(
            "UPDATE auth.verification_codes SET resend_at = $3, resend_block = $4 \
             WHERE user_id = $1 AND channel = $2",
        )
        .bind(user_id)
        .bind(channel.as_str())
        .bind(resend_at)
        .bind(block.map(ResendBlock::as_str))
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn count_attempt(
        &self,
        code_id: Uuid,
        max_attempts: i32,
    ) -> Result<Option<i32>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "UPDATE auth.verification_codes SET attempts = attempts + 1 \
             WHERE id = $1 AND consumed_at IS NULL AND attempts < $2 RETURNING attempts",
        )
        .bind(code_id)
        .bind(max_attempts)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn confirm(
        &self,
        code: &VerificationCode,
        address: &ContactAddress,
        now: OffsetDateTime,
    ) -> Result<Confirmation, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if !consume_code(&mut tx, code.id(), now).await? {
            return Ok(Confirmation::Refused);
        }
        let verify = match address {
            ContactAddress::Email(_) => {
                "UPDATE auth.users SET email_verified_at = $3, updated_at = $3 \
                 WHERE id = $1 AND email_normalized = $2 AND email_verified_at IS NULL AND deleted_at IS NULL \
                 RETURNING email_verified_at IS NOT NULL AND phone_verified_at IS NOT NULL"
            }
            ContactAddress::Phone(phone) => {
                release_phone_of_unfinished_sign_ups(&mut tx, phone.as_e164(), code.user_id(), now)
                    .await?;
                "UPDATE auth.users SET phone_verified_at = $3, updated_at = $3 \
                 WHERE id = $1 AND phone = $2 AND phone_verified_at IS NULL AND deleted_at IS NULL \
                 RETURNING email_verified_at IS NOT NULL AND phone_verified_at IS NOT NULL"
            }
        };
        let mut savepoint = tx.begin().await?;
        let verified = sqlx::query_scalar::<_, bool>(verify)
            .bind(code.user_id())
            .bind(address.unique_value())
            .bind(now)
            .fetch_optional(&mut *savepoint)
            .await;
        match verified {
            Ok(Some(is_completed)) => {
                savepoint.commit().await?;
                tx.commit().await?;
                Ok(Confirmation::Confirmed { is_completed })
            }
            Ok(None) => Ok(Confirmation::Refused),
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
                if address.channel() == ContactChannel::Email {
                    return Ok(Confirmation::Refused);
                }
                savepoint.rollback().await?;
                tx.commit().await?;
                Ok(Confirmation::InUse)
            }
            Err(error) => Err(error.into()),
        }
    }

    async fn find_marketing_consent(
        &self,
        user_id: Uuid,
    ) -> Result<Option<MarketingConsent>, UseCaseError> {
        let consent: Option<(String, OffsetDateTime)> = sqlx::query_as(
            "SELECT marketing_consent_version, marketing_consented_at FROM auth.users \
             WHERE id = $1 AND marketing_consented_at IS NOT NULL AND marketing_revoked_at IS NULL \
             AND deleted_at IS NULL",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(consent.map(|(version, granted_at)| MarketingConsent {
            version,
            granted_at,
        }))
    }

    async fn save_marketing_consent(
        &self,
        user_id: Uuid,
        granted: bool,
        now: OffsetDateTime,
        event: &PersonEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let change = if granted {
            sqlx::query(
                "UPDATE auth.users SET marketing_consent_version = $3, marketing_consented_at = $2, \
                 marketing_revoked_at = NULL, updated_at = $2 \
                 WHERE id = $1 AND (marketing_consented_at IS NULL OR marketing_revoked_at IS NOT NULL) \
                 AND deleted_at IS NULL",
            )
            .bind(user_id)
            .bind(now)
            .bind(MARKETING_CONSENT_VERSION)
        } else {
            sqlx::query(
                "UPDATE auth.users SET marketing_revoked_at = $2, updated_at = $2 \
                 WHERE id = $1 AND marketing_consented_at IS NOT NULL AND marketing_revoked_at IS NULL \
                 AND deleted_at IS NULL",
            )
            .bind(user_id)
            .bind(now)
        };
        let changed = change.execute(&mut *tx).await?.rows_affected();
        if changed == 1 {
            insert_person_event(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}
