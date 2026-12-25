use async_trait::async_trait;
use shared_kernel::{Actor, Encryption, OutboxEvent, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::captor_notice::{Told, tell_captor};
use super::postgres_property_repository::{MATCH_LIMIT, insert_event, touch};
use super::seen_by::{bind_seen, seen as seen_by};
use super::write_door::{WriteDoor, lock_in_agency};
use crate::application::repositories::traits::{
    AddressMatch, RegistryNumberRepository, RegistryNumberUpdate,
};
use crate::application::scope::{SeenBy, Writer};
use crate::enterprise::entities::property_code;
use crate::enterprise::value_objects::{HistoryKind, RegistryNumber, Section};

pub struct PostgresRegistryNumberRepository {
    pool: PgPool,
    door: WriteDoor,
    encryption: Encryption,
}

impl PostgresRegistryNumberRepository {
    pub fn new(door: impl Into<WriteDoor>, encryption: Encryption) -> Self {
        let door = door.into();
        Self {
            pool: door.pool.clone(),
            door,
            encryption,
        }
    }

    fn hash(&self, workspace_id: Uuid, number: &RegistryNumber) -> Vec<u8> {
        search_hash(&self.encryption, workspace_id, number)
    }
}

pub(super) fn search_hash(
    encryption: &Encryption,
    workspace_id: Uuid,
    number: &RegistryNumber,
) -> Vec<u8> {
    encryption.search_hash(&context(workspace_id), &number.search_key())
}

/// Of the property when encrypting, of the account when searching.
pub(super) fn context(id: Uuid) -> String {
    format!("properties.registry_number:{id}")
}

#[async_trait]
impl RegistryNumberRepository for PostgresRegistryNumberRepository {
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<RegistryNumber>, UseCaseError> {
        let stored: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT registry_number FROM properties.properties \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL AND transferred_at IS NULL",
        )
        .bind(workspace_id)
        .bind(property_id)
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        let decrypt = |number: Vec<u8>| self.encryption.decrypt(&context(property_id), &number);
        let number = stored.map(decrypt).transpose()?;
        Ok(number.map(RegistryNumber::restore))
    }

    async fn save(&self, actor: &Actor, update: RegistryNumberUpdate) -> Result<(), UseCaseError> {
        let record = update.after.record();
        let number = update.registry_number.as_ref();
        let encrypt = |number: &RegistryNumber| {
            self.encryption
                .encrypt(&context(record.id), number.as_str())
        };
        let mut tx = self.door.open(actor).await?;
        let writer = Writer::of(actor, update.before.record());
        lock_in_agency(&mut tx, &writer, record.id).await?;
        touch(&mut tx, update.before.record().version, record).await?;
        sqlx::query(
            "UPDATE properties.properties SET registry_number = $3, registry_number_hash = $4 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(number.map(encrypt).transpose()?)
        .bind(number.map(|number| self.hash(record.workspace_id, number)))
        .execute(&mut *tx)
        .await?;
        let (kind, sections) = (HistoryKind::Updated, [Section::RegistryNumber]);
        let author = Some(update.member_id);
        insert_event(&mut tx, kind, None, &sections, record, author).await?;
        tell_captor(&mut tx, &writer, record.id, &[Told::RegistryNumber]).await?;
        outbox::publish(&mut tx, &update.audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_matches(
        &self,
        seen: SeenBy,
        registry_number: &RegistryNumber,
        except_id: Option<Uuid>,
    ) -> Result<Vec<AddressMatch>, UseCaseError> {
        let sql = format!(
            "SELECT id, code_number, title, district FROM properties.properties p \
             WHERE workspace_id = $1 AND deleted_at IS NULL AND registry_number_hash = $2 \
             AND id IS DISTINCT FROM $3 AND {} ORDER BY updated_at DESC, id DESC LIMIT $4",
            seen_by("p", 5)
        );
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(seen.workspace_id)
            .bind(self.hash(seen.workspace_id, registry_number))
            .bind(except_id)
            .bind(MATCH_LIMIT);
        let rows: Vec<(Uuid, i32, String, String)> =
            bind_seen!(rows, seen).fetch_all(&self.pool).await?;
        let matches = rows
            .into_iter()
            .map(|(id, code_number, title, district)| AddressMatch {
                id,
                code: property_code(code_number),
                title,
                district,
            });
        Ok(matches.collect())
    }

    async fn record_reveal(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        outbox::publish(&mut conn, &audit).await
    }
}
