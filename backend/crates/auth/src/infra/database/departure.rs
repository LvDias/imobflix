use shared_kernel::{Actor, AuditAction, AuditChanges, AuditEntry, UseCaseError, outbox};
use sqlx::PgConnection;
use uuid::Uuid;

use super::postgres_invitation_repository::cancel_invitations_of;
use super::postgres_member_repository::{ManagerGuard, is_manager};
use super::workspace_kind;
use crate::enterprise::entities::{Member, MemberData};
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
    let rows: Vec<(Uuid, Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT id, user_id, kind, role, finance_granted FROM auth.members \
         WHERE workspace_id = $1 AND (id = $2 OR user_id = $3 OR role IN ('owner', 'admin')) \
         AND deleted_at IS NULL \
         ORDER BY id FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(member_id)
    .bind(actor.user_id())
    .fetch_all(&mut *conn)
    .await?;
    let members = rows
        .into_iter()
        .map(|(id, user_id, kind, role, finance_granted)| {
            let data = MemberData {
                workspace_id,
                workspace_kind: workspace_kind(&kind)?,
                user_id,
                role: Role::parse(&role)?,
                finance_granted,
            };
            Ok((Member::restore(id, data), workspace_kind(&kind)?))
        })
        .collect::<Result<Vec<_>, UseCaseError>>()?;
    let (author, kind) = members
        .iter()
        .find(|(member, _)| member.user_id() == actor.user_id())
        .ok_or(UseCaseError::Forbidden)?;
    if *kind != WorkspaceKind::Agency {
        return Err(UseCaseError::Forbidden);
    }
    let (leaver, _) = members
        .iter()
        .find(|(member, _)| member.id() == member_id)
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
    if is_manager(leaver) {
        let others: Vec<Uuid> = members
            .iter()
            .map(|(member, _)| member)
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
