use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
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
        share(&mut tx, *member_id).await?;
    }
    refuse_ended(&mut tx, scope.workspace_id(), &members, author).await?;
    Ok(tx)
}

async fn share(conn: &mut PgConnection, member_id: Uuid) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock_shared(hashtextextended('customers.members:' || $1::text, 0))",
    )
    .bind(member_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The same, for who writes in a transaction that another module started.
pub async fn hold_for_write(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    author: Uuid,
) -> Result<(), UseCaseError> {
    share(conn, author).await?;
    refuse_ended(conn, workspace_id, &[author], author).await
}

/// In a query of its own: it has to see what was committed while the lock was awaited.
async fn refuse_ended(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    members: &[Uuid],
    author: Uuid,
) -> Result<(), UseCaseError> {
    let ended: Vec<Uuid> = sqlx::query_scalar(
        "SELECT member_id FROM customers.departures WHERE workspace_id = $1 AND member_id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(members)
    .fetch_all(conn)
    .await?;
    if ended.contains(&author) {
        return Err(UseCaseError::Forbidden);
    }
    if !ended.is_empty() {
        return Err(UseCaseError::Conflict("member".into()));
    }
    Ok(())
}

/// The departure and the change of a role: waits for the writes of `leaver` under way and stops the next ones.
/// Who asks for it shares their own lock, as in any other write.
pub async fn hold_for_departure(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    leaver: Uuid,
    author: Uuid,
) -> Result<(), UseCaseError> {
    let mut members = [leaver, author];
    members.sort_unstable();
    for member_id in members {
        if member_id != leaver {
            share(conn, member_id).await?;
            continue;
        }
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('customers.members:' || $1::text, 0))",
        )
        .bind(member_id)
        .execute(&mut *conn)
        .await?;
    }
    refuse_ended(conn, workspace_id, &members, author).await
}

#[cfg(test)]
mod tests;
