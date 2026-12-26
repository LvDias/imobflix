use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Actor, Channel, OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::application::repositories::traits::{MemberProfile, MemberRepository};
use crate::enterprise::entities::{Member, MemberData};
use crate::enterprise::value_objects::{Email, Role};
use crate::infra::database::postgres_invitation_repository::cancel_invitations_of;
use crate::infra::database::workspace_kind;

/// Another module may still need the last owner or admin of an account.
#[async_trait]
pub trait ManagerGuard: Send + Sync {
    /// Takes the membership of `changing` alone and shares the one of `author`, before any row (ADR 0003). The
    /// writes of `changing` under way end first, and the next ones see the new role.
    async fn hold_member(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        changing: Uuid,
        author: Uuid,
    ) -> Result<(), UseCaseError>;

    /// Runs with the membership of `after` held, which is what the person will be, before any row.
    async fn check_role(&self, conn: &mut PgConnection, after: &Actor) -> Result<(), UseCaseError>;

    /// Runs in the transaction that takes the role away, with every manager held.
    async fn check(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        leaving: Uuid,
        others: &[Uuid],
    ) -> Result<(), UseCaseError>;
}

/// What a member may do now. The caller holds the membership, so that no role changes until the end.
pub async fn current_actor(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    member_id: Uuid,
) -> Result<Option<Actor>, UseCaseError> {
    let row: Option<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT user_id, kind, role, finance_granted FROM auth.members \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(member_id)
    .fetch_optional(conn)
    .await?;
    let Some((user_id, kind, role, finance_granted)) = row else {
        return Ok(None);
    };
    let member = Member::restore(
        member_id,
        MemberData {
            workspace_id,
            workspace_kind: workspace_kind(&kind)?,
            user_id,
            role: Role::parse(&role)?,
            finance_granted,
        },
    );
    Ok(Some(member.actor(Channel::Web)))
}

pub struct PostgresMemberRepository {
    pool: PgPool,
    guard: Option<Arc<dyn ManagerGuard>>,
}

impl PostgresMemberRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool, guard: None }
    }

    pub fn guarded(pool: PgPool, guard: Option<Arc<dyn ManagerGuard>>) -> Self {
        Self { pool, guard }
    }

    /// Another manager may have changed who asks, since their request came or while this one waited. Holds, before
    /// any other row, whoever a change of `member` depends on.
    async fn still_manages(
        &self,
        conn: &mut PgConnection,
        member: &Member,
        actor: &Actor,
    ) -> Result<bool, UseCaseError> {
        let workspace_id = member.workspace_id();
        let author = match (actor.agency_member_id(), &self.guard) {
            (None, _) => hold_managers(conn, member, actor.user_id()).await?,
            (Some(author), Some(guard)) => {
                sqlx::query("SET LOCAL lock_timeout = '5s'")
                    .execute(&mut *conn)
                    .await?;
                guard
                    .hold_member(conn, workspace_id, member.id(), author)
                    .await?;
                Some(author)
            }
            (Some(_), None) => return Ok(true),
        };
        let Some(author) = author else {
            return Ok(false);
        };
        let now = current_actor(conn, workspace_id, author).await?;
        Ok(now.is_some_and(|now| actor.still_holds(&now)))
    }

    async fn check_leaving(
        &self,
        conn: &mut PgConnection,
        member: &Member,
    ) -> Result<(), UseCaseError> {
        let Some(guard) = &self.guard else {
            return Ok(());
        };
        if !is_manager(member) {
            return Ok(());
        }
        let mut others: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM auth.members WHERE workspace_id = $1 AND role IN ('owner', 'admin') \
             AND deleted_at IS NULL ORDER BY id FOR UPDATE",
        )
        .bind(member.workspace_id())
        .fetch_all(&mut *conn)
        .await?;
        others.retain(|id| *id != member.id());
        guard
            .check(conn, member.workspace_id(), member.id(), &others)
            .await
    }
}

/// `member` and every manager of an individual account, always in the same order: two managers may be changing each
/// other. Gives the membership of `user_id`, when it is still one of them.
async fn hold_managers(
    conn: &mut PgConnection,
    member: &Member,
    user_id: Uuid,
) -> Result<Option<Uuid>, UseCaseError> {
    let held: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, user_id FROM auth.members \
         WHERE workspace_id = $1 AND (id = $2 OR role IN ('owner', 'admin')) AND deleted_at IS NULL \
         ORDER BY id FOR UPDATE",
    )
    .bind(member.workspace_id())
    .bind(member.id())
    .fetch_all(conn)
    .await?;
    let author = held.into_iter().find(|(_, held)| *held == user_id);
    Ok(author.map(|(id, _)| id))
}

