mod postgres_cleanup_repository;
mod postgres_contact_change_repository;
mod postgres_invitation_repository;
mod postgres_member_repository;
mod postgres_membership_repository;
mod postgres_notice_repository;
mod postgres_password_repository;
mod postgres_person_event_repository;
mod postgres_profile_repository;
mod postgres_rate_limit_repository;
mod postgres_session_repository;
mod postgres_sign_up_repository;
mod postgres_two_factor_repository;
mod postgres_user_repository;
mod postgres_workspace_repository;

pub use postgres_cleanup_repository::PostgresCleanupRepository;
pub use postgres_contact_change_repository::PostgresContactChangeRepository;
pub use postgres_invitation_repository::PostgresInvitationRepository;
pub use postgres_member_repository::PostgresMemberRepository;
pub use postgres_membership_repository::PostgresMembershipRepository;
pub use postgres_notice_repository::PostgresNoticeRepository;
pub use postgres_password_repository::PostgresPasswordRepository;
pub use postgres_person_event_repository::PostgresPersonEventRepository;
pub use postgres_profile_repository::PostgresProfileRepository;
pub use postgres_rate_limit_repository::PostgresRateLimitRepository;
pub use postgres_session_repository::PostgresSessionRepository;
pub use postgres_sign_up_repository::PostgresSignUpRepository;
pub use postgres_two_factor_repository::PostgresTwoFactorRepository;
pub use postgres_user_repository::PostgresUserRepository;
pub use postgres_workspace_repository::PostgresWorkspaceRepository;

use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use sqlx::postgres::PgQueryResult;
use uuid::Uuid;

use crate::enterprise::entities::Member;
use crate::enterprise::value_objects::WorkspaceKind;

fn unless_duplicate(result: Result<PgQueryResult, sqlx::Error>) -> Result<bool, UseCaseError> {
    match result {
        Ok(_) => Ok(true),
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => Ok(false),
        Err(error) => Err(error.into()),
    }
}

async fn lock_person(conn: &mut PgConnection, user_id: Uuid) -> Result<(), UseCaseError> {
    sqlx::query("SELECT 1 FROM auth.users WHERE id = $1 FOR UPDATE")
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

async fn insert_member(
    conn: &mut PgConnection,
    member: &Member,
    session_id: Uuid,
) -> Result<bool, UseCaseError> {
    lock_person(conn, member.user_id()).await?;
    let inserted = unless_duplicate(
        sqlx::query(
            "INSERT INTO auth.members (id, workspace_id, kind, user_id, role, finance_granted, created_at, updated_at) \
             VALUES ($1, $2, (SELECT kind FROM auth.workspaces WHERE id = $2), $3, $4, $5, now(), now())",
        )
        .bind(member.id())
        .bind(member.workspace_id())
        .bind(member.user_id())
        .bind(member.role().as_str())
        .bind(member.finance_granted())
        .execute(&mut *conn)
        .await,
    )?;
    if inserted {
        sqlx::query(
            "UPDATE auth.sessions SET active_workspace_id = $3 WHERE id = $1 AND user_id = $2 \
             AND NOT EXISTS (SELECT 1 FROM auth.members \
             WHERE user_id = $2 AND workspace_id <> $3 AND deleted_at IS NULL)",
        )
        .bind(session_id)
        .bind(member.user_id())
        .bind(member.workspace_id())
        .execute(conn)
        .await?;
    }
    Ok(inserted)
}

fn workspace_kind(stored: &str) -> Result<WorkspaceKind, UseCaseError> {
    WorkspaceKind::parse(stored)
        .ok_or_else(|| UseCaseError::Internal("unknown workspace kind".into()))
}
