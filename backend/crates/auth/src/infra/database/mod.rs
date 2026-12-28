mod creci_check_rows;
#[cfg(test)]
mod creci_check_table_tests;
pub mod departure;
mod postgres_account_export_repository;
mod postgres_agency_rule_repository;
mod postgres_catalogue_broker_repository;
mod postgres_cleanup_repository;
mod postgres_contact_change_repository;
pub mod postgres_creci_check_repository;
mod postgres_invitation_repository;
mod postgres_member_repository;
mod postgres_membership_repository;
mod postgres_morning_email_repository;
mod postgres_notice_repository;
mod postgres_own_data_repository;
mod postgres_password_repository;
mod postgres_person_event_repository;
pub mod postgres_platform_access;
pub mod postgres_platform_case_repository;
pub mod postgres_platform_entry_repository;
mod postgres_profile_repository;
mod postgres_public_broker_repository;
mod postgres_push_device_repository;
mod postgres_rate_limit_repository;
mod postgres_session_repository;
mod postgres_sign_up_repository;
mod postgres_terms_email_repository;
mod postgres_terms_repository;
mod postgres_two_factor_repository;
mod postgres_user_repository;
mod postgres_workspace_repository;

pub use postgres_account_export_repository::PostgresAccountExportRepository;
pub use postgres_agency_rule_repository::PostgresAgencyRuleRepository;
pub use postgres_catalogue_broker_repository::PostgresCatalogueBrokerRepository;
pub use postgres_cleanup_repository::PostgresCleanupRepository;
pub use postgres_contact_change_repository::PostgresContactChangeRepository;
pub use postgres_invitation_repository::PostgresInvitationRepository;
pub use postgres_member_repository::{ManagerGuard, PostgresMemberRepository, current_actor};
pub use postgres_membership_repository::PostgresMembershipRepository;
pub use postgres_morning_email_repository::PostgresMorningEmailRepository;
pub use postgres_notice_repository::PostgresNoticeRepository;
pub use postgres_own_data_repository::PostgresOwnDataRepository;
pub use postgres_password_repository::PostgresPasswordRepository;
pub use postgres_person_event_repository::PostgresPersonEventRepository;
pub use postgres_profile_repository::PostgresProfileRepository;
pub use postgres_public_broker_repository::PostgresPublicBrokerRepository;
pub use postgres_push_device_repository::PostgresPushDeviceRepository;
pub use postgres_rate_limit_repository::PostgresRateLimitRepository;
pub use postgres_session_repository::PostgresSessionRepository;
pub use postgres_sign_up_repository::PostgresSignUpRepository;
pub use postgres_terms_email_repository::PostgresTermsEmailRepository;
pub use postgres_terms_repository::PostgresTermsRepository;
pub use postgres_two_factor_repository::PostgresTwoFactorRepository;
pub use postgres_user_repository::PostgresUserRepository;
pub use postgres_workspace_repository::PostgresWorkspaceRepository;

use shared_kernel::UseCaseError;
use sqlx::PgConnection;
use sqlx::postgres::PgQueryResult;
use uuid::Uuid;

use crate::enterprise::entities::{Member, RuleAcceptance};
use crate::enterprise::value_objects::WorkspaceKind;

fn unless_duplicate(result: Result<PgQueryResult, sqlx::Error>) -> Result<bool, UseCaseError> {
    match result {
        Ok(_) => Ok(true),
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn unless_violates(
    index: &str,
    result: Result<PgQueryResult, sqlx::Error>,
) -> Result<bool, UseCaseError> {
    match result {
        Err(sqlx::Error::Database(error))
            if error.is_unique_violation() && error.constraint() == Some(index) =>
        {
            Ok(false)
        }
        result => Ok(result.map(|_| true)?),
    }
}

/// Refused too when the login was closed while this waited: no account begins or opens for it.
async fn lock_person(conn: &mut PgConnection, user_id: Uuid) -> Result<(), UseCaseError> {
    sqlx::query("SELECT 1 FROM auth.users WHERE id = $1 AND deleted_at IS NULL FOR UPDATE")
        .bind(user_id)
        .fetch_optional(conn)
        .await?
        .map(|_| ())
        .ok_or(UseCaseError::Unauthorized)
}

/// Whether the account is open, and it stays so until the end of this transaction. Always after `lock_person`.
async fn lock_account(conn: &mut PgConnection, workspace_id: Uuid) -> Result<bool, UseCaseError> {
    let is_open: Option<bool> = sqlx::query_scalar(
        "SELECT suspended_at IS NULL FROM auth.workspaces WHERE id = $1 FOR SHARE",
    )
    .bind(workspace_id)
    .fetch_optional(conn)
    .await?;
    Ok(is_open.unwrap_or_default())
}

async fn insert_rule_acceptance(
    conn: &mut PgConnection,
    acceptance: &RuleAcceptance,
) -> Result<bool, UseCaseError> {
    let inserted = sqlx::query(
        "INSERT INTO auth.rule_acceptances (id, workspace_id, member_id, workspace_name, text_version, hold_days, accepted_at) \
         SELECT $1, w.id, m.id, w.name, $4, w.hold_days, $6 \
         FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id \
         WHERE w.id = $2 AND m.id = $3 AND w.hold_days = $5 AND m.deleted_at IS NULL",
    )
    .bind(acceptance.id)
    .bind(acceptance.workspace_id)
    .bind(acceptance.member_id)
    .bind(acceptance.text_version)
    .bind(acceptance.hold_days.days())
    .bind(acceptance.accepted_at)
    .execute(conn)
    .await?;
    Ok(inserted.rows_affected() > 0)
}

async fn insert_member(
    conn: &mut PgConnection,
    member: &Member,
    session_id: Uuid,
    index: &str,
) -> Result<bool, UseCaseError> {
    lock_person(conn, member.user_id()).await?;
    let inserted = unless_violates(
        index,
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
