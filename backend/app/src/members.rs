use async_trait::async_trait;
use auth::{Role, WorkspaceKind};
use customers::{Member, MemberDirectory};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

pub struct AuthMemberDirectory {
    pool: PgPool,
}

impl AuthMemberDirectory {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl MemberDirectory for AuthMemberDirectory {
    async fn list(&self, workspace_id: Uuid) -> Result<Vec<Member>, UseCaseError> {
        let rows: Vec<(Uuid, Uuid, String, bool, String, String)> = sqlx::query_as(
            "SELECT * FROM (SELECT DISTINCT ON (m.user_id) m.id, m.user_id, u.name, \
             m.deleted_at IS NULL, m.role, m.kind \
             FROM auth.members m JOIN auth.users u ON u.id = m.user_id WHERE m.workspace_id = $1 \
             ORDER BY m.user_id, m.deleted_at DESC NULLS FIRST, m.id DESC) AS person \
             ORDER BY lower(name), id",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(id, user_id, name, is_active, role, kind)| {
                let role = Role::parse(&role)?;
                let kind = WorkspaceKind::parse(&kind)
                    .ok_or_else(|| UseCaseError::Internal("unknown workspace kind".into()))?;
                Ok(Member {
                    id,
                    user_id,
                    name,
                    is_owner: is_active && role == Role::Owner,
                    is_active,
                    is_in_agency: kind == WorkspaceKind::Agency,
                    sees_all_customers: role.sees_all_customers(kind),
                })
            })
            .collect()
    }

    async fn public_name(&self, workspace_id: Uuid) -> Result<Option<String>, UseCaseError> {
        let name: Option<Option<String>> = sqlx::query_scalar(
            "SELECT p.professional_name FROM auth.members m \
             JOIN auth.broker_profiles p ON p.user_id = m.user_id \
             WHERE m.workspace_id = $1 AND m.role = 'owner' AND m.kind = 'individual' \
             AND m.deleted_at IS NULL",
        )
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(name.flatten())
    }
}
