use async_trait::async_trait;
use customers::{
    ErasedProperties, Exported, ExportedAuthorization, ExportedProperty, ExportedPropertyDocument,
    ExportedPropertyPhoto, KeptPropertyFile, KeptPropertyPhotos, OwnedProperties, OwnedProperty,
    PropertiesPreview, PropertyAuthorizations,
};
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

    async fn is_named(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        properties::is_named(conn, workspace_id, contact_id).await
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

    async fn preview(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<PropertiesPreview, UseCaseError> {
        let files = properties::list_kept_files(conn, workspace_id, contact_id).await?;
        let photos = properties::count_kept_photos(conn, workspace_id, contact_id).await?;
        let given = properties::count_given(conn, workspace_id, contact_id).await?;
        let files = files.into_iter().map(|file| KeptPropertyFile {
            property_id: file.property_id,
            code: file.code,
            is_removed: file.is_removed,
            kind: file.kind,
            id: file.id,
            file_name: file.file_name,
        });
        let photos = photos.into_iter().map(|photos| KeptPropertyPhotos {
            property_id: photos.property_id,
            code: photos.code,
            is_removed: photos.is_removed,
            count: photos.count,
        });
        Ok(PropertiesPreview {
            kept_files: files.collect(),
            kept_photos: photos.collect(),
            kept_authorizations: given.kept.into_iter().map(authorizations).collect(),
            erased_authorizations: given.erased.into_iter().map(authorizations).collect(),
        })
    }

    async fn export_authorizations(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        contact_id: Uuid,
    ) -> Result<Vec<Exported<ExportedAuthorization>>, UseCaseError> {
        let given = properties::export_given(conn, workspace_id, contact_id).await?;
        let exported = given.into_iter().map(|given| Exported {
            is_removed: given.is_removed,
            item: ExportedAuthorization {
                property_code: given.property_code,
                purpose: given.purpose,
                given_to: given.given_to,
                is_exclusive: given.is_exclusive,
                exclusive_until: given.exclusive_until,
                starts_on: given.starts_on,
                ends_on: given.ends_on,
                ended_on: given.ended_on,
                fee_cents: given.fee_cents,
                fee_percentage: given.fee_percentage.map(|fee| fee.to_string()),
                file_sent_at: given.sent_at,
            },
        });
        Ok(exported.collect())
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
                photos: property
                    .photos
                    .into_iter()
                    .map(|photo| ExportedPropertyPhoto {
                        caption: photo.caption,
                        sent_at: photo.sent_at,
                    })
                    .collect(),
                documents: property
                    .documents
                    .into_iter()
                    .map(|document| ExportedPropertyDocument {
                        kind: document.kind,
                        sent_at: document.sent_at,
                    })
                    .collect(),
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
            authorization_ids: erased.authorization_ids,
            storage_keys: erased.storage_keys,
        })
    }
}

fn authorizations(given: properties::AuthorizationsGiven) -> PropertyAuthorizations {
    PropertyAuthorizations {
        property_id: given.property_id,
        code: given.code,
        is_removed: given.is_removed,
        ids: given.ids,
        signed_files: given.signed_files,
    }
}
