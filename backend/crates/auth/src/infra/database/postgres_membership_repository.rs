use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::{Membership, MembershipRepository};
use crate::enterprise::entities::{Member, MemberData};
use crate::enterprise::value_objects::Role;
use crate::infra::database::workspace_kind;

pub struct PostgresMembershipRepository {
    pool: PgPool,
}

impl PostgresMembershipRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct MemberRow {
    id: Uuid,
    workspace_id: Uuid,
    user_id: Uuid,
    role: String,
    finance_granted: bool,
    workspace_name: String,
    workspace_kind: String,
    is_suspended: bool,
}

impl TryFrom<MemberRow> for Membership {
    type Error = UseCaseError;

    fn try_from(row: MemberRow) -> Result<Self, Self::Error> {
        let workspace_kind = workspace_kind(&row.workspace_kind)?;
        Ok(Membership {
            member: Member::restore(
                row.id,
                MemberData {
                    workspace_id: row.workspace_id,
                    workspace_kind,
                    user_id: row.user_id,
                    role: Role::parse(&row.role)?,
                    finance_granted: row.finance_granted,
                },
            ),
            workspace_name: row.workspace_name,
            workspace_kind,
            is_suspended: row.is_suspended,
        })
    }
}

#[async_trait]
impl MembershipRepository for PostgresMembershipRepository {
    async fn list(&self, user_id: Uuid) -> Result<Vec<Membership>, UseCaseError> {
        sqlx::query_as::<_, MemberRow>(
            "SELECT m.id, m.workspace_id, m.user_id, m.role, m.finance_granted, \
             w.name AS workspace_name, w.kind AS workspace_kind, \
             w.suspended_at IS NOT NULL AS is_suspended \
             FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id \
             WHERE m.user_id = $1 AND m.deleted_at IS NULL AND w.deleted_at IS NULL \
             ORDER BY lower(w.name), w.id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{insert_member, insert_user, insert_workspace};

    #[sqlx::test(migrations = "./migrations")]
    async fn a_user_resolves_only_to_the_own_workspace_until_removed(pool: PgPool) {
        let repository = PostgresMembershipRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        let nobody = insert_user(&pool, "nobody@example.com", "62900000003").await;
        let workspace_a = insert_workspace(&pool, "52998224725").await;
        let workspace_b = insert_workspace(&pool, "11144477735").await;
        insert_member(&pool, workspace_a, ana, Role::Owner).await;
        insert_member(&pool, workspace_b, bia, Role::Owner).await;

        let found = async |user_id| repository.list(user_id).await.unwrap();
        let of_ana = found(ana).await;
        assert_eq!(of_ana.len(), 1);
        assert_eq!(of_ana[0].member.workspace_id(), workspace_a);
        assert_eq!(of_ana[0].member.role(), Role::Owner);
        let of_bia = found(bia).await;
        assert_eq!(of_bia.len(), 1);
        assert_eq!(of_bia[0].member.workspace_id(), workspace_b);
        assert!(found(nobody).await.is_empty());

        sqlx::query("UPDATE auth.workspaces SET deleted_at = now() WHERE id = $1")
            .bind(workspace_b)
            .execute(&pool)
            .await
            .unwrap();
        assert!(found(bia).await.is_empty());
        assert_eq!(found(ana).await.len(), 1);

        sqlx::query("UPDATE auth.members SET deleted_at = now() WHERE user_id = $1")
            .bind(ana)
            .execute(&pool)
            .await
            .unwrap();
        assert!(found(ana).await.is_empty());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn the_database_refuses_broken_memberships(pool: PgPool) {
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        let workspace_a = insert_workspace(&pool, "52998224725").await;
        let workspace_b = insert_workspace(&pool, "11144477735").await;
        insert_member(&pool, workspace_a, ana, Role::Owner).await;

        for (workspace_id, user_id, role, finance_granted) in [
            (workspace_a, bia, "owner", false),
            (workspace_a, ana, "broker", false),
            (workspace_b, bia, "assistant", true),
            (workspace_b, bia, "root", false),
        ] {
            let inserted = sqlx::query(
                "INSERT INTO auth.members (id, workspace_id, user_id, role, finance_granted, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, now(), now())",
            )
            .bind(Uuid::now_v7())
            .bind(workspace_id)
            .bind(user_id)
            .bind(role)
            .bind(finance_granted)
            .execute(&pool)
            .await;
            assert!(inserted.is_err(), "{role} {finance_granted}");
        }
    }
}
