use std::collections::HashMap;

use async_trait::async_trait;
use auth::{ManagerGuard, Role, WorkspaceKind};
use customers::{AccountManagers, LiveAccount, Member, MemberDirectory, needs_answer_of};
use shared_kernel::{Actor, UseCaseError};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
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
        list(&mut *self.pool.acquire().await?, workspace_id).await
    }

    async fn is_suspended(&self, workspace_id: Uuid) -> Result<bool, UseCaseError> {
        let is_suspended: Option<bool> = sqlx::query_scalar(
            "SELECT suspended_at IS NOT NULL FROM auth.workspaces WHERE id = $1",
        )
        .bind(workspace_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(is_suspended.unwrap_or_default())
    }

    async fn live_accounts_of(&self, user_id: Uuid) -> Result<Vec<LiveAccount>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let accounts: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT m.workspace_id, m.id, w.name FROM auth.members m \
             JOIN auth.workspaces w ON w.id = m.workspace_id WHERE m.user_id = $1 \
             AND m.deleted_at IS NULL AND w.deleted_at IS NULL AND w.suspended_at IS NULL \
             ORDER BY lower(w.name), w.id",
        )
        .bind(user_id)
        .fetch_all(&mut *conn)
        .await?;
        let mut live = Vec::with_capacity(accounts.len());
        for (workspace_id, member_id, name) in accounts {
            let actor = auth::current_actor(&mut conn, workspace_id, member_id).await?;
            live.extend(actor.map(|actor| LiveAccount { actor, name }));
        }
        Ok(live)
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

    async fn accepted_hold_days(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
    ) -> Result<Option<i64>, UseCaseError> {
        accepted_hold_days(&mut *self.pool.acquire().await?, workspace_id, member_id).await
    }

    async fn individual_account_of(&self, user_id: Uuid) -> Result<Option<Uuid>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        individual_account_of(&mut conn, user_id).await
    }

    async fn individual_account_since(
        &self,
        user_id: Uuid,
    ) -> Result<Option<OffsetDateTime>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT created_at FROM auth.members WHERE user_id = $1 AND role = 'owner' \
             AND kind = 'individual' AND deleted_at IS NULL",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn accepted_names(
        &self,
        memberships: &[(Uuid, Uuid)],
    ) -> Result<HashMap<Uuid, String>, UseCaseError> {
        let (accounts, members): (Vec<Uuid>, Vec<Uuid>) = memberships.iter().copied().unzip();
        let names: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT ON (member_id) member_id, workspace_name FROM auth.rule_acceptances \
             WHERE (workspace_id, member_id) IN (SELECT * FROM unnest($1::uuid[], $2::uuid[])) \
             ORDER BY member_id, accepted_at DESC, id DESC",
        )
        .bind(accounts)
        .bind(members)
        .fetch_all(&self.pool)
        .await?;
        Ok(names.into_iter().collect())
    }
}

async fn individual_account_of(
    conn: &mut PgConnection,
    user_id: Uuid,
) -> Result<Option<Uuid>, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT workspace_id FROM auth.members WHERE user_id = $1 AND role = 'owner' \
         AND kind = 'individual' AND deleted_at IS NULL",
    )
    .bind(user_id)
    .fetch_optional(conn)
    .await?)
}

pub async fn list(
    conn: &mut PgConnection,
    workspace_id: Uuid,
) -> Result<Vec<Member>, UseCaseError> {
    let rows: Vec<(Uuid, Uuid, String, bool, String, String)> = sqlx::query_as(
        "SELECT * FROM (SELECT DISTINCT ON (m.user_id) m.id, m.user_id, u.name, \
             m.deleted_at IS NULL, m.role, m.kind \
             FROM auth.members m JOIN auth.users u ON u.id = m.user_id WHERE m.workspace_id = $1 \
             ORDER BY m.user_id, m.deleted_at DESC NULLS FIRST, m.id DESC) AS person \
             ORDER BY lower(name), id",
    )
    .bind(workspace_id)
    .fetch_all(conn)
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

pub async fn accepted_hold_days(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    member_id: Uuid,
) -> Result<Option<i64>, UseCaseError> {
    let days: Option<i16> = sqlx::query_scalar(
        "SELECT hold_days FROM auth.rule_acceptances WHERE workspace_id = $1 AND member_id = $2 \
             ORDER BY accepted_at DESC, id DESC LIMIT 1",
    )
    .bind(workspace_id)
    .bind(member_id)
    .fetch_optional(conn)
    .await?;
    Ok(days.map(i64::from))
}

pub struct ManagersOfAccount;

#[async_trait]
impl AccountManagers for ManagersOfAccount {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM auth.members WHERE workspace_id = $1 AND role IN ('owner', 'admin') \
             AND deleted_at IS NULL ORDER BY id FOR SHARE",
        )
        .bind(workspace_id)
        .fetch_all(conn)
        .await?)
    }

    async fn owns_individual_account(
        &self,
        conn: &mut PgConnection,
        user_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        Ok(individual_account_of(conn, user_id).await?.is_some())
    }
}

#[async_trait]
impl ManagerGuard for ManagersOfAccount {
    async fn hold_member(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        changing: Uuid,
        author: Uuid,
    ) -> Result<(), UseCaseError> {
        customers::hold_member_alone(conn, workspace_id, changing, author).await
    }

    async fn check_role(&self, conn: &mut PgConnection, after: &Actor) -> Result<(), UseCaseError> {
        properties::refuse_own_properties(conn, after).await
    }

    async fn check(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        leaving: Uuid,
        others: &[Uuid],
    ) -> Result<(), UseCaseError> {
        if needs_answer_of(conn, workspace_id, leaving, others).await? {
            return Err(UseCaseError::Refused(
                "Só esta pessoa pode responder a um pedido de apagamento. Convide outro administrador antes.".into(),
            ));
        }
        Ok(())
    }
}
