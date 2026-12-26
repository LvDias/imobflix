use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{Acquire, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_notice_repository::insert_notice;
use super::postgres_person_event_repository::insert_person_event;
use super::postgres_sign_up_repository::{
    consume_code, release_phone_of_unfinished_sign_ups, store_code,
};
use crate::application::repositories::traits::{ContactChangeOutcome, ContactChangeRepository};
use crate::enterprise::entities::{ContactChange, Notice, PersonEvent, VerificationCode};
use crate::enterprise::value_objects::{ContactAddress, ContactChannel, Email, Phone};

pub struct PostgresContactChangeRepository {
    pool: PgPool,
}

impl PostgresContactChangeRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ChangeRow {
    session_id: Uuid,
    address: String,
    address_normalized: String,
    created_at: OffsetDateTime,
}

#[async_trait]
impl ContactChangeRepository for PostgresContactChangeRepository {
    async fn save(
        &self,
        change: &ContactChange,
        code: &VerificationCode,
        checked_password_hash: &str,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let user = sqlx::query(
            "SELECT 1 FROM auth.users WHERE id = $1 AND password_hash = $2 AND deleted_at IS NULL FOR UPDATE",
        )
        .bind(change.user_id())
        .bind(checked_password_hash)
        .fetch_optional(&mut *tx)
        .await?;
        if user.is_none() {
            return Ok(false);
        }
        store_code(&mut tx, code, change.created_at()).await?;
        sqlx::query(
            "INSERT INTO auth.contact_changes (user_id, channel, session_id, address, address_normalized, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (user_id, channel) DO UPDATE SET session_id = excluded.session_id, \
             address = excluded.address, address_normalized = excluded.address_normalized, \
             created_at = excluded.created_at",
        )
        .bind(change.user_id())
        .bind(code.channel().as_str())
        .bind(change.session_id())
        .bind(change.address().as_typed())
        .bind(change.address().unique_value())
        .bind(change.created_at())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn find(
        &self,
        user_id: Uuid,
        channel: ContactChannel,
    ) -> Result<Option<ContactChange>, UseCaseError> {
        let row = sqlx::query_as::<_, ChangeRow>(
            "SELECT session_id, address, address_normalized, created_at \
             FROM auth.contact_changes WHERE user_id = $1 AND channel = $2",
        )
        .bind(user_id)
        .bind(channel.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| {
            let address = match channel {
                ContactChannel::Email => {
                    ContactAddress::Email(Email::restore(row.address, row.address_normalized))
                }
                ContactChannel::Phone => ContactAddress::Phone(Phone::restore(row.address)),
            };
            ContactChange::restore(user_id, row.session_id, address, row.created_at)
        }))
    }

    async fn apply(
        &self,
        change: &ContactChange,
        code: &VerificationCode,
        event: &PersonEvent,
        notice: &Notice,
        now: OffsetDateTime,
    ) -> Result<ContactChangeOutcome, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT 1 FROM auth.users WHERE id = $1 FOR UPDATE")
            .bind(change.user_id())
            .execute(&mut *tx)
            .await?;
        if !consume_code(&mut tx, code.id(), now).await? {
            return Ok(ContactChangeOutcome::Refused);
        }
        sqlx::query("DELETE FROM auth.contact_changes WHERE user_id = $1 AND channel = $2")
            .bind(change.user_id())
            .bind(code.channel().as_str())
            .execute(&mut *tx)
            .await?;
        if let ContactAddress::Phone(phone) = change.address() {
            release_phone_of_unfinished_sign_ups(&mut tx, phone.as_e164(), change.user_id(), now)
                .await?;
        }
        let update = match change.address() {
            ContactAddress::Email(email) => sqlx::query(
                "UPDATE auth.users SET email = $4, email_normalized = $5, email_verified_at = $3, updated_at = $3 \
                 WHERE id = $1 AND deleted_at IS NULL AND EXISTS \
                 (SELECT 1 FROM auth.sessions WHERE id = $2 AND user_id = $1 AND ended_at IS NULL)",
            )
            .bind(change.user_id())
            .bind(change.session_id())
            .bind(now)
            .bind(email.address())
            .bind(email.normalized()),
            ContactAddress::Phone(phone) => sqlx::query(
                "UPDATE auth.users SET phone = $4, phone_verified_at = $3, updated_at = $3 \
                 WHERE id = $1 AND deleted_at IS NULL AND EXISTS \
                 (SELECT 1 FROM auth.sessions WHERE id = $2 AND user_id = $1 AND ended_at IS NULL)",
            )
            .bind(change.user_id())
            .bind(change.session_id())
            .bind(now)
            .bind(phone.as_e164()),
        };
        let mut savepoint = tx.begin().await?;
        if code.channel() == ContactChannel::Email {
            sqlx::query(
                "INSERT INTO auth.previous_emails (user_id, email, replaced_at) \
                 SELECT id, email, $2 FROM auth.users WHERE id = $1 \
                 ON CONFLICT (user_id, email) DO UPDATE SET replaced_at = excluded.replaced_at",
            )
            .bind(change.user_id())
            .bind(now)
            .execute(&mut *savepoint)
            .await?;
            sqlx::query("DELETE FROM auth.recovery_links WHERE user_id = $1")
                .bind(change.user_id())
                .execute(&mut *savepoint)
                .await?;
        }
        let updated = update.execute(&mut *savepoint).await;
        match updated {
            Ok(result) if result.rows_affected() == 1 => {
                insert_person_event(&mut savepoint, event).await?;
                insert_notice(&mut savepoint, notice).await?;
                savepoint.commit().await?;
                tx.commit().await?;
                Ok(ContactChangeOutcome::Changed)
            }
            Ok(_) => Ok(ContactChangeOutcome::Refused),
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
                if code.channel() == ContactChannel::Email {
                    return Ok(ContactChangeOutcome::Refused);
                }
                savepoint.rollback().await?;
                tx.commit().await?;
                Ok(ContactChangeOutcome::InUse)
            }
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::{SignedInUser, clock};

    use super::*;
    use crate::application::repositories::traits::{SignUpRepository, UserRepository};
    use crate::enterprise::entities::NoticeKind;
    use crate::infra::database::{PostgresSignUpRepository, PostgresUserRepository};
    use crate::test_support::{insert_unverified_user, insert_user, person_event, person_events};

    const PASSWORD_HASH: &str = "fake:senhalonga1!";

    async fn signed_in(pool: &PgPool, user_id: Uuid) -> SignedInUser {
        let session_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO auth.sessions (id, user_id, mobile, created_at, last_used_at) \
             VALUES ($1, $2, false, now(), now())",
        )
        .bind(session_id)
        .bind(user_id)
        .execute(pool)
        .await
        .unwrap();
        SignedInUser {
            user_id,
            session_id,
        }
    }

    fn phone(value: &str) -> ContactAddress {
        ContactAddress::Phone(Phone::parse(value).unwrap())
    }

    fn email(value: &str) -> ContactAddress {
        ContactAddress::Email(Email::parse(value).unwrap())
    }

    fn change(user: &SignedInUser, address: ContactAddress) -> (ContactChange, VerificationCode) {
        let code = VerificationCode::new(
            Uuid::now_v7(),
            user.user_id,
            address.channel(),
            Uuid::now_v7().to_string(),
        );
        (ContactChange::new(user, address, clock::now()), code)
    }

    fn notice(change: &ContactChange) -> Notice {
        Notice {
            id: Uuid::now_v7(),
            user_id: change.user_id(),
            kind: NoticeKind::EmailChanged,
            recipient: "ana@example.com".into(),
            occurred_at: clock::now(),
            departure: None,
        }
    }

    async fn contacts(pool: &PgPool, user_id: Uuid) -> (String, String) {
        let user = PostgresUserRepository::new(pool.clone())
            .find_by_id(user_id)
            .await
            .unwrap()
            .unwrap();
        (
            user.email().address().to_string(),
            user.phone().as_e164().to_string(),
        )
    }

    async fn notices(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM auth.notices")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_change_reaches_only_its_own_user(pool: PgPool) {
        let repository = PostgresContactChangeRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        sqlx::query(
            "INSERT INTO auth.recovery_links (token_hash, user_id, email_normalized, created_at, expires_at) \
             SELECT email, id, email_normalized, now(), now() + interval '1 hour' FROM auth.users",
        )
        .execute(&pool)
        .await
        .unwrap();
        let ana = signed_in(&pool, ana).await;
        let (change, code) = change(&ana, email("Nova.Ana@gmail.com"));

        assert!(!repository.save(&change, &code, "other").await.unwrap());
        assert!(
            repository
                .save(&change, &code, PASSWORD_HASH)
                .await
                .unwrap()
        );
        let found = async |user_id, channel| repository.find(user_id, channel).await.unwrap();
        assert!(found(bia, ContactChannel::Email).await.is_none());
        assert!(found(ana.user_id, ContactChannel::Phone).await.is_none());
        let stored = found(ana.user_id, ContactChannel::Email).await.unwrap();
        assert!(stored.is_open_for(&ana, clock::now()));
        assert_eq!(stored.address(), change.address());

        for expected in [ContactChangeOutcome::Changed, ContactChangeOutcome::Refused] {
            let applied = repository
                .apply(
                    &stored,
                    &code,
                    &person_event(ana.user_id),
                    &notice(&stored),
                    clock::now(),
                )
                .await;
            assert_eq!(applied.unwrap(), expected);
        }
        assert_eq!(contacts(&pool, ana.user_id).await.0, "Nova.Ana@gmail.com");
        assert_eq!(contacts(&pool, bia).await.0, "bia@example.com");
        assert!(found(ana.user_id, ContactChannel::Email).await.is_none());
        let normalized: String =
            sqlx::query_scalar("SELECT email_normalized FROM auth.users WHERE id = $1")
                .bind(ana.user_id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(normalized, "novaana@gmail.com");
        assert_eq!(notices(&pool).await, 1);
        assert_eq!(person_events(&pool, ana.user_id).await.len(), 1);
        let links: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM auth.recovery_links")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(links, ["bia@example.com"]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn a_change_started_in_a_session_that_ended_is_refused(pool: PgPool) {
        let repository = PostgresContactChangeRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let ana = signed_in(&pool, ana).await;
        for address in [email("nova@example.com"), phone("62900000009")] {
            let (change, code) = change(&ana, address);
            repository
                .save(&change, &code, PASSWORD_HASH)
                .await
                .unwrap();
            sqlx::query("UPDATE auth.sessions SET ended_at = now()")
                .execute(&pool)
                .await
                .unwrap();
            let applied = repository
                .apply(
                    &change,
                    &code,
                    &person_event(ana.user_id),
                    &notice(&change),
                    clock::now(),
                )
                .await;
            assert_eq!(applied.unwrap(), ContactChangeOutcome::Refused);
        }
        assert_eq!(
            contacts(&pool, ana.user_id).await,
            ("ana@example.com".into(), "+5562900000001".into())
        );
        assert_eq!(notices(&pool).await, 0);
        assert!(person_events(&pool, ana.user_id).await.is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn only_verified_channels_block_a_change(pool: PgPool) {
        let repository = PostgresContactChangeRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        insert_user(&pool, "bia@example.com", "62900000002").await;
        let pending = insert_unverified_user(&pool, "caio@example.com", "62900000003").await;
        let ana = signed_in(&pool, ana).await;
        let sign_ups = PostgresSignUpRepository::new(pool.clone());
        let pending_phone = phone("62900000003");
        let pending_code = VerificationCode::new(
            Uuid::now_v7(),
            pending,
            ContactChannel::Phone,
            "pending".into(),
        );
        sign_ups
            .replace_code(&pending_code, clock::now())
            .await
            .unwrap();
        sign_ups
            .confirm(&pending_code, &pending_phone, clock::now())
            .await
            .unwrap();

        for (address, expected) in [
            (email("bia@example.com"), ContactChangeOutcome::Refused),
            (phone("62900000002"), ContactChangeOutcome::InUse),
            (email("caio@example.com"), ContactChangeOutcome::Changed),
            (pending_phone, ContactChangeOutcome::Changed),
        ] {
            let (change, code) = change(&ana, address);
            repository
                .save(&change, &code, PASSWORD_HASH)
                .await
                .unwrap();
            let applied = repository
                .apply(
                    &change,
                    &code,
                    &person_event(ana.user_id),
                    &notice(&change),
                    clock::now(),
                )
                .await;
            assert_eq!(applied.unwrap(), expected);
        }
        assert_eq!(
            contacts(&pool, ana.user_id).await,
            ("caio@example.com".into(), "+5562900000003".into())
        );
    }
}
