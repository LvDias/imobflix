use serde_json::Value;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{UseCaseError, clock};

pub const MAX_ATTEMPTS: i32 = 15;
pub const WORKSPACE_CREATED: &str = "workspace.created";

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct OutboxEvent {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub event_type: String,
    pub payload: Value,
    pub occurred_at: OffsetDateTime,
}

impl OutboxEvent {
    pub fn new(workspace_id: Uuid, event_type: &str, payload: Value) -> Self {
        Self {
            id: Uuid::now_v7(),
            workspace_id,
            event_type: event_type.to_string(),
            payload,
            occurred_at: clock::now(),
        }
    }
}

pub async fn publish(conn: &mut PgConnection, event: &OutboxEvent) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO kernel.outbox (id, workspace_id, event_type, payload, occurred_at) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(event.id)
    .bind(event.workspace_id)
    .bind(&event.event_type)
    .bind(&event.payload)
    .bind(event.occurred_at)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn lock_pending(
    conn: &mut PgConnection,
    limit: i64,
) -> Result<Vec<OutboxEvent>, UseCaseError> {
    let events = sqlx::query_as::<_, OutboxEvent>(
        "SELECT id, workspace_id, event_type, payload, occurred_at FROM kernel.outbox \
         WHERE processed_at IS NULL AND failed_at IS NULL AND next_attempt_at <= now() \
         ORDER BY next_attempt_at, id LIMIT $1 FOR UPDATE SKIP LOCKED",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?;
    Ok(events)
}

pub async fn mark_processed(conn: &mut PgConnection, id: Uuid) -> Result<(), UseCaseError> {
    sqlx::query("UPDATE kernel.outbox SET processed_at = now() WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn mark_failed_attempt(
    conn: &mut PgConnection,
    id: Uuid,
    error: &str,
) -> Result<bool, UseCaseError> {
    let gave_up = sqlx::query_scalar(
        "UPDATE kernel.outbox SET attempts = attempts + 1, last_error = $2, \
         next_attempt_at = now() + least(interval '1 second' * power(2, attempts + 1), interval '1 hour'), \
         failed_at = CASE WHEN attempts + 1 >= $3 THEN now() END \
         WHERE id = $1 RETURNING failed_at IS NOT NULL",
    )
    .bind(id)
    .bind(error)
    .bind(MAX_ATTEMPTS)
    .fetch_one(conn)
    .await?;
    Ok(gave_up)
}