pub(super) fn is_manager(member: &Member) -> bool {
    matches!(member.role(), Role::Owner | Role::Admin)
}

#[derive(sqlx::FromRow)]
struct ProfileRow {
    id: Uuid,
    workspace_id: Uuid,
    user_id: Uuid,
    kind: String,
    role: String,
    finance_granted: bool,
    name: String,
    email: String,
    email_normalized: String,
    is_person_removed: bool,
}

impl TryFrom<ProfileRow> for MemberProfile {
    type Error = UseCaseError;

    fn try_from(row: ProfileRow) -> Result<Self, Self::Error> {
        Ok(Self {
            member: Member::restore(
                row.id,
                MemberData {
                    workspace_id: row.workspace_id,
                    workspace_kind: workspace_kind(&row.kind)?,
                    user_id: row.user_id,
                    role: Role::parse(&row.role)?,
                    finance_granted: row.finance_granted,
                },
            ),
            name: row.name,
            email: Email::restore(row.email, row.email_normalized),
            is_person_removed: row.is_person_removed,
        })
    }
}

#[async_trait]
impl MemberRepository for PostgresMemberRepository {
    async fn find_by_id(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<MemberProfile>, UseCaseError> {
        sqlx::query_as::<_, ProfileRow>(
            "SELECT m.id, m.workspace_id, m.user_id, m.kind, m.role, m.finance_granted, u.name, u.email, u.email_normalized, \
             u.deleted_at IS NOT NULL AS is_person_removed \
             FROM auth.members m JOIN auth.users u ON u.id = m.user_id \
             WHERE m.workspace_id = $1 AND m.id = $2 AND m.deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<MemberProfile>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.members WHERE workspace_id = $1 AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .fetch_one(&self.pool)
        .await?;
        let members = sqlx::query_as::<_, ProfileRow>(
            "SELECT m.id, m.workspace_id, m.user_id, m.kind, m.role, m.finance_granted, u.name, u.email, u.email_normalized, \
             u.deleted_at IS NOT NULL AS is_person_removed \
             FROM auth.members m JOIN auth.users u ON u.id = m.user_id \
             WHERE m.workspace_id = $1 AND m.deleted_at IS NULL \
             ORDER BY m.role = 'owner' DESC, lower(u.name), m.id LIMIT $2 OFFSET $3",
        )
        .bind(workspace_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect::<Result<_, _>>()?;
        Ok((members, u64::try_from(total).unwrap_or_default()))
    }

    async fn has_email(&self, workspace_id: Uuid, email: &Email) -> Result<bool, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM auth.members m JOIN auth.users u ON u.id = m.user_id \
             WHERE m.workspace_id = $1 AND u.email_normalized = $2 AND m.deleted_at IS NULL)",
        )
        .bind(workspace_id)
        .bind(email.normalized())
        .fetch_one(&self.pool)
        .await?)
    }

    async fn update(
        &self,
        before: &Member,
        after: &Member,
        actor: &Actor,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if !self.still_manages(&mut tx, before, actor).await? {
            return Ok(false);
        }
        if let (Some(guard), Some(_)) = (&self.guard, actor.agency_member_id()) {
            let next = after.actor(Channel::Web);
            guard.check_role(&mut tx, &next).await?;
        }
        if !is_manager(after) {
            self.check_leaving(&mut tx, before).await?;
        }
        let updated = sqlx::query(
            "UPDATE auth.members SET role = $5, finance_granted = $6, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND role = $3 AND finance_granted = $4 AND deleted_at IS NULL",
        )
        .bind(before.workspace_id())
        .bind(before.id())
        .bind(before.role().as_str())
        .bind(before.finance_granted())
        .bind(after.role().as_str())
        .bind(after.finance_granted())
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Ok(false);
        }
        outbox::publish(&mut tx, event).await?;
        if !after.role().can_invite() {
            cancel_invitations_of(&mut tx, after, actor).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn remove(
        &self,
        member: &Member,
        actor: &Actor,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        if !self.still_manages(&mut tx, member, actor).await? {
            return Ok(false);
        }
        self.check_leaving(&mut tx, member).await?;
        let removed = sqlx::query(
            "UPDATE auth.members SET deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND role = $3 AND deleted_at IS NULL",
        )
        .bind(member.workspace_id())
        .bind(member.id())
        .bind(member.role().as_str())
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() == 0 {
            return Ok(false);
        }
        outbox::publish(&mut tx, event).await?;
        cancel_invitations_of(&mut tx, member, actor).await?;
        tx.commit().await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use shared_kernel::AUDIT_RECORDED;

    use super::*;
    use crate::enterprise::value_objects::WorkspaceKind;
    use crate::test_support::{insert_member, insert_user, insert_workspace};

    #[sqlx::test(migrations = "./migrations")]
    async fn writes_need_the_own_workspace_and_the_values_last_read(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let repository = PostgresMemberRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana.silva@gmail.com", "62900000001").await;
        let workspace = insert_workspace(&pool, "52998224725").await;
        let other = insert_workspace(&pool, "11144477735").await;
        let id = insert_member(&pool, workspace, ana, Role::Broker).await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        for account in [workspace, other] {
            insert_member(&pool, account, bia, Role::Admin).await;
        }
        let member = |workspace_id, role, finance_granted| {
            let data = MemberData {
                workspace_id,
                workspace_kind: WorkspaceKind::Individual,
                user_id: ana,
                role,
                finance_granted,
            };
            Member::restore(id, data)
        };
        let event = OutboxEvent::new(workspace, AUDIT_RECORDED, json!({}));
        let email = Email::parse("anasilva+x@gmail.com").unwrap();
        let stored = member(workspace, Role::Broker, false);
        let after = member(workspace, Role::Admin, true);
        let actor = Actor::new(bia, workspace, Vec::new(), Channel::Web);

        assert!(repository.find_by_id(other, id).await.unwrap().is_none());
        assert!(!repository.has_email(other, &email).await.unwrap());
        assert!(repository.has_email(workspace, &email).await.unwrap());
        for stale in [
            member(other, Role::Broker, false),
            member(workspace, Role::Admin, false),
            member(workspace, Role::Broker, true),
        ] {
            assert!(
                !repository
                    .update(&stale, &after, &actor, &event)
                    .await
                    .unwrap()
            );
        }
        for stale in [
            member(other, Role::Broker, false),
            member(workspace, Role::Admin, false),
        ] {
            assert!(!repository.remove(&stale, &actor, &event).await.unwrap());
        }
        let found = repository.find_by_id(workspace, id).await.unwrap().unwrap();
        assert_eq!(found.member, stored);

        assert!(
            repository
                .update(&stored, &after, &actor, &event)
                .await
                .unwrap()
        );
        let found = repository.find_by_id(workspace, id).await.unwrap().unwrap();
        assert_eq!(found.member, after);
    }

    async fn insert_invitation(pool: &PgPool, workspace_id: Uuid, invited_by: Uuid, email: &str) {
        sqlx::query(
            "INSERT INTO auth.invitations \
             (id, workspace_id, email, email_normalized, role, token_hash, invited_by, expires_at, created_at, updated_at) \
             VALUES ($1, $2, $3, $3, 'admin', $4, $5, now() + interval '7 days', now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(workspace_id)
        .bind(email)
        .bind(Uuid::now_v7().to_string())
        .bind(invited_by)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn losing_the_right_to_invite_cancels_only_the_own_invitations_of_that_account(
        pool: PgPool,
    ) {
        shared_kernel::migrate(&pool).await.unwrap();
        let repository = PostgresMemberRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let bia = insert_user(&pool, "bia@example.com", "62900000002").await;
        let workspace = insert_workspace(&pool, "52998224725").await;
        let other = insert_workspace(&pool, "11144477735").await;
        insert_member(&pool, workspace, bia, Role::Owner).await;
        let id = insert_member(&pool, workspace, ana, Role::Admin).await;
        let member = |role| {
            let data = MemberData {
                workspace_id: workspace,
                workspace_kind: WorkspaceKind::Individual,
                user_id: ana,
                role,
                finance_granted: false,
            };
            Member::restore(id, data)
        };
        let [admin, broker] = [Role::Admin, Role::Broker].map(member);
        let actor = Actor::new(bia, workspace, Vec::new(), Channel::Web);
        let event = || OutboxEvent::new(workspace, AUDIT_RECORDED, json!({}));
        insert_invitation(&pool, workspace, bia, "da-bia@example.com").await;
        insert_invitation(&pool, other, ana, "outra-conta@example.com").await;
        insert_invitation(&pool, workspace, ana, "nova@example.com").await;

        let demoted = repository.update(&admin, &broker, &actor, &event()).await;
        assert!(demoted.unwrap());
        insert_invitation(&pool, workspace, ana, "nova@example.com").await;
        let removed = repository.remove(&broker, &actor, &event()).await;
        assert!(removed.unwrap());

        let pending: Vec<String> = sqlx::query_scalar(
            "SELECT email FROM auth.invitations WHERE deleted_at IS NULL ORDER BY email",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(pending, ["da-bia@example.com", "outra-conta@example.com"]);
        let audited: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM kernel.outbox WHERE workspace_id = $1 AND payload->>'actor_id' = $2 \
             AND payload->>'entity' = 'invitation' AND payload->>'action' = 'deleted'",
        )
        .bind(workspace)
        .bind(bia.to_string())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(audited, 2);
    }
}
