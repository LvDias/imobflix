use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Actor, PageRequest, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use super::postgres_property_repository::{insert_event, touch};
use super::postgres_rental_repository::has_landlord_in_force;
use super::property_row::{PropertyRow, columns};
use super::seen_by::{bind_seen, seen as seen_by};
use crate::application::repositories::traits::{OwnerRepository, OwnersUpdate, StoredProperty};
use crate::application::scope::SeenBy;
use crate::application::usecases::property::require_documents;
use crate::enterprise::value_objects::{HistoryKind, Section};

/// Until the transaction ends, none of these customers can be removed, merged or anonymized
/// (ADR 0004). `NotFound` when one already was, or is of another account.
#[async_trait]
pub trait OwnerLock: Send + Sync {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<(), UseCaseError>;

    /// The same, for who enters a rental: refused while somebody asked to erase their data, unless the
    /// actor may decide it.
    async fn hold_for_rental(
        &self,
        conn: &mut PgConnection,
        actor: &Actor,
        ids: &[Uuid],
    ) -> Result<(), UseCaseError>;
}

pub struct PostgresOwnerRepository {
    pool: PgPool,
    owner_lock: Arc<dyn OwnerLock>,
}

impl PostgresOwnerRepository {
    pub fn new(pool: PgPool, owner_lock: Arc<dyn OwnerLock>) -> Self {
        Self { pool, owner_lock }
    }
}

fn gone(error: UseCaseError) -> UseCaseError {
    match error {
        UseCaseError::NotFound(_) => {
            UseCaseError::validation("contact_ids", "Este cliente não está mais cadastrado.")
        }
        error => error,
    }
}

fn owned() -> String {
    format!(
        "FROM properties.properties p WHERE p.workspace_id = $1 AND p.deleted_at IS NULL \
         AND EXISTS (SELECT 1 FROM properties.owners o WHERE o.workspace_id = p.workspace_id \
         AND o.property_id = p.id AND o.contact_id = $2) AND {}",
        seen_by("p", 3)
    )
}

#[async_trait]
impl OwnerRepository for PostgresOwnerRepository {
    async fn list_ids(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT contact_id FROM properties.owners WHERE workspace_id = $1 AND property_id = $2",
        )
        .bind(workspace_id)
        .bind(property_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn save(&self, update: OwnersUpdate<'_>) -> Result<(), UseCaseError> {
        let (record, change) = (update.after.record(), &update.change);
        let mut tx = self.pool.begin().await?;
        let held = self.owner_lock.hold(&mut tx, update.actor, &change.added);
        held.await.map_err(gone)?;
        touch(&mut tx, update.before.record().version, record).await?;
        if has_landlord_in_force(&mut tx, record.workspace_id, record.id, &change.removed).await? {
            // Whoever does not read the contract does not learn who is in it.
            let message = match require_documents(update.actor) {
                Ok(()) => {
                    "Este proprietário está na locação em vigor deste imóvel. Corrija ou encerre a locação antes."
                }
                Err(_) => "Este proprietário não pode sair agora.",
            };
            return Err(UseCaseError::Refused(message.into()));
        }
        sqlx::query(
            "DELETE FROM properties.owners \
             WHERE workspace_id = $1 AND property_id = $2 AND contact_id = ANY ($3)",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(&change.removed)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO properties.owners \
             (workspace_id, property_id, contact_id, linked_by_member_id, linked_at) \
             SELECT $1, $2, contact_id, $4, now() FROM unnest($3::uuid[]) AS contact_id",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(&change.added)
        .bind(update.member_id)
        .execute(&mut *tx)
        .await?;
        let (kind, sections) = (HistoryKind::Updated, [Section::Owners]);
        let author = Some(update.member_id);
        insert_event(&mut tx, kind, None, &sections, record, author).await?;
        outbox::publish(&mut tx, &update.audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_properties(
        &self,
        seen: SeenBy,
        contact_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<StoredProperty>, u64), UseCaseError> {
        let owned = owned();
        let total = sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) {owned}")))
            .bind(seen.workspace_id)
            .bind(contact_id);
        let total: i64 = bind_seen!(total, seen).fetch_one(&self.pool).await?;
        let rows = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT {} {owned} ORDER BY p.updated_at DESC, p.id DESC LIMIT $5 OFFSET $6",
            columns()
        )))
        .bind(seen.workspace_id)
        .bind(contact_id);
        let rows: Vec<PropertyRow> = bind_seen!(rows, seen)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let properties = rows.into_iter().map(TryInto::try_into);
        Ok((properties.collect::<Result<_, _>>()?, total.unsigned_abs()))
    }
}
