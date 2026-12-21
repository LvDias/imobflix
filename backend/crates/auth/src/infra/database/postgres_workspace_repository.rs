use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{insert_member, unless_duplicate};
use crate::application::repositories::traits::WorkspaceRepository;
use crate::enterprise::entities::{Member, Workspace};
use crate::enterprise::value_objects::{Document, DocumentType};

pub struct PostgresWorkspaceRepository {
    pool: PgPool,
}

impl PostgresWorkspaceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct WorkspaceRow {
    id: Uuid,
    name: String,
    holder_document_type: String,
    holder_document: String,
    created_at: OffsetDateTime,
}

impl TryFrom<WorkspaceRow> for Workspace {
    type Error = UseCaseError;

    fn try_from(row: WorkspaceRow) -> Result<Self, Self::Error> {
        let document_type = DocumentType::parse(&row.holder_document_type)
            .ok_or_else(|| UseCaseError::Internal("unknown document type".into()))?;
        Ok(Workspace::restore(
            row.id,
            row.name,
            Document::restore(document_type, row.holder_document),
            row.created_at,
        ))
    }
}

#[async_trait]
impl WorkspaceRepository for PostgresWorkspaceRepository {
    async fn insert(
        &self,
        workspace: &Workspace,
        owner: &Member,
        events: &[OutboxEvent],
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let document = workspace.holder_document();
        let inserted = sqlx::query(
            "INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $5)",
        )
        .bind(workspace.id())
        .bind(workspace.name())
        .bind(document.document_type().as_str())
        .bind(document.number())
        .bind(workspace.created_at())
        .execute(&mut *tx)
        .await;
        if !unless_duplicate(inserted)? || !insert_member(&mut tx, owner).await? {
            return Ok(false);
        }
        for event in events {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<Workspace>, UseCaseError> {
        sqlx::query_as::<_, WorkspaceRow>(
            "SELECT id, name, holder_document_type, holder_document, created_at \
             FROM auth.workspaces WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }
}
