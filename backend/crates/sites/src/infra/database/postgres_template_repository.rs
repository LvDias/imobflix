use async_trait::async_trait;
use serde_json::Value;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::PgPool;
use sqlx::postgres::PgQueryResult;
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use super::stored_look::{read_previous, store_previous};
use crate::application::repositories::traits::{
    MAX_TEMPLATES, TemplateRepository, UnreadableTemplate, changed_meanwhile, full, name_taken,
};
use crate::enterprise::entities::{PreviousLook, Template};

const NAME_UNIQUE: &str = "templates_name_idx";

#[derive(sqlx::FromRow)]
struct TemplateRow {
    id: Uuid,
    workspace_id: Uuid,
    name: String,
    look: Json<Value>,
    version: i64,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
}

impl TemplateRow {
    /// `None` for one that cannot be read, as of a later version of the product: it is not shown, and nothing writes over it.
    fn read(self) -> Option<Template> {
        let Some(PreviousLook { look, accent }) = read_previous(self.look.0) else {
            tracing::warn!(template_id = %self.id, "a template of a site cannot be read, and it is not shown");
            return None;
        };
        Some(Template {
            id: self.id,
            workspace_id: self.workspace_id,
            version: self.version,
            name: self.name,
            look,
            accent,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

pub struct PostgresTemplateRepository {
    pool: PgPool,
}

impl PostgresTemplateRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn stored_look(template: &Template) -> Result<Json<Value>, UseCaseError> {
    let look = PreviousLook {
        look: template.look.clone(),
        accent: template.accent,
    };
    store_previous(&look).map(Json)
}

/// The database compares the names, so that no two requests at once have the same one.
fn written(result: Result<PgQueryResult, sqlx::Error>) -> Result<(), UseCaseError> {
    match result {
        Ok(done) if done.rows_affected() == 0 => Err(changed_meanwhile()),
        Ok(_) => Ok(()),
        Err(sqlx::Error::Database(error)) if error.constraint() == Some(NAME_UNIQUE) => {
            Err(name_taken())
        }
        Err(error) => Err(error.into()),
    }
}

#[async_trait]
impl TemplateRepository for PostgresTemplateRepository {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Template>, UseCaseError> {
        let rows: Vec<TemplateRow> = sqlx::query_as(
            "SELECT * FROM sites.templates WHERE workspace_id = $1 ORDER BY lower(name)",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().filter_map(TemplateRow::read).collect())
    }

    async fn unreadable(
        &self,
        workspace_id: Uuid,
    ) -> Result<Vec<UnreadableTemplate>, UseCaseError> {
        let rows: Vec<TemplateRow> = sqlx::query_as(
            "SELECT * FROM sites.templates WHERE workspace_id = $1 ORDER BY lower(name)",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        let unreadable = rows.into_iter().filter_map(|row| {
            let unread = UnreadableTemplate {
                id: row.id,
                version: row.version,
                name: row.name,
            };
            read_previous(row.look.0).is_none().then_some(unread)
        });
        Ok(unreadable.collect())
    }

    async fn version_of(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<i64>, UseCaseError> {
        let version = sqlx::query_scalar(
            "SELECT version FROM sites.templates WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(version)
    }

    async fn find(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Template>, UseCaseError> {
        let row: Option<TemplateRow> =
            sqlx::query_as("SELECT * FROM sites.templates WHERE workspace_id = $1 AND id = $2")
                .bind(workspace_id)
                .bind(id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.and_then(TemplateRow::read))
    }

    async fn create(&self, template: &Template, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        // One at a time in the account, or two at once would pass the limit.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('sites.templates:' || $1, 0))")
            .bind(template.workspace_id.to_string())
            .execute(&mut *tx)
            .await?;
        let own: i64 =
            sqlx::query_scalar("SELECT count(*) FROM sites.templates WHERE workspace_id = $1")
                .bind(template.workspace_id)
                .fetch_one(&mut *tx)
                .await?;
        if own >= MAX_TEMPLATES {
            return Err(full());
        }
        let created = sqlx::query(
            "INSERT INTO sites.templates (id, workspace_id, name, look, version, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(template.id)
        .bind(template.workspace_id)
        .bind(&template.name)
        .bind(stored_look(template)?)
        .bind(template.version)
        .bind(template.created_at)
        .bind(template.updated_at)
        .execute(&mut *tx)
        .await;
        written(created)?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn update(&self, template: &Template, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE sites.templates SET name = $3, look = $4, version = $5, updated_at = $6 \
             WHERE id = $1 AND workspace_id = $2 AND version = $5 - 1",
        )
        .bind(template.id)
        .bind(template.workspace_id)
        .bind(&template.name)
        .bind(stored_look(template)?)
        .bind(template.version)
        .bind(template.updated_at)
        .execute(&mut *tx)
        .await;
        written(updated)?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn delete(
        &self,
        workspace_id: Uuid,
        (id, version): (Uuid, i64),
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let deleted = sqlx::query(
            "DELETE FROM sites.templates WHERE id = $1 AND workspace_id = $2 AND version = $3",
        )
        .bind(id)
        .bind(workspace_id)
        .bind(version)
        .execute(&mut *tx)
        .await;
        written(deleted)?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
