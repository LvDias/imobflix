use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::UserRepository;
use crate::enterprise::entities::{User, UserData};
use crate::enterprise::value_objects::{Email, Phone};

pub struct PostgresUserRepository {
    pool: PgPool,
}

impl PostgresUserRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct UserRow {
    id: Uuid,
    name: String,
    email: String,
    email_normalized: String,
    phone: String,
    password_hash: String,
    email_verified_at: Option<OffsetDateTime>,
    phone_verified_at: Option<OffsetDateTime>,
}

impl From<UserRow> for User {
    fn from(row: UserRow) -> Self {
        User::restore(
            row.id,
            UserData {
                name: row.name,
                email: Email::restore(row.email, row.email_normalized),
                phone: Phone::restore(row.phone),
                password_hash: row.password_hash,
                email_verified_at: row.email_verified_at,
                phone_verified_at: row.phone_verified_at,
            },
        )
    }
}

#[async_trait]
impl UserRepository for PostgresUserRepository {
    async fn find_by_id(&self, id: Uuid) -> Result<Option<User>, UseCaseError> {
        let row = sqlx::query_as::<_, UserRow>(
            "SELECT id, name, email, email_normalized, phone, password_hash, email_verified_at, phone_verified_at \
             FROM auth.users WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(User::from))
    }

    async fn find_by_verified_email(&self, email: &Email) -> Result<Option<User>, UseCaseError> {
        let row = sqlx::query_as::<_, UserRow>(
            "SELECT id, name, email, email_normalized, phone, password_hash, email_verified_at, phone_verified_at \
             FROM auth.users WHERE email_normalized = $1 AND email_verified_at IS NOT NULL AND deleted_at IS NULL",
        )
        .bind(email.normalized())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(User::from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{insert_unverified_user, insert_user};

    async fn verify(pool: &PgPool, column: &str, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE auth.users SET {column} = now() WHERE id = $1"
        )))
        .bind(id)
        .execute(pool)
        .await
        .map(|_| ())
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn finds_users_by_id_and_by_any_spelling_of_the_verified_email(pool: PgPool) {
        let repository = PostgresUserRepository::new(pool.clone());
        let id = insert_user(&pool, "Ana.Silva@gmail.com", "62900000001").await;
        insert_unverified_user(&pool, "bia@example.com", "62900000002").await;
        let find = async |address: &str| {
            repository
                .find_by_verified_email(&Email::parse(address).unwrap())
                .await
                .unwrap()
        };

        let user = find("anasilva+crm@gmail.com").await.unwrap();
        assert_eq!(user.id(), id);
        assert_eq!(user.name(), "Pessoa Inventada");
        assert_eq!(user.email().address(), "Ana.Silva@gmail.com");
        assert_eq!(user.phone().as_e164(), "+5562900000001");
        assert_eq!(user.password_hash(), "fake:senhalonga1!");
        assert!(user.is_email_verified() && user.is_phone_verified());
        assert!(find("bia@example.com").await.is_none());
        assert_eq!(repository.find_by_id(id).await.unwrap().unwrap().id(), id);

        sqlx::query("UPDATE auth.users SET deleted_at = now()")
            .execute(&pool)
            .await
            .unwrap();
        assert!(find("anasilva@gmail.com").await.is_none());
        assert!(repository.find_by_id(id).await.unwrap().is_none());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn only_verified_channels_are_reserved(pool: PgPool) {
        let first = insert_unverified_user(&pool, "Ana.Silva@gmail.com", "62900000001").await;
        let second = insert_unverified_user(&pool, "anasilva@gmail.com", "62900000001").await;

        for column in ["email_verified_at", "phone_verified_at"] {
            verify(&pool, column, first).await.unwrap();
            let refused = verify(&pool, column, second).await.unwrap_err();
            assert!(
                refused
                    .as_database_error()
                    .is_some_and(|error| error.is_unique_violation()),
                "{column}"
            );
        }
    }
}
