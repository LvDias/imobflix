use async_trait::async_trait;
use customers::{PropertyDirectory, PropertyLock, PropertyUse, RegisteredProperty};
use properties::BuildingUse;
use shared_kernel::{Actor, UseCaseError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub struct PropertiesOfDeals {
    pub pool: PgPool,
    pub is_enabled: bool,
}

#[async_trait]
impl PropertyDirectory for PropertiesOfDeals {
    async fn find(
        &self,
        actor: &Actor,
        id: Uuid,
    ) -> Result<Option<RegisteredProperty>, UseCaseError> {
        if !self.is_enabled {
            return Ok(None);
        }
        let found = properties::deal_copy(&self.pool, actor.workspace_id(), id).await?;
        Ok(found.map(|property| RegisteredProperty {
            id: property.id,
            version: property.version,
            code: property.code,
            is_removed: property.is_removed,
            is_anonymized: property.is_anonymized,
            is_for_sale: property.is_for_sale,
            title: property.title,
            property_use: property
                .building_use
                .map(|building_use| match building_use {
                    BuildingUse::Residential => PropertyUse::Residential,
                    BuildingUse::Commercial => PropertyUse::Commercial,
                }),
            property_type: property.category.into(),
            sale_price_cents: property.sale_price_cents,
            owner_ids: property.owner_ids,
        }))
    }
}

#[async_trait]
impl PropertyLock for PropertiesOfDeals {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
        version: i64,
    ) -> Result<(), UseCaseError> {
        properties::hold_property(conn, workspace_id, id, version).await
    }

    /// Also with `PROPERTIES_ENABLED` off, as what was stored still belongs to someone.
    async fn owners(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        properties::property_owners(conn, workspace_id, id).await
    }

    async fn hold_owners(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError> {
        properties::hold_property_owners(conn, workspace_id, id).await
    }
}
