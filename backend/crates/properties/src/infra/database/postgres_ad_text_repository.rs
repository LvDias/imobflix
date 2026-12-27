use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

use super::property_row::stored;
use super::site_listing_copy::public;
use super::write_door::{WriteDoor, lock_property};
use crate::application::repositories::traits::{AdText, AdTextChange, AdTextRepository, AdTexts};
use crate::application::scope::Writer;
use crate::enterprise::value_objects::AdChannel;

const CLOSED: &str = "Este imóvel foi removido ou ficou sem os dados do proprietário.";

pub struct PostgresAdTextRepository {
    door: WriteDoor,
}

impl PostgresAdTextRepository {
    pub fn new(door: WriteDoor) -> Self {
        Self { door }
    }
}

/// What a text may say of the property. The address is not in it: a text has none.
fn source_hash() -> String {
    format!(
        "encode(sha256(convert_to(jsonb_build_array(p.purpose, p.status, p.description, {})::text, 'UTF8')), 'hex')",
        public("p")
    )
}

#[async_trait]
impl AdTextRepository for PostgresAdTextRepository {
    async fn list(&self, workspace_id: Uuid, property_id: Uuid) -> Result<AdTexts, UseCaseError> {
        let sql = format!(
            "SELECT {}, t.channel, t.body, t.source_hash, t.version \
             FROM properties.properties p LEFT JOIN properties.ad_texts t \
               ON t.workspace_id = p.workspace_id AND t.property_id = p.id \
             WHERE p.workspace_id = $1 AND p.id = $2 AND p.transferred_at IS NULL ORDER BY t.channel",
            source_hash()
        );
        type Row = (
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<i64>,
        );
        let rows: Vec<Row> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(property_id)
            .fetch_all(&self.door.pool)
            .await?;
        let source_hash = rows.first().map(|row| row.0.clone());
        let source_hash = source_hash.ok_or(UseCaseError::NotFound("property"))?;
        let mut texts = Vec::new();
        for row in rows {
            if let (_, Some(channel), Some(text), Some(source_hash), Some(version)) = row {
                texts.push(AdText {
                    channel: stored("ad_texts.channel", AdChannel::parse(&channel))?,
                    text,
                    source_hash,
                    version,
                });
            }
        }
        Ok(AdTexts { source_hash, texts })
    }

    async fn save(
        &self,
        writer: &Writer<'_>,
        change: AdTextChange,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = writer.actor.workspace_id();
        let mut tx = self.door.open(writer.actor).await?;
        let saved = hold(&mut tx, writer, change.property_id, change.channel).await?;
        let is_saved = |(text, source_hash, _): &(String, String, i64)| {
            *text == change.text && *source_hash == change.source_hash
        };
        if saved.as_ref().is_some_and(is_saved) {
            return Ok(());
        }
        let version = saved.map_or(0, |(_, _, version)| version);
        if version != change.version || !is_same_source(&mut tx, workspace_id, &change).await? {
            return Err(UseCaseError::Conflict("property_ad_text".into()));
        }
        sqlx::query(
            "INSERT INTO properties.ad_texts AS t (workspace_id, property_id, channel, body, source_hash, version) \
             VALUES ($1, $2, $3, $4, $5, 1) ON CONFLICT (property_id, channel) \
             DO UPDATE SET body = excluded.body, source_hash = excluded.source_hash, version = t.version + 1",
        )
        .bind(workspace_id)
        .bind(change.property_id)
        .bind(change.channel.as_str())
        .bind(&change.text)
        .bind(&change.source_hash)
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        writer: &Writer<'_>,
        property_id: Uuid,
        channel: AdChannel,
        version: i64,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.door.open(writer.actor).await?;
        let Some((_, _, saved)) = hold(&mut tx, writer, property_id, channel).await? else {
            return Ok(());
        };
        if saved != version {
            return Err(UseCaseError::Conflict("property_ad_text".into()));
        }
        sqlx::query(
            "UPDATE properties.ad_texts SET body = NULL \
             WHERE workspace_id = $1 AND property_id = $2 AND channel = $3",
        )
        .bind(writer.actor.workspace_id())
        .bind(property_id)
        .bind(channel.as_str())
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }
}

/// Locks the property, and reads the text, its source and its version.
async fn hold(
    conn: &mut PgConnection,
    writer: &Writer<'_>,
    property_id: Uuid,
    channel: AdChannel,
) -> Result<Option<(String, String, i64)>, UseCaseError> {
    let held = lock_property(conn, writer, property_id).await?;
    if held.is_closed {
        return Err(UseCaseError::Refused(CLOSED.into()));
    }
    let saved = sqlx::query_as(
        "SELECT body, source_hash, version FROM properties.ad_texts \
         WHERE workspace_id = $1 AND property_id = $2 AND channel = $3 AND body IS NOT NULL",
    )
    .bind(writer.actor.workspace_id())
    .bind(property_id)
    .bind(channel.as_str());
    Ok(saved.fetch_optional(conn).await?)
}

/// Whether the property is still the one that the person read.
async fn is_same_source(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    change: &AdTextChange,
) -> Result<bool, UseCaseError> {
    let sql = format!(
        "SELECT {} = $3 FROM properties.properties p WHERE p.workspace_id = $1 AND p.id = $2",
        source_hash()
    );
    let is_same = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(change.property_id)
        .bind(&change.source_hash);
    Ok(is_same.fetch_one(conn).await?)
}

/// Of a property whose data is erased.
pub async fn erase(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "DELETE FROM properties.ad_texts WHERE workspace_id = $1 AND property_id = ANY ($2)",
    )
    .bind(workspace_id)
    .bind(property_ids)
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
