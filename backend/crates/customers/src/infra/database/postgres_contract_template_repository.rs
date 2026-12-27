use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::{membership, stored};
use crate::application::repositories::traits::{ContractTemplateRepository, ListedTemplate};
use crate::application::scope::Scope;
use crate::enterprise::entities::{ContractTemplate, MAX_TEMPLATES, template_limit_reached};
use crate::enterprise::value_objects::TemplateKind;

pub struct PostgresContractTemplateRepository {
    pool: PgPool,
}

impl PostgresContractTemplateRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct TemplateRow {
    id: Uuid,
    name: String,
    kind: String,
    text: String,
    version: i64,
    is_removed: bool,
}

fn kind_of(kind: &str) -> Result<TemplateKind, UseCaseError> {
    stored("contract_templates.kind", TemplateKind::parse(kind))
}

impl TryFrom<TemplateRow> for ContractTemplate {
    type Error = UseCaseError;

    fn try_from(row: TemplateRow) -> Result<Self, Self::Error> {
        let kind = kind_of(&row.kind)?;
        Ok(ContractTemplate::restore(
            row.id,
            row.name,
            kind,
            row.text,
            row.version,
        ))
    }
}

#[async_trait]
impl ContractTemplateRepository for PostgresContractTemplateRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<ListedTemplate>, UseCaseError> {
        let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, name, kind FROM customers.contract_templates \
             WHERE workspace_id = $1 AND deleted_at IS NULL ORDER BY customers.search_key(name), id",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(id, name, kind)| {
                let kind = kind_of(&kind)?;
                Ok(ListedTemplate { id, name, kind })
            })
            .collect()
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ContractTemplate>, UseCaseError> {
        sqlx::query_as::<_, TemplateRow>(
            "SELECT id, name, kind, text, version, false AS is_removed FROM customers.contract_templates \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn register(
        &self,
        scope: Scope,
        template: &ContractTemplate,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<ContractTemplate, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('customers.contract_templates:' || $1, 0))",
        )
        .bind(workspace_id.to_string())
        .execute(&mut *tx)
        .await?;
        let earlier = sqlx::query_as::<_, TemplateRow>(
            "SELECT id, name, kind, text, version, deleted_at IS NOT NULL AS is_removed \
             FROM customers.contract_templates WHERE workspace_id = $1 AND action_id = $2",
        )
        .bind(workspace_id)
        .bind(action_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(earlier) = earlier {
            if earlier.is_removed {
                return Err(UseCaseError::NotFound("contract_template"));
            }
            return earlier.try_into();
        }
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM customers.contract_templates WHERE workspace_id = $1 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .fetch_one(&mut *tx)
        .await?;
        if total >= MAX_TEMPLATES as i64 {
            return Err(template_limit_reached());
        }
        sqlx::query(
            "INSERT INTO customers.contract_templates \
             (id, workspace_id, name, kind, text, version, action_id, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, now(), now())",
        )
        .bind(template.id())
        .bind(workspace_id)
        .bind(template.name())
        .bind(template.kind().as_str())
        .bind(template.text())
        .bind(template.version())
        .bind(action_id)
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(template.clone())
    }

    async fn update(
        &self,
        scope: Scope,
        after: &ContractTemplate,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let updated = sqlx::query(
            "UPDATE customers.contract_templates SET name = $3, kind = $4, text = $5, version = $6, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND version = $6 - 1 AND deleted_at IS NULL",
        )
        .bind(scope.workspace_id())
        .bind(after.id())
        .bind(after.name())
        .bind(after.kind().as_str())
        .bind(after.text())
        .bind(after.version())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("contract_template".into()));
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(&self, scope: Scope, id: Uuid, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let removed = sqlx::query(
            "UPDATE customers.contract_templates SET name = '', text = '', deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(scope.workspace_id())
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("contract_template"));
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }
}
