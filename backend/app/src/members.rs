use async_trait::async_trait;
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
        let rows: Vec<(Uuid, Uuid, String, bool, bool)> = sqlx::query_as(
            "SELECT * FROM (SELECT DISTINCT ON (m.user_id) m.id, m.user_id, u.name, \
             m.role = 'owner' AND m.deleted_at IS NULL, m.deleted_at IS NULL \
             FROM auth.members m JOIN auth.users u ON u.id = m.user_id WHERE m.workspace_id = $1 \
             ORDER BY m.user_id, m.deleted_at DESC NULLS FIRST, m.id DESC) AS person \
             ORDER BY lower(name), id",
        )
        .bind(workspace_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, user_id, name, is_owner, is_active)| Member {
                id,
                user_id,
                name,
                is_owner,
                is_active,
            })
            .collect())
    }
}
