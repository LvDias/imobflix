use async_trait::async_trait;
use customers::{ErasedProperties, Exported, ExportedProperty, OwnedProperties, OwnedProperty};
use shared_kernel::{Encryption, UseCaseError};
use sqlx::PgConnection;
use time::OffsetDateTime;
use uuid::Uuid;

/// Also with `PROPERTIES_ENABLED` off: what was already stored is still exported and erased.
pub struct PropertiesOfCustomers {
    pub encryption: Encryption,
}

#[async_trait]
impl OwnedProperties for PropertiesOfCustomers {
    async fn owns_any(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        properties::owns_any(conn, workspace_id, contact_id).await
    }

    async fn list(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<OwnedProperty>, UseCaseError> {
        let owned = properties::list_owned(conn, workspace_id, contact_id).await?;
        let owned = owned.into_iter().map(|property| OwnedProperty {
            id: property.id,
            code: property.code,
            title: property.title,
            is_removed: property.is_removed,
            has_other_owners: property.has_other_owners,
        });
        Ok(owned.collect())
    }

    async fn export(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedProperty>>, UseCaseError> {
        let encryption = &self.encryption;
        let owned = properties::export_owned(conn, encryption, workspace_id, contact_id).await?;
        let exported = owned.into_iter().map(|property| Exported {
            is_removed: property.is_removed,
            item: ExportedProperty {
                code: property.code,
                linked_at: property.linked_at,
                title: property.title,
                status: property.status,
                purpose: property.purpose,
                category: property.category,
                state: property.state,
                city: property.city,
                district: property.district,
                zip_code: property.zip_code,
                street: property.street,
                number: property.street_number,
                complement: property.complement,
                block: property.block,
                unit: property.unit,
                condominium_name: property.condominium_name,
                reference_points: property.reference_points,
                registry_number: property.registry_number,
                sale_price_cents: property.sale_price_cents,
                rent_cents: property.rent_cents,
                condominium_fee_cents: property.condominium_fee_cents,
                property_tax_cents: property.property_tax_cents,
                property_tax_period: property.property_tax_period,
                description: property.description,
                private_notes: property.private_notes,
            },
        });
        Ok(exported.collect())
    }

    async fn move_owner(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        kept_and_removed: [Uuid; 2],
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        properties::move_owner(conn, workspace_id, kept_and_removed, now).await
    }

    async fn erase_owner(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<ErasedProperties, UseCaseError> {
        let erased = properties::erase_owner(conn, workspace_id, contact_id, now).await?;
        Ok(ErasedProperties {
            ids: erased.ids,
            storage_keys: erased.storage_keys,
        })
    }
}
