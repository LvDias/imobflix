use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{insert_member, insert_rule_acceptance, lock_account, unless_duplicate};
use crate::application::repositories::traits::{Acceptance, InvitationRepository};
use crate::enterprise::entities::{Invitation, InvitationData, Member, RuleAcceptance};
use crate::enterprise::value_objects::{Email, Role};

pub struct PostgresInvitationRepository {
    pool: PgPool,
}

impl PostgresInvitationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct InvitationRow {
    id: Uuid,
    workspace_id: Uuid,
    email: String,
    email_normalized: String,
    role: String,
    token_hash: String,
    invited_by: Uuid,
    created_at: OffsetDateTime,
    expires_at: OffsetDateTime,
}

impl TryFrom<InvitationRow> for Invitation {
    type Error = UseCaseError;

    fn try_from(row: InvitationRow) -> Result<Self, Self::Error> {
        Ok(Invitation::restore(
            row.id,
            InvitationData {
                workspace_id: row.workspace_id,
                email: Email::restore(row.email, row.email_normalized),
                role: Role::parse(&row.role)?,
                token_hash: row.token_hash,
                invited_by: row.invited_by,
                created_at: row.created_at,
                expires_at: row.expires_at,
            },
        ))
    }
}

#[async_trait]
impl InvitationRepository for PostgresInvitationRepository {
    async fn insert(
        &self,
        invitation: &Invitation,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query(
            "INSERT INTO auth.invitations \
             (id, workspace_id, email, email_normalized, role, token_hash, invited_by, expires_at, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9)",
        )
        .bind(invitation.id())
        .bind(invitation.workspace_id())
        .bind(invitation.email().address())
        .bind(invitation.email().normalized())
        .bind(invitation.role().as_str())
        .bind(invitation.token_hash())
        .bind(invitation.invited_by())
        .bind(invitation.expires_at())
        .bind(invitation.created_at())
        .execute(&mut *tx)
        .await;
        if !unless_duplicate(inserted)? {
            return Ok(false);
        }
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn find_pending(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Invitation>, UseCaseError> {
        sqlx::query_as::<_, InvitationRow>(
            "SELECT id, workspace_id, email, email_normalized, role, token_hash, invited_by, created_at, expires_at \
             FROM auth.invitations \
             WHERE workspace_id = $1 AND id = $2 AND accepted_at IS NULL AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn find_pending_in_any_workspace(
        &self,
        id: Uuid,
    ) -> Result<Option<Invitation>, UseCaseError> {
        sqlx::query_as::<_, InvitationRow>(
            "SELECT id, workspace_id, email, email_normalized, role, token_hash, invited_by, created_at, expires_at \
             FROM auth.invitations WHERE id = $1 AND accepted_at IS NULL AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn find_accepted(&self, id: Uuid) -> Result<Option<Invitation>, UseCaseError> {
        sqlx::query_as::<_, InvitationRow>(
            "SELECT id, workspace_id, email, email_normalized, role, token_hash, invited_by, created_at, expires_at \
             FROM auth.invitations WHERE id = $1 AND accepted_at IS NOT NULL AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn list_pending(
        &self,
        workspace_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<Invitation>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM auth.invitations \
             WHERE workspace_id = $1 AND accepted_at IS NULL AND deleted_at IS NULL",
        )
        .bind(workspace_id)
        .fetch_one(&self.pool)
        .await?;
        let invitations = sqlx::query_as::<_, InvitationRow>(
            "SELECT id, workspace_id, email, email_normalized, role, token_hash, invited_by, created_at, expires_at \
             FROM auth.invitations WHERE workspace_id = $1 AND accepted_at IS NULL AND deleted_at IS NULL \
             ORDER BY created_at DESC, id DESC LIMIT $2 OFFSET $3",
        )
        .bind(workspace_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect::<Result<_, _>>()?;
        Ok((invitations, u64::try_from(total).unwrap_or_default()))
    }

    async fn renew(
        &self,
        before: &Invitation,
        after: &Invitation,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let renewed = sqlx::query(
            "UPDATE auth.invitations SET token_hash = $4, expires_at = $5, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND token_hash = $3 \
             AND accepted_at IS NULL AND deleted_at IS NULL",
        )
        .bind(before.workspace_id())
        .bind(before.id())
        .bind(before.token_hash())
        .bind(after.token_hash())
        .bind(after.expires_at())
        .execute(&mut *tx)
        .await?;
        if renewed.rows_affected() == 0 {
            return Ok(false);
        }
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn remove(
        &self,
        invitation: &Invitation,
        event: &OutboxEvent,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let removed = sqlx::query(
            "UPDATE auth.invitations SET deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND token_hash = $3 \
             AND accepted_at IS NULL AND deleted_at IS NULL",
        )
        .bind(invitation.workspace_id())
        .bind(invitation.id())
        .bind(invitation.token_hash())
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() == 0 {
            return Ok(false);
        }
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn accept(
        &self,
        invitation: &Invitation,
        member: &Member,
        rule: Option<&RuleAcceptance>,
        session_id: Uuid,
        now: OffsetDateTime,
        event: &OutboxEvent,
    ) -> Result<Acceptance, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let accepted = sqlx::query(
            "UPDATE auth.invitations SET accepted_at = $4, updated_at = $4 \
             WHERE workspace_id = $1 AND id = $2 AND token_hash = $3 \
             AND accepted_at IS NULL AND deleted_at IS NULL AND expires_at > $4",
        )
        .bind(invitation.workspace_id())
        .bind(invitation.id())
        .bind(invitation.token_hash())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if accepted.rows_affected() == 0 {
            return Ok(Acceptance::NoLongerValid);
        }
        if rule.is_some() {
            lock_account(&mut tx, member.workspace_id()).await?;
        }
        if !insert_member(&mut tx, member, session_id, "members_user_workspace_key").await? {
            return Ok(Acceptance::AlreadyMember);
        }
        if let Some(rule) = rule
            && !insert_rule_acceptance(&mut tx, rule).await?
        {
            return Ok(Acceptance::RuleChanged);
        }
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(Acceptance::Accepted)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use shared_kernel::{AUDIT_RECORDED, clock};
    use time::Duration;

    use super::*;
    use crate::enterprise::entities::MemberData;
    use crate::enterprise::value_objects::WorkspaceKind;
    use crate::test_support::{insert_user, insert_workspace};

    #[sqlx::test(migrations = "./migrations")]
    async fn writes_need_the_own_workspace_and_the_current_link(pool: PgPool) {
        shared_kernel::migrate(&pool).await.unwrap();
        let repository = PostgresInvitationRepository::new(pool.clone());
        let ana = insert_user(&pool, "ana@example.com", "62900000001").await;
        let workspace_id = insert_workspace(&pool, "52998224725").await;
        let other = insert_workspace(&pool, "11144477735").await;
        let now = clock::now();
        let session_id = Uuid::now_v7();
        let id = Uuid::now_v7();
        let version = |workspace_id, token_hash: &str| {
            Invitation::restore(
                id,
                InvitationData {
                    workspace_id,
                    email: Email::parse("nova@example.com").unwrap(),
                    role: Role::Broker,
                    token_hash: token_hash.into(),
                    invited_by: ana,
                    created_at: now,
                    expires_at: now + Duration::DAY,
                },
            )
        };
        let stored = version(workspace_id, "current");
        let event = OutboxEvent::new(workspace_id, AUDIT_RECORDED, json!({}));
        assert!(repository.insert(&stored, &event).await.unwrap());
        let member = Member::new(MemberData {
            workspace_id,
            workspace_kind: WorkspaceKind::Individual,
            user_id: ana,
            role: Role::Broker,
            finance_granted: false,
        })
        .unwrap();

        assert!(repository.find_pending(other, id).await.unwrap().is_none());
        for stale in [version(other, "current"), version(workspace_id, "old")] {
            assert!(!repository.renew(&stale, &stored, &event).await.unwrap());
            assert!(!repository.remove(&stale, &event).await.unwrap());
            let accepted = repository
                .accept(&stale, &member, None, session_id, now, &event)
                .await;
            assert_eq!(accepted.unwrap(), Acceptance::NoLongerValid);
        }
        let too_late = now + Duration::DAY;
        let expired = repository
            .accept(&stored, &member, None, session_id, too_late, &event)
            .await;
        assert_eq!(expired.unwrap(), Acceptance::NoLongerValid);

        let found = repository.find_pending(workspace_id, id).await.unwrap();
        assert_eq!(found, Some(stored.clone()));
        let event = OutboxEvent::new(workspace_id, AUDIT_RECORDED, json!({}));
        let accepted = repository
            .accept(&stored, &member, None, session_id, now, &event)
            .await;
        assert_eq!(accepted.unwrap(), Acceptance::Accepted);
        assert!(!repository.remove(&stored, &event).await.unwrap());
    }
}
