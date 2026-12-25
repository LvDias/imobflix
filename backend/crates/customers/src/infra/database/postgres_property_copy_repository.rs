use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::UseCaseError;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::owned_properties::{OwnedProperties, PropertyPackage};
use crate::application::repositories::traits::{
    PropertyCopyRepository, PropertyFile, PropertyFileCopy, PropertyToCopy,
};
use crate::enterprise::value_objects::original_term;

pub struct PostgresPropertyCopyRepository {
    pool: PgPool,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresPropertyCopyRepository {
    pub fn new(pool: PgPool, properties: Arc<dyn OwnedProperties>) -> Self {
        Self { pool, properties }
    }
}

/// Of the people in a property, the ones who go with the broker: they left in the same departure, and nobody
/// erased them, not even who left. Whose request ended without an answer does not go either, unless they are an owner
/// and no other one goes: that would erase the property. None: everyone who owned it was erased by who left.
pub(super) async fn who_goes(
    conn: &mut PgConnection,
    property: &PropertyToCopy,
    people: &[(Uuid, bool)],
) -> Result<Option<Vec<Uuid>>, UseCaseError> {
    let ids: Vec<Uuid> = people.iter().map(|(id, _)| *id).collect();
    let listed: Vec<(Uuid, bool, bool)> = sqlx::query_as(
        "SELECT l.contact_id, c.anonymized_at IS NOT NULL OR (k.erased_at IS NOT NULL AND coalesce('done' = ANY (asked.answers), false)), \
         k.erased_at IS NOT NULL AND coalesce('expired' = ANY (asked.answers), false) FROM customers.departure_contacts l \
         JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
         LEFT JOIN customers.departure_packages k ON k.departure_id = l.departure_id AND k.contact_id = l.contact_id \
         CROSS JOIN LATERAL (SELECT array_agg(r.answer) AS answers FROM customers.departure_requests r \
         WHERE r.workspace_id = l.workspace_id AND r.departure_id = l.departure_id AND r.contact_id = l.contact_id \
         AND r.kind = 'erasure' AND r.block IS NULL AND r.document_id IS NULL) AS asked \
         WHERE l.workspace_id = $1 AND l.departure_id = $2 AND l.contact_id = ANY ($3) AND l.left_at IS NOT NULL",
    )
    .bind(property.workspace_id)
    .bind(property.departure_id)
    .bind(ids)
    .fetch_all(conn)
    .await?;
    let is_owner = |id: &Uuid| people.contains(&(*id, true));
    let owners: Vec<_> = listed.iter().filter(|(id, ..)| is_owner(id)).collect();
    if !owners.is_empty() && owners.iter().all(|(_, is_erased, _)| *is_erased) {
        return Ok(None);
    }
    let has_owner_left = owners
        .iter()
        .any(|(_, is_erased, is_expired)| !is_erased && !is_expired);
    let going = listed.iter().filter(|(id, is_erased, is_expired)| {
        !is_erased && !(*is_expired && (has_owner_left || !is_owner(id)))
    });
    Ok(Some(going.map(|(id, ..)| *id).collect()))
}

#[async_trait]
impl PropertyCopyRepository for PostgresPropertyCopyRepository {
    async fn waiting(&self) -> Result<Vec<PropertyToCopy>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        self.properties.list_to_copy(&mut conn).await
    }

    async fn files(
        &self,
        property: &PropertyToCopy,
        now: OffsetDateTime,
    ) -> Result<Option<Vec<PropertyFile>>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let people = self.properties.people_to_copy(&mut conn, property).await?;
        let Some(going) = who_goes(&mut conn, property, &people).await? else {
            return Ok(None);
        };
        let decided_until = original_term::loss_decided_until(now);
        let files = self
            .properties
            .files_to_copy(&mut conn, property, &going, decided_until);
        files.await.map(Some)
    }

    fn has_room_for(&self, bytes: i64) -> Result<bool, UseCaseError> {
        self.properties.has_room_for(bytes)
    }

    async fn store(
        &self,
        property: &PropertyToCopy,
        files: &[PropertyFileCopy],
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let people = self.properties.people_to_copy(&mut tx, property).await?;
        let held: Vec<Uuid> = people.iter().map(|(id, _)| *id).collect();
        // An erasure holds its customer too: it comes before this, or finds the package written.
        sqlx::query(
            "SELECT FROM customers.contacts WHERE workspace_id = $1 AND id = ANY ($2) \
             ORDER BY id FOR NO KEY UPDATE",
        )
        .bind(property.workspace_id)
        .bind(&held)
        .execute(&mut *tx)
        .await?;
        let Some(going) = who_goes(&mut tx, property, &people).await? else {
            return Ok(false);
        };
        let package = PropertyPackage {
            property,
            held: &held,
            going: &going,
            files,
            decided_until: original_term::loss_decided_until(now),
            now,
        };
        let is_written = self.properties.store_package(&mut tx, package).await?;
        tx.commit().await?;
        Ok(is_written)
    }

    async fn keys_in_use(
        &self,
        departure_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let in_use = self
            .properties
            .package_keys_in_use(&mut conn, departure_id, keys);
        in_use.await
    }
}
