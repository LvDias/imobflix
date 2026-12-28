use serde_json::Value;
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{UseCaseError, clock};

pub const MAX_ATTEMPTS: i32 = 15;

macro_rules! event_types {
    ($($name:ident = $value:literal),+ $(,)?) => {
        $(pub const $name: &str = $value;)+
        pub const EVENT_TYPES: &[&str] = &[$($name),+];
    };
}

event_types! {
    AUDIT_RECORDED = "audit.recorded",
    WORKSPACE_CREATED = "workspace.created",
    DEAL_CLOSED = "deal.closed",
    DEAL_REOPENED = "deal.reopened",
    PROPERTY_CAPTOR_TOLD = "property.captor_told",
    PROPERTY_OFFER_CLOSED = "property.offer_closed",
    PROPERTY_OFFER_ACCESS_ENDED = "property.offer_access_ended",
    RENTAL_FEE_RECORDED = "rental.fee_recorded",
    RENTAL_FEE_CHANGED = "rental.fee_changed",
}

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
    if !EVENT_TYPES.contains(&event.event_type.as_str()) {
        return Err(UseCaseError::Internal("unknown outbox event type".into()));
    }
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

pub async fn publish_all(
    conn: &mut PgConnection,
    events: &[OutboxEvent],
) -> Result<(), UseCaseError> {
    if events.is_empty() {
        return Ok(());
    }
    if events
        .iter()
        .any(|event| !EVENT_TYPES.contains(&event.event_type.as_str()))
    {
        return Err(UseCaseError::Internal("unknown outbox event type".into()));
    }
    let ids: Vec<Uuid> = events.iter().map(|event| event.id).collect();
    let workspace_ids: Vec<Uuid> = events.iter().map(|event| event.workspace_id).collect();
    let event_types: Vec<&str> = events
        .iter()
        .map(|event| event.event_type.as_str())
        .collect();
    let payloads: Vec<&Value> = events.iter().map(|event| &event.payload).collect();
    let instants: Vec<OffsetDateTime> = events.iter().map(|event| event.occurred_at).collect();
    sqlx::query(
        "INSERT INTO kernel.outbox (id, workspace_id, event_type, payload, occurred_at) \
         SELECT id, workspace_id, event_type, payload, occurred_at \
         FROM unnest($1::uuid[], $2::uuid[], $3::text[], $4::jsonb[], $5::timestamptz[]) \
         WITH ORDINALITY AS event (id, workspace_id, event_type, payload, occurred_at, position) \
         ORDER BY position",
    )
    .bind(ids)
    .bind(workspace_ids)
    .bind(event_types)
    .bind(payloads)
    .bind(instants)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn lock_pending(
    conn: &mut PgConnection,
    event_types: &[&str],
    limit: i64,
) -> Result<Vec<OutboxEvent>, UseCaseError> {
    let events = sqlx::query_as::<_, OutboxEvent>(
        "SELECT id, workspace_id, event_type, payload, occurred_at FROM kernel.outbox \
         WHERE processed_at IS NULL AND failed_at IS NULL AND next_attempt_at <= now() \
         AND event_type = ANY ($1) ORDER BY next_attempt_at, id LIMIT $2 FOR UPDATE SKIP LOCKED",
    )
    .bind(event_types)
    .bind(limit)
    .fetch_all(conn)
    .await?;
    Ok(events)
}

/// How many wait since then, and how many gave up, whenever it was: nobody tries those again.
// shortcut: reads the whole table. Before it has 1 million events, when this takes more than 1 second, or with the next
// migration of the kernel: an index on (failed_at) WHERE failed_at IS NOT NULL AND processed_at IS NULL, and two counts.
pub async fn count_stuck(
    conn: &mut PgConnection,
    event_types: &[&str],
    since: OffsetDateTime,
) -> Result<(i64, i64), UseCaseError> {
    let counts = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE failed_at IS NULL AND occurred_at <= $2), count(failed_at) \
         FROM kernel.outbox WHERE processed_at IS NULL AND event_type = ANY ($1)",
    )
    .bind(event_types)
    .bind(since)
    .fetch_one(conn)
    .await?;
    Ok(counts)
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

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sqlx::PgPool;

    use super::*;

    async fn stored(conn: &mut PgConnection) -> Vec<OutboxEvent> {
        sqlx::query_as(
            "SELECT id, workspace_id, event_type, payload, occurred_at FROM kernel.outbox \
             ORDER BY ctid",
        )
        .fetch_all(conn)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn publishing_together_stores_the_same_as_one_by_one(pool: PgPool) {
        crate::migrate(&pool).await.unwrap();
        let mut events: Vec<OutboxEvent> = [
            (
                AUDIT_RECORDED,
                json!({ "text": "a\"b, {c} \\ é NULL", "list": [1, null] }),
            ),
            (DEAL_CLOSED, Value::Null),
            (WORKSPACE_CREATED, json!({})),
            (AUDIT_RECORDED, json!("solto")),
        ]
        .into_iter()
        .map(|(event_type, payload)| OutboxEvent::new(Uuid::now_v7(), event_type, payload))
        .collect();
        events.reverse();
        let mut one_by_one = pool.begin().await.unwrap();
        for event in &events {
            publish(&mut one_by_one, event).await.unwrap();
        }
        let expected = stored(&mut one_by_one).await;
        one_by_one.rollback().await.unwrap();

        let mut together = pool.begin().await.unwrap();
        publish_all(&mut together, &events).await.unwrap();
        assert_eq!(stored(&mut together).await, expected);
        assert_eq!(expected, events);
    }

    #[sqlx::test(migrations = false)]
    async fn publishing_nothing_or_an_unknown_event_stores_nothing(pool: PgPool) {
        crate::migrate(&pool).await.unwrap();
        let mut conn = pool.acquire().await.unwrap();
        publish_all(&mut conn, &[]).await.unwrap();
        let known = OutboxEvent::new(Uuid::now_v7(), AUDIT_RECORDED, json!({}));
        let unknown = OutboxEvent::new(Uuid::now_v7(), "unknown", json!({}));
        let refused = publish_all(&mut conn, &[known, unknown]).await;
        assert!(matches!(refused, Err(UseCaseError::Internal(_))));
        assert_eq!(stored(&mut conn).await, []);
    }
}
