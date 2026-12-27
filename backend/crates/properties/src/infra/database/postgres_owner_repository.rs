use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use super::catalogue_epoch::{self, Cause};
use super::owner_lock::{OwnerLock, has_all, refuse_brought_by_another};
use super::postgres_property_repository::{insert_event, touch};
use super::postgres_rental_repository::has_landlord_in_force;
use super::property_row::{PropertyRow, columns};
use super::seen_by::{bind_seen, seen as seen_by};
use super::write_door::{WriteDoor, lock_in_agency};
use crate::application::repositories::traits::{OwnerRepository, OwnersUpdate, StoredProperty};
use crate::application::scope::SeenBy;
use crate::application::usecases::property::require_documents;
use crate::enterprise::value_objects::{HistoryKind, Section};

pub struct PostgresOwnerRepository {
    pool: PgPool,
    door: WriteDoor,
    owner_lock: Arc<dyn OwnerLock>,
    referrals_enabled: bool,
}

impl PostgresOwnerRepository {
    pub fn new(
        door: impl Into<WriteDoor>,
        owner_lock: Arc<dyn OwnerLock>,
        referrals_enabled: bool,
    ) -> Self {
        let door = door.into();
        Self {
            pool: door.pool.clone(),
            door,
            owner_lock,
            referrals_enabled,
        }
    }
}

const GONE: &str = "Este cliente não está mais cadastrado.";
const OF_ANOTHER: &str =
    "Este cliente é da imobiliária. Um imóvel seu só aceita proprietário que você trouxe.";

const REFERRED_IT: &str = "Este cliente é quem indicou o imóvel. Remova a indicação antes.";

/// The caller holds the property. Who enters is seen by the actor, so this says nothing of somebody hidden.
async fn is_referrer(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
    contact_ids: &[Uuid],
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.referrals \
         WHERE workspace_id = $1 AND property_id = $2 AND referrer_id = ANY ($3))",
    )
    .bind(workspace_id)
    .bind(property_id)
    .bind(contact_ids)
    .fetch_one(conn)
    .await?)
}

/// With the referrals off no screen removes it, and nobody refers what is theirs. The caller holds the property.
async fn erase_referral_by(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
    contact_ids: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "DELETE FROM properties.referrals \
         WHERE workspace_id = $1 AND property_id = $2 AND referrer_id = ANY ($3)",
    )
    .bind(workspace_id)
    .bind(property_id)
    .bind(contact_ids)
    .execute(conn)
    .await?;
    Ok(())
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
        let (writer, entering) = (update.writer, &update.entering);
        let mut tx = self.door.open(writer.actor).await?;
        let held = self.owner_lock.hold(&mut tx, writer.actor, entering);
        let held = held.await?;
        if !has_all(&held, &change.added) {
            return Err(UseCaseError::validation("contact_ids", GONE));
        }
        lock_in_agency(&mut tx, writer, record.id).await?;
        refuse_brought_by_another(writer, &held, ("contact_ids", &change.added), OF_ANOTHER)?;
        touch(&mut tx, update.before.record().version, record).await?;
        if !self.referrals_enabled {
            erase_referral_by(&mut tx, record.workspace_id, record.id, &change.added).await?;
        } else if is_referrer(&mut tx, record.workspace_id, record.id, &change.added).await? {
            return Err(UseCaseError::validation("contact_ids", REFERRED_IT));
        }
        if has_landlord_in_force(&mut tx, record.workspace_id, record.id, &change.removed).await? {
            // Whoever does not read the contract does not learn who is in it.
            let message = match require_documents(writer.actor) {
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
        let cause = Cause::AuthorizationOrOwner;
        catalogue_epoch::raise(&mut tx, record.workspace_id, &[record.id], cause).await?;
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
