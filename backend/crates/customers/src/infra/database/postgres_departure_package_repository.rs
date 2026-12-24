use async_trait::async_trait;
use shared_kernel::{Encryption, UseCaseError};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::departure_package;
use crate::application::repositories::traits::{
    Departed, DepartedFile, DeparturePackageRepository, FileCopy,
};

pub struct PostgresDeparturePackageRepository {
    pool: PgPool,
    encryption: Encryption,
}

impl PostgresDeparturePackageRepository {
    pub fn new(pool: PgPool, encryption: Encryption) -> Self {
        Self { pool, encryption }
    }
}

#[async_trait]
impl DeparturePackageRepository for PostgresDeparturePackageRepository {
    async fn waiting(&self) -> Result<Vec<Departed>, UseCaseError> {
        let rows: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT l.workspace_id, l.departure_id, l.contact_id FROM customers.departure_contacts l \
             JOIN customers.contacts c ON c.workspace_id = l.workspace_id AND c.id = l.contact_id \
             WHERE l.left_at IS NOT NULL AND c.anonymized_at IS NULL \
             AND NOT EXISTS (SELECT FROM customers.departure_packages p \
             WHERE p.departure_id = l.departure_id AND p.contact_id = l.contact_id) \
             ORDER BY l.left_at, l.departure_id, l.contact_id",
        )
        .fetch_all(&self.pool)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(|(workspace_id, departure_id, contact_id)| Departed {
                workspace_id,
                departure_id,
                contact_id,
            })
            .collect())
    }

    async fn files(&self, departed: Departed) -> Result<Vec<DepartedFile>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let files = departure_package::files_of(&mut tx, departed).await?;
        tx.commit().await?;
        Ok(files
            .into_iter()
            .map(|file| DepartedFile {
                document_id: file.id,
                storage_key: file.storage_key,
                content_type: file.content_type,
            })
            .collect())
    }

    async fn store(
        &self,
        departed: Departed,
        copies: &[FileCopy],
        now: OffsetDateTime,
    ) -> Result<bool, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let is_written =
            departure_package::insert(&mut tx, &self.encryption, departed, copies, now).await?;
        tx.commit().await?;
        Ok(is_written)
    }

    async fn departure_ids(&self) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(
            sqlx::query_scalar("SELECT id FROM customers.departures ORDER BY id")
                .fetch_all(&self.pool)
                .await?,
        )
    }

    async fn keys_in_use(
        &self,
        departure_id: Uuid,
        keys: &[String],
    ) -> Result<Vec<String>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT f.storage_key FROM customers.departure_package_files f \
             JOIN customers.departure_packages p ON p.id = f.package_id \
             WHERE p.departure_id = $1 AND f.storage_key = ANY ($2)",
        )
        .bind(departure_id)
        .bind(keys)
        .fetch_all(&self.pool)
        .await?)
    }
}
