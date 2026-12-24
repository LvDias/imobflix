use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::SettingsRepository;
use crate::enterprise::entities::{Acceptance, AccountChoice, PersonalBooksChoice};

pub struct PostgresSettingsRepository {
    pool: PgPool,
}

impl PostgresSettingsRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ChoiceRow {
    id: Uuid,
    member_id: Uuid,
    enabled: bool,
    text_version: i16,
    chosen_at: OffsetDateTime,
}

#[async_trait]
impl SettingsRepository for PostgresSettingsRepository {
    async fn latest_choice(
        &self,
        workspace_id: Uuid,
    ) -> Result<Option<AccountChoice>, UseCaseError> {
        let row = sqlx::query_as::<_, ChoiceRow>(
            "SELECT id, member_id, enabled, text_version, chosen_at \
             FROM assistant.account_choices WHERE workspace_id = $1 \
             ORDER BY chosen_at DESC, id DESC LIMIT 1",
        )
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| AccountChoice {
            id: row.id,
            workspace_id,
            member_id: row.member_id,
            enabled: row.enabled,
            text_version: row.text_version,
            chosen_at: row.chosen_at,
        }))
    }

    async fn has_accepted(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
        text_version: i16,
    ) -> Result<bool, UseCaseError> {
        let accepted = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM assistant.person_acceptances \
             WHERE workspace_id = $1 AND member_id = $2 AND text_version = $3)",
        )
        .bind(workspace_id)
        .bind(member_id)
        .bind(text_version)
        .fetch_one(&self.pool)
        .await?;
        Ok(accepted)
    }

    async fn choose(
        &self,
        choice: &AccountChoice,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO assistant.account_choices \
             (id, workspace_id, member_id, enabled, text_version, chosen_at) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(choice.id)
        .bind(choice.workspace_id)
        .bind(choice.member_id)
        .bind(choice.enabled)
        .bind(choice.text_version)
        .bind(choice.chosen_at)
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn accept(
        &self,
        acceptance: &Acceptance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query(
            "INSERT INTO assistant.person_acceptances \
             (id, workspace_id, member_id, text_version, accepted_at) \
             VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (workspace_id, member_id, text_version) DO NOTHING",
        )
        .bind(acceptance.id)
        .bind(acceptance.workspace_id)
        .bind(acceptance.member_id)
        .bind(acceptance.text_version)
        .bind(acceptance.accepted_at)
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() == 1 {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn are_personal_books_on(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let latest: Option<bool> = sqlx::query_scalar(
            "SELECT chosen.enabled AND NOT EXISTS (SELECT 1 FROM assistant.account_choices stopped \
             WHERE stopped.workspace_id = $1 AND NOT stopped.enabled \
             AND stopped.chosen_at >= chosen.chosen_at) \
             FROM assistant.personal_book_choices chosen \
             WHERE chosen.workspace_id = $1 AND chosen.member_id = $2 \
             ORDER BY chosen.chosen_at DESC, chosen.id DESC LIMIT 1",
        )
        .bind(workspace_id)
        .bind(member_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(latest.unwrap_or(false))
    }

    async fn choose_personal_books(
        &self,
        choice: &PersonalBooksChoice,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO assistant.personal_book_choices \
             (id, workspace_id, member_id, enabled, chosen_at) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(choice.id)
        .bind(choice.workspace_id)
        .bind(choice.member_id)
        .bind(choice.enabled)
        .bind(choice.chosen_at)
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}
