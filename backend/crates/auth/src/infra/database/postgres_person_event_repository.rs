use async_trait::async_trait;
use shared_kernel::{Channel, PageRequest, UseCaseError};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::repositories::traits::PersonEventRepository;
use crate::enterprise::entities::{PersonEvent, PersonEventKind};

pub struct PostgresPersonEventRepository {
    pool: PgPool,
}

impl PostgresPersonEventRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

pub(super) async fn insert_person_event(
    conn: &mut PgConnection,
    event: &PersonEvent,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO auth.person_events (id, user_id, event, session_id, channel, occurred_at) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(event.id)
    .bind(event.user_id)
    .bind(event.kind.as_str())
    .bind(event.session_id)
    .bind(event.channel.as_str())
    .bind(event.occurred_at)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct PersonEventRow {
    id: Uuid,
    user_id: Uuid,
    event: String,
    session_id: Option<Uuid>,
    channel: String,
    occurred_at: OffsetDateTime,
}

impl TryFrom<PersonEventRow> for PersonEvent {
    type Error = UseCaseError;

    fn try_from(row: PersonEventRow) -> Result<Self, Self::Error> {
        Ok(PersonEvent {
            id: row.id,
            user_id: row.user_id,
            kind: PersonEventKind::parse(&row.event)?,
            session_id: row.session_id,
            channel: Channel::parse(&row.channel)?,
            occurred_at: row.occurred_at,
        })
    }
}

#[async_trait]
impl PersonEventRepository for PostgresPersonEventRepository {
    async fn list(
        &self,
        user_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<PersonEvent>, u64), UseCaseError> {
        let events = sqlx::query_as::<_, PersonEventRow>(
            "SELECT id, user_id, event, session_id, channel, occurred_at FROM auth.person_events \
             WHERE user_id = $1 ORDER BY occurred_at DESC, id DESC LIMIT $2 OFFSET $3",
        )
        .bind(user_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(TryInto::try_into)
        .collect::<Result<_, _>>()?;
        let total: i64 =
            sqlx::query_scalar("SELECT count(*) FROM auth.person_events WHERE user_id = $1")
                .bind(user_id)
                .fetch_one(&self.pool)
                .await?;
        Ok((events, total.unsigned_abs()))
    }
}
