use shared_kernel::UseCaseError;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::application::scope::Scope;

/// Starts a write of an agency. Who writes and who receives something share the lock of their
/// membership, which a departure takes alone, and always before any row (ADR 0003).
pub async fn begin(
    pool: &PgPool,
    scope: Scope,
    receivers: &[Uuid],
) -> Result<Transaction<'static, Postgres>, UseCaseError> {
    let mut tx = pool.begin().await?;
    let Some(author) = scope.agency_member_id() else {
        return Ok(tx);
    };
    let mut members = receivers.to_vec();
    members.push(author);
    members.sort_unstable();
    members.dedup();
    for member_id in &members {
        sqlx::query(
            "SELECT pg_advisory_xact_lock_shared(hashtextextended('customers.members:' || $1::text, 0))",
        )
        .bind(member_id)
        .execute(&mut *tx)
        .await?;
    }
    // In a query of its own: it has to see what was committed while the lock was awaited.
    let ended: Vec<Uuid> = sqlx::query_scalar(
        "SELECT member_id FROM customers.departures WHERE workspace_id = $1 AND member_id = ANY ($2)",
    )
    .bind(scope.workspace_id())
    .bind(&members)
    .fetch_all(&mut *tx)
    .await?;
    if ended.contains(&author) {
        return Err(UseCaseError::Forbidden);
    }
    if !ended.is_empty() {
        return Err(UseCaseError::Conflict("member".into()));
    }
    Ok(tx)
}

/// The departure of this membership: waits for the writes under way and stops the next ones.
#[cfg(test)]
pub async fn hold_alone(
    tx: &mut Transaction<'static, Postgres>,
    member_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('customers.members:' || $1::text, 0))",
    )
    .bind(member_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
