use async_trait::async_trait;
use shared_kernel::{Encryption, UseCaseError};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::departure_package::arrival;
use super::departure_requests::waits_to_be_erased;
use crate::application::repositories::traits::{
    ArrivalRepository, ArrivedFile, Arriving, Departed, PackedFile,
};

pub struct PostgresArrivalRepository {
    pool: PgPool,
    encryption: Encryption,
}

impl PostgresArrivalRepository {
    pub fn new(pool: PgPool, encryption: Encryption) -> Self {
        Self { pool, encryption }
    }
}

#[async_trait]
impl ArrivalRepository for PostgresArrivalRepository {
    async fn waiting(&self) -> Result<Vec<Arriving>, UseCaseError> {
        let rows: Vec<(Uuid, Uuid, Uuid, Uuid, Uuid)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT p.id, p.workspace_id, p.departure_id, p.contact_id, d.user_id \
             FROM customers.departure_packages p JOIN customers.departures d ON d.id = p.departure_id \
             WHERE p.content IS NOT NULL AND NOT {} ORDER BY p.checked_at, p.id",
            waits_to_be_erased("p")
        )))
        .fetch_all(&self.pool)
        .await?;
        let rows = rows.into_iter();
        Ok(rows
            .map(
                |(package_id, workspace_id, departure_id, contact_id, user_id)| Arriving {
                    package_id,
                    departed: Departed {
                        workspace_id,
                        departure_id,
                        contact_id,
                    },
                    user_id,
                },
            )
            .collect())
    }

    async fn files(
        &self,
        arriving: Arriving,
        now: OffsetDateTime,
    ) -> Result<Vec<PackedFile>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        arrival::files_of(&mut conn, &self.encryption, arriving.package_id, now).await
    }

    async fn arrive(
        &self,
        arriving: Arriving,
        workspace_id: Uuid,
        files: &[ArrivedFile],
        now: OffsetDateTime,
    ) -> Result<Vec<String>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let unused = arrival::insert(
            &mut tx,
            &self.encryption,
            arriving,
            workspace_id,
            files,
            now,
        )
        .await?;
        tx.commit().await?;
        Ok(unused)
    }
}
