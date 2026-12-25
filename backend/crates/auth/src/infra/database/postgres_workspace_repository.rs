use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{PgExecutor, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{insert_member, lock_person, unless_violates, workspace_kind};
use crate::application::repositories::traits::{WorkspaceInsertion, WorkspaceRepository};
use crate::enterprise::entities::{Member, Workspace};
use crate::enterprise::value_objects::{
    AccountLimits, Document, DocumentType, HoldDays, OwnedAccount, WorkspaceKind, second_individual,
};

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
    kind: String,
    holder_document_type: String,
    holder_document: String,
    hold_days: Option<i16>,
    created_at: OffsetDateTime,
}

impl TryFrom<WorkspaceRow> for Workspace {
    type Error = UseCaseError;

    fn try_from(row: WorkspaceRow) -> Result<Self, Self::Error> {
        let document_type = DocumentType::parse(&row.holder_document_type)
            .ok_or_else(|| UseCaseError::Internal("unknown document type".into()))?;
        let kind = WorkspaceKind::parse(&row.kind)
            .ok_or_else(|| UseCaseError::Internal("unknown workspace kind".into()))?;
        let hold_days = row
            .hold_days
            .map(|days| HoldDays::parse(days.into()))
            .transpose()?;
        Ok(Workspace::restore(
            row.id,
            row.name,
            kind,
            Document::restore(document_type, row.holder_document),
            hold_days,
            row.created_at,
        ))
    }
}

async fn find_owned(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
    kind: WorkspaceKind,
    document: &Document,
) -> Result<Option<Workspace>, UseCaseError> {
    sqlx::query_as::<_, WorkspaceRow>(
        "SELECT w.id, w.name, w.kind, w.holder_document_type, w.holder_document, w.hold_days, w.created_at \
         FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id \
         WHERE m.user_id = $1 AND m.kind = $2 AND m.role = 'owner' AND m.deleted_at IS NULL \
         AND w.holder_document_type = $3 AND w.holder_document = $4 AND w.deleted_at IS NULL",
    )
    .bind(user_id)
    .bind(kind.as_str())
    .bind(document.document_type().as_str())
    .bind(document.number())
    .fetch_optional(executor)
    .await?
    .map(TryInto::try_into)
    .transpose()
}

async fn list_owned(
    executor: impl PgExecutor<'_>,
    user_id: Uuid,
) -> Result<Vec<OwnedAccount>, UseCaseError> {
    let rows: Vec<(String, OffsetDateTime, bool, bool)> = sqlx::query_as(
        "SELECT m.kind, w.created_at, m.deleted_at IS NULL, \
         m.deleted_at IS NULL AND w.suspended_at IS NOT NULL \
         FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id \
         WHERE m.user_id = $1 AND m.role = 'owner'",
    )
    .bind(user_id)
    .fetch_all(executor)
    .await?;
    rows.into_iter()
        .map(|(kind, created_at, is_active, is_suspended)| {
            Ok(OwnedAccount {
                kind: workspace_kind(&kind)?,
                created_at,
                is_active,
                is_suspended,
            })
        })
        .collect()
}

#[async_trait]
impl WorkspaceRepository for PostgresWorkspaceRepository {
    async fn insert(
        &self,
        workspace: &Workspace,
        owner: &Member,
        session_id: Uuid,
        events: &[OutboxEvent],
        limits: &AccountLimits,
    ) -> Result<WorkspaceInsertion, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        lock_person(&mut tx, owner.user_id()).await?;
        let document = workspace.holder_document();
        let kind = workspace.kind();
        if find_owned(&mut *tx, owner.user_id(), kind, document)
            .await?
            .is_some()
        {
            return Ok(WorkspaceInsertion::AlreadyOwned);
        }
        let owned = list_owned(&mut *tx, owner.user_id()).await?;
        limits.admit(kind, &owned, workspace.created_at())?;
        let inserted = sqlx::query(
            "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, hold_days, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $7)",
        )
        .bind(workspace.id())
        .bind(workspace.name())
        .bind(workspace.kind().as_str())
        .bind(document.document_type().as_str())
        .bind(document.number())
        .bind(workspace.hold_days().map(HoldDays::days))
        .bind(workspace.created_at())
        .execute(&mut *tx)
        .await;
        if !unless_violates("workspaces_holder_document_key", inserted)? {
            return Ok(WorkspaceInsertion::DocumentTaken);
        }
        if !insert_member(&mut tx, owner, session_id, "members_individual_owner_key").await? {
            return Err(second_individual());
        }
        for event in events {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(WorkspaceInsertion::Inserted)
    }

    async fn find_by_id(&self, id: Uuid) -> Result<Option<Workspace>, UseCaseError> {
        sqlx::query_as::<_, WorkspaceRow>(
            "SELECT id, name, kind, holder_document_type, holder_document, hold_days, created_at \
             FROM auth.workspaces WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn find_owned(
        &self,
        user_id: Uuid,
        kind: WorkspaceKind,
        document: &Document,
    ) -> Result<Option<Workspace>, UseCaseError> {
        find_owned(&self.pool, user_id, kind, document).await
    }

    async fn list_owned(&self, user_id: Uuid) -> Result<Vec<OwnedAccount>, UseCaseError> {
        list_owned(&self.pool, user_id).await
    }
}
