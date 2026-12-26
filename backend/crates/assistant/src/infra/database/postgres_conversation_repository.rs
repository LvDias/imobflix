use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::types::Json;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::records::{AssistantRecords, RecordsLock};
use crate::application::repositories::traits::{ConversationRepository, Stored, Writer};
use crate::enterprise::entities::{
    Author, Conversation, LinkedRecord, Message, RecordKind, ScreenLink,
};

const ATTEMPTS: usize = 5;

#[derive(Serialize, Deserialize)]
struct LinkRow {
    label: String,
    href: String,
}

#[derive(sqlx::FromRow)]
struct MessageRow {
    id: Uuid,
    author: String,
    body: String,
    created_at: OffsetDateTime,
    links: Json<Vec<LinkRow>>,
    has_outside_contact: bool,
    is_interrupted: bool,
    answer_to: Option<Uuid>,
}

impl MessageRow {
    fn into_message(self) -> Result<Message, UseCaseError> {
        let links = self.links.0.into_iter();
        Ok(Message {
            id: self.id,
            author: stored("messages.author", Author::parse(&self.author))?,
            body: self.body,
            created_at: self.created_at,
            links: links
                .map(|LinkRow { label, href }| ScreenLink { label, href })
                .collect(),
            has_outside_contact: self.has_outside_contact,
            is_interrupted: self.is_interrupted,
            answer_to: self.answer_to,
        })
    }
}

pub struct PostgresConversationRepository {
    pool: PgPool,
    records: Arc<dyn AssistantRecords>,
}

impl PostgresConversationRepository {
    pub fn new(pool: PgPool, records: Arc<dyn AssistantRecords>) -> Self {
        Self { pool, records }
    }

    async fn try_to_add(
        &self,
        writer: Writer,
        id: Uuid,
        message: &Message,
    ) -> Result<Option<Stored>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let linked = links(&mut tx, writer.workspace_id, &[id]).await?;
        let records = linked.get(&id).cloned().unwrap_or_default();
        let lock = self.records.lock(&mut tx, writer.workspace_id, &records);
        match lock.await? {
            RecordsLock::Held => {}
            RecordsLock::Anonymized => return Ok(Some(Stored::Anonymized)),
            RecordsLock::Moved => return Ok(None),
        }
        if !lock_conversation(&mut tx, writer, id).await? {
            return Ok(Some(Stored::Erased));
        }
        if links(&mut tx, writer.workspace_id, &[id]).await? != linked {
            return Ok(None);
        }
        if !insert_message(&mut tx, writer.workspace_id, id, message).await? {
            return Ok(Some(Stored::Repeated));
        }
        sqlx::query(
            "UPDATE assistant.conversations SET last_message_at = greatest(last_message_at, $3) \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(writer.workspace_id)
        .bind(id)
        .bind(message.created_at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Some(Stored::Yes))
    }
}

#[derive(sqlx::FromRow)]
struct ConversationRow {
    id: Uuid,
    created_at: OffsetDateTime,
    last_message_at: OffsetDateTime,
}

impl ConversationRow {
    fn with(self, links: &mut BTreeMap<Uuid, Vec<LinkedRecord>>) -> Conversation {
        Conversation {
            id: self.id,
            created_at: self.created_at,
            last_message_at: self.last_message_at,
            records: links.remove(&self.id).unwrap_or_default(),
        }
    }
}

async fn links(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    ids: &[Uuid],
) -> Result<BTreeMap<Uuid, Vec<LinkedRecord>>, UseCaseError> {
    let rows: Vec<(Uuid, String, Uuid, OffsetDateTime)> = sqlx::query_as(
        "SELECT conversation_id, kind, record_id, read_at FROM assistant.conversation_records \
         WHERE workspace_id = $1 AND conversation_id = ANY ($2) \
         ORDER BY conversation_id, kind, record_id",
    )
    .bind(workspace_id)
    .bind(ids)
    .fetch_all(conn)
    .await?;
    let mut links = BTreeMap::<Uuid, Vec<LinkedRecord>>::new();
    for (conversation_id, kind, id, read_at) in rows {
        let kind = stored("conversation_records.kind", RecordKind::parse(&kind))?;
        let records = links.entry(conversation_id).or_default();
        records.push(LinkedRecord { kind, id, read_at });
    }
    Ok(links)
}

fn stored<T>(column: &str, value: Option<T>) -> Result<T, UseCaseError> {
    value.ok_or_else(|| UseCaseError::Internal(format!("invalid {column} in the database")))
}

async fn lock_conversation(
    conn: &mut PgConnection,
    writer: Writer,
    id: Uuid,
) -> Result<bool, UseCaseError> {
    let found = sqlx::query(
        "SELECT id FROM assistant.conversations \
         WHERE workspace_id = $1 AND member_id = $2 AND id = $3 FOR UPDATE",
    )
    .bind(writer.workspace_id)
    .bind(writer.member_id)
    .bind(id)
    .fetch_optional(conn)
    .await?;
    Ok(found.is_some())
}

