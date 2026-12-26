use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::{ClaimedTermsEmail, TermsEmailRepository};
use crate::enterprise::entities::TermsAnnouncement;

pub struct PostgresTermsEmailRepository {
    pool: PgPool,
}

impl PostgresTermsEmailRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TermsEmailRepository for PostgresTermsEmailRepository {
    async fn claim(
        &self,
        announcement: &TermsAnnouncement,
        now: OffsetDateTime,
    ) -> Result<Option<ClaimedTermsEmail>, UseCaseError> {
        let claimed: Option<(Uuid, Uuid, String)> = sqlx::query_as(
            "WITH claimed AS ( \
             INSERT INTO auth.terms_emails AS email (id, user_id, version, next_attempt_at) \
             SELECT $1, person.id, $2, $4 + interval '1 hour' FROM auth.users AS person \
             LEFT JOIN auth.terms_emails AS told \
             ON told.user_id = person.id AND told.version = $2 \
             WHERE person.email_verified_at IS NOT NULL AND person.phone_verified_at IS NOT NULL \
             AND person.deleted_at IS NULL \
             AND (told.id IS NULL OR (told.sent_at IS NULL AND told.next_attempt_at <= $4)) \
             AND NOT EXISTS (SELECT 1 FROM auth.terms_acceptances AS accepted \
             WHERE accepted.user_id = person.id AND accepted.version = ANY ($3)) \
             ORDER BY told.next_attempt_at NULLS FIRST, person.id LIMIT 1 \
             ON CONFLICT (user_id, version) DO UPDATE \
             SET next_attempt_at = excluded.next_attempt_at \
             WHERE email.sent_at IS NULL AND email.next_attempt_at <= $4 \
             RETURNING email.id, email.user_id) \
             SELECT claimed.id, md5(claimed.id::text || ' ' || person.email)::uuid, person.email FROM claimed \
             JOIN auth.users AS person ON person.id = claimed.user_id",
        )
        .bind(Uuid::now_v7())
        .bind(&announcement.version)
        .bind(&announcement.covered_by)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.map(|(id, email_id, to)| ClaimedTermsEmail { id, email_id, to }))
    }

    async fn mark_sent(&self, id: Uuid, now: OffsetDateTime) -> Result<(), UseCaseError> {
        sqlx::query("UPDATE auth.terms_emails SET sent_at = $2 WHERE id = $1")
            .bind(id)
            .bind(now)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::clock;
    use time::Duration;
    use time::macros::date;

    use super::*;
    use crate::application::repositories::traits::TermsRepository;
    use crate::infra::database::PostgresTermsRepository;
    use crate::test_support::{insert_unverified_user, insert_user};

    fn announcement(version: &str, covered_by: &[&str]) -> TermsAnnouncement {
        TermsAnnouncement {
            version: version.into(),
            effective_on: date!(2999 - 01 - 01),
            covered_by: covered_by.iter().map(|one| one.to_string()).collect(),
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn each_person_who_did_not_accept_is_told_once_of_each_version(pool: PgPool) {
        let repository = PostgresTermsEmailRepository::new(pool.clone());
        let terms = PostgresTermsRepository::new(pool.clone());
        let now = clock::now();
        insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        let gone = insert_user(&pool, "caio@example.com", "62900000003").await;
        insert_unverified_user(&pool, "davi@example.com", "62900000004").await;
        sqlx::query("UPDATE auth.users SET deleted_at = now() WHERE id = $1")
            .bind(gone)
            .execute(&pool)
            .await
            .unwrap();
        terms.record(bia, "1.1", now).await.unwrap();
        let first = announcement("1.0", &["1.0", "1.1"]);

        let claimed = repository.claim(&first, now).await.unwrap().unwrap();
        assert_eq!(claimed.to, "ana@example.com");
        assert_eq!(repository.claim(&first, now).await.unwrap(), None);
        let later = now + Duration::HOUR;
        let again = repository.claim(&first, later).await.unwrap();
        assert_eq!(again, Some(claimed.clone()), "the provider sends it once");
        sqlx::query("UPDATE auth.users SET email = 'nova@example.com' WHERE email = $1")
            .bind(&claimed.to)
            .execute(&pool)
            .await
            .unwrap();
        let later = later + Duration::HOUR;
        let moved = repository.claim(&first, later).await.unwrap().unwrap();
        assert_eq!(
            (moved.id, moved.to.as_str()),
            (claimed.id, "nova@example.com")
        );
        assert_ne!(moved.email_id, claimed.email_id);

        repository.mark_sent(claimed.id, later).await.unwrap();
        let much_later = now + Duration::days(9);
        assert_eq!(repository.claim(&first, much_later).await.unwrap(), None);
        let next = announcement("1.2", &["1.2"]);
        let mut told = Vec::new();
        while let Some(email) = repository.claim(&next, much_later).await.unwrap() {
            told.push(email.to);
        }
        assert_eq!(told, ["nova@example.com", "bia@example.com"]);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn whoever_was_never_told_comes_before_a_new_attempt(pool: PgPool) {
        let repository = PostgresTermsEmailRepository::new(pool.clone());
        let version = announcement("1.0", &["1.0"]);
        let now = clock::now();
        insert_user(&pool, "ana@example.com", "62900000001").await;
        repository.claim(&version, now).await.unwrap().unwrap();
        insert_user(&pool, "bia@example.com", "62900000002").await;

        let later = now + Duration::HOUR;
        for expected in ["bia@example.com", "ana@example.com"] {
            let claimed = repository.claim(&version, later).await.unwrap();
            assert_eq!(claimed.unwrap().to, expected);
        }
    }
}
