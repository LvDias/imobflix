use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError, outbox};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use super::postgres_invitation_repository::cancel_invitations_of;
use super::postgres_member_repository::{ManagerGuard, is_manager};
use super::postgres_person_event_repository::insert_person_event;
use super::postgres_two_factor_repository::consume;
use super::workspace_kind;
use crate::application::current_password::CurrentPasswordCheck;
use crate::application::identity::{ConfirmedIdentity, missing_code};
use crate::enterprise::entities::{Member, MemberData, PersonEvent, PersonEventKind, SecondFactor};
use crate::enterprise::value_objects::{Role, WorkspaceKind};

/// The part of `auth` in a departure, in the transaction that also hides the customers (ADR 0003).
/// The person leaves by themselves, or a manager removes them. The owner never leaves. Every owner
/// and admin is held too, in the order of the other writes that take a role away.
pub async fn end_membership(
    conn: &mut PgConnection,
    actor: &Actor,
    member_id: Uuid,
    guard: &dyn ManagerGuard,
) -> Result<(), UseCaseError> {
    let workspace_id = actor.workspace_id();
    let members = people_of(conn, actor, member_id, "FOR UPDATE").await?;
    let (_, leaver) = author_and_leaver(&members, actor, member_id)?;
    if is_manager(leaver) {
        let others: Vec<Uuid> = members
            .iter()
            .filter(|member| is_manager(member) && member.id() != member_id)
            .map(Member::id)
            .collect();
        guard.check(conn, workspace_id, member_id, &others).await?;
    }
    sqlx::query(
        "UPDATE auth.members SET deleted_at = now(), updated_at = now() \
         WHERE workspace_id = $1 AND id = $2",
    )
    .bind(workspace_id)
    .bind(member_id)
    .execute(&mut *conn)
    .await?;
    let changes = AuditChanges::new().value("role", leaver.role().as_str());
    let event = AuditEntry::new(actor, AuditAction::Deleted, "member", member_id, changes)
        .into_event(workspace_id)?;
    outbox::publish(conn, &event).await?;
    cancel_invitations_of(conn, leaver, actor).await
}

/// The role of who asks. Without a lock, so that nobody spends an attempt on what they may not do:
/// `end_membership` checks it all again.
pub async fn may_end_membership(
    conn: &mut PgConnection,
    actor: &Actor,
    member_id: Uuid,
) -> Result<Role, UseCaseError> {
    let members = people_of(conn, actor, member_id, "").await?;
    let (author, _) = author_and_leaver(&members, actor, member_id)?;
    Ok(author.role())
}

async fn people_of(
    conn: &mut PgConnection,
    actor: &Actor,
    member_id: Uuid,
    lock: &'static str,
) -> Result<Vec<Member>, UseCaseError> {
    let workspace_id = actor.workspace_id();
    let sql = format!(
        "SELECT id, user_id, kind, role, finance_granted FROM auth.members \
         WHERE workspace_id = $1 AND (id = $2 OR user_id = $3 OR role IN ('owner', 'admin')) \
         AND deleted_at IS NULL \
         ORDER BY id {lock}"
    );
    let rows: Vec<(Uuid, Uuid, String, String, bool)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(member_id)
        .bind(actor.user_id())
        .fetch_all(conn)
        .await?;
    rows.into_iter()
        .map(|(id, user_id, kind, role, finance_granted)| {
            let kind = workspace_kind(&kind)?;
            if kind != WorkspaceKind::Agency {
                return Err(UseCaseError::Forbidden);
            }
            let data = MemberData {
                workspace_id,
                workspace_kind: kind,
                user_id,
                role: Role::parse(&role)?,
                finance_granted,
            };
            Ok(Member::restore(id, data))
        })
        .collect()
}

fn author_and_leaver<'a>(
    members: &'a [Member],
    actor: &Actor,
    member_id: Uuid,
) -> Result<(&'a Member, &'a Member), UseCaseError> {
    let author = members
        .iter()
        .find(|member| member.user_id() == actor.user_id())
        .ok_or(UseCaseError::Forbidden)?;
    let leaver = members
        .iter()
        .find(|member| member.id() == member_id)
        .ok_or(UseCaseError::NotFound("member"))?;
    if leaver.id() != author.id() {
        // The role of now, not the one the request started with.
        if !matches!(author.role(), Role::Owner | Role::Admin) {
            return Err(UseCaseError::Forbidden);
        }
        leaver.ensure_managed_by(author)?;
    } else if leaver.role() == Role::Owner {
        return Err(UseCaseError::Forbidden);
    }
    Ok((author, leaver))
}

/// The end of what cannot be undone, in its transaction: the password and the second step are still the
/// ones that were checked, and the code serves only once. The row of the second step is the last lock.
pub async fn spend_identity(
    conn: &mut PgConnection,
    identity: &ConfirmedIdentity,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    let user_id = identity.user.id();
    let is_on: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM auth.two_factors WHERE user_id = $1 AND enabled_at IS NOT NULL)",
    )
    .bind(user_id)
    .fetch_one(&mut *conn)
    .await?;
    match &identity.second {
        None if is_on => return Err(missing_code()),
        None => {}
        Some(second) => {
            let left = consume(conn, second.two_factor_id, second.factor, now).await?;
            left.ok_or(UseCaseError::CodeInvalid)?;
            if matches!(second.factor, SecondFactor::RecoveryCode { .. }) {
                let kind = PersonEventKind::RecoveryCodeUsed;
                let event = PersonEvent::new(kind, user_id, Some(identity.session_id), now);
                insert_person_event(conn, &event).await?;
            }
        }
    }
    let password_hash: Option<String> = sqlx::query_scalar(
        "SELECT password_hash FROM auth.users WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(user_id)
    .fetch_optional(conn)
    .await?;
    if password_hash.as_deref() != Some(identity.user.password_hash()) {
        return Err(CurrentPasswordCheck::wrong());
    }
    Ok(())
}