/// False when the id is already of another message, of any account.
async fn insert_message(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    conversation_id: Uuid,
    message: &Message,
) -> Result<bool, UseCaseError> {
    let links = message.links.iter().cloned();
    let links: Vec<_> = links
        .map(|ScreenLink { label, href }| LinkRow { label, href })
        .collect();
    let inserted = sqlx::query(
        "INSERT INTO assistant.messages (id, workspace_id, conversation_id, author, body, \
         created_at, links, has_outside_contact, is_interrupted, answer_to) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(message.id)
    .bind(workspace_id)
    .bind(conversation_id)
    .bind(message.author.as_str())
    .bind(&message.body)
    .bind(message.created_at)
    .bind(Json(links))
    .bind(message.has_outside_contact)
    .bind(message.is_interrupted)
    .bind(message.answer_to)
    .execute(conn)
    .await?;
    Ok(inserted.rows_affected() == 1)
}

#[async_trait]
impl ConversationRepository for PostgresConversationRepository {
    async fn list(
        &self,
        writer: Writer,
        page: PageRequest,
    ) -> Result<(Vec<Conversation>, u64), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM assistant.conversations WHERE workspace_id = $1 AND member_id = $2",
        )
        .bind(writer.workspace_id)
        .bind(writer.member_id)
        .fetch_one(&mut *conn)
        .await?;
        let rows: Vec<ConversationRow> = sqlx::query_as(
            "SELECT id, created_at, last_message_at FROM assistant.conversations \
             WHERE workspace_id = $1 AND member_id = $2 \
             ORDER BY last_message_at DESC, id DESC LIMIT $3 OFFSET $4",
        )
        .bind(writer.workspace_id)
        .bind(writer.member_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut links = links(&mut conn, writer.workspace_id, &ids).await?;
        let conversations = rows.into_iter().map(|row| row.with(&mut links)).collect();
        Ok((conversations, total.unsigned_abs()))
    }

    async fn find(&self, writer: Writer, id: Uuid) -> Result<Option<Conversation>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let row: Option<ConversationRow> = sqlx::query_as(
            "SELECT id, created_at, last_message_at FROM assistant.conversations \
             WHERE workspace_id = $1 AND member_id = $2 AND id = $3",
        )
        .bind(writer.workspace_id)
        .bind(writer.member_id)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
        let mut links = links(&mut conn, writer.workspace_id, &[id]).await?;
        Ok(row.map(|row| row.with(&mut links)))
    }

    async fn messages(&self, writer: Writer, id: Uuid) -> Result<Vec<Message>, UseCaseError> {
        let rows: Vec<MessageRow> = sqlx::query_as(
            "SELECT m.id, m.author, m.body, m.created_at, m.links, m.has_outside_contact, \
             m.is_interrupted, m.answer_to FROM assistant.messages m \
             JOIN assistant.conversations c ON c.workspace_id = m.workspace_id \
             AND c.id = m.conversation_id \
             WHERE c.workspace_id = $1 AND c.member_id = $2 AND c.id = $3 \
             ORDER BY m.created_at, m.id",
        )
        .bind(writer.workspace_id)
        .bind(writer.member_id)
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter().map(MessageRow::into_message).collect()
    }

    async fn conversation_of(
        &self,
        writer: Writer,
        question_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let id = sqlx::query_scalar(
            "SELECT c.id FROM assistant.messages m \
             JOIN assistant.conversations c ON c.workspace_id = m.workspace_id \
             AND c.id = m.conversation_id \
             WHERE c.workspace_id = $1 AND c.member_id = $2 AND m.id = $3 AND m.author = $4",
        )
        .bind(writer.workspace_id)
        .bind(writer.member_id)
        .bind(question_id)
        .bind(Author::Person.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(id)
    }

    async fn start(
        &self,
        writer: Writer,
        question: &Message,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let id = Uuid::now_v7();
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO assistant.conversations (id, workspace_id, member_id, created_at, last_message_at) \
             VALUES ($1, $2, $3, $4, $4)",
        )
        .bind(id)
        .bind(writer.workspace_id)
        .bind(writer.member_id)
        .bind(question.created_at)
        .execute(&mut *tx)
        .await?;
        if !insert_message(&mut tx, writer.workspace_id, id, question).await? {
            return Ok(None);
        }
        tx.commit().await?;
        Ok(Some(id))
    }

    async fn link(
        &self,
        writer: Writer,
        id: Uuid,
        records: &[LinkedRecord],
        consulted: &OutboxEvent,
    ) -> Result<Stored, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        outbox::publish(&mut tx, consulted).await?;
        if !lock_conversation(&mut tx, writer, id).await? {
            tx.commit().await?;
            return Ok(Stored::Erased);
        }
        let kinds: Vec<&str> = records.iter().map(|record| record.kind.as_str()).collect();
        let ids: Vec<Uuid> = records.iter().map(|record| record.id).collect();
        let read_at: Vec<OffsetDateTime> = records.iter().map(|record| record.read_at).collect();
        sqlx::query(
            "INSERT INTO assistant.conversation_records AS linked \
             (workspace_id, conversation_id, kind, record_id, read_at) \
             SELECT $1, $2, kind, id, min(read_at) \
             FROM unnest($3::text[], $4::uuid[], $5::timestamptz[]) read (kind, id, read_at) \
             GROUP BY kind, id ON CONFLICT (workspace_id, conversation_id, kind, record_id) \
             DO UPDATE SET read_at = excluded.read_at WHERE linked.read_at > excluded.read_at",
        )
        .bind(writer.workspace_id)
        .bind(id)
        .bind(kinds)
        .bind(ids)
        .bind(read_at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Stored::Yes)
    }

    async fn add(
        &self,
        writer: Writer,
        id: Uuid,
        message: &Message,
    ) -> Result<Stored, UseCaseError> {
        for _ in 0..ATTEMPTS {
            if let Some(stored) = self.try_to_add(writer, id, message).await? {
                return Ok(stored);
            }
        }
        Err(UseCaseError::Conflict("conversation".into()))
    }

    async fn erase(&self, writer: Writer, id: Uuid) -> Result<bool, UseCaseError> {
        let erased = sqlx::query(
            "DELETE FROM assistant.conversations WHERE workspace_id = $1 AND member_id = $2 AND id = $3",
        )
        .bind(writer.workspace_id)
        .bind(writer.member_id)
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(erased.rows_affected() == 1)
    }
}
