use async_trait::async_trait;
use customers::{
    FilesOfProperty, LostPropertyFileRepository, LostReason, PropertyLoss, StoredPropertyFile,
};
use shared_kernel::UseCaseError;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

/// Only for the command of the operation.
pub struct LostFilesOfProperties(pub PgPool);

fn found(seen: properties::FilesOfProperty) -> FilesOfProperty {
    let files = seen.files.into_iter().map(|file| StoredPropertyFile {
        kind: file.kind,
        file_id: file.file_id,
        width: file.width,
        outside: file.outside,
        original: file.original,
    });
    let losses = seen.losses.into_iter().map(|loss| PropertyLoss {
        id: loss.id,
        file_id: loss.file_id,
        decided_at: loss.decided_at,
    });
    FilesOfProperty {
        workspace_id: seen.workspace_id,
        departure_id: seen.departure_id,
        property_id: seen.property_id,
        files: files.collect(),
        losses: losses.collect(),
    }
}

fn loss_there(loss: &PropertyLoss) -> properties::PropertyLoss {
    properties::PropertyLoss {
        id: loss.id,
        file_id: loss.file_id,
        decided_at: loss.decided_at,
    }
}

fn there(seen: &FilesOfProperty) -> properties::FilesOfProperty {
    let files = seen.files.iter().cloned();
    let files = files.map(|file| properties::StoredPropertyFile {
        kind: file.kind,
        file_id: file.file_id,
        width: file.width,
        outside: file.outside,
        original: file.original,
    });
    properties::FilesOfProperty {
        workspace_id: seen.workspace_id,
        departure_id: seen.departure_id,
        property_id: seen.property_id,
        files: files.collect(),
        losses: seen.losses.iter().map(loss_there).collect(),
    }
}

#[async_trait]
impl LostPropertyFileRepository for LostFilesOfProperties {
    async fn read(
        &self,
        departure_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<FilesOfProperty>, UseCaseError> {
        let mut conn = self.0.acquire().await?;
        let seen = properties::files_of_property(&mut conn, departure_id, property_id).await?;
        Ok(seen.map(found))
    }

    async fn accept(
        &self,
        seen: &FilesOfProperty,
        losses: &[PropertyLoss],
        reason: LostReason,
        decided_by: &str,
    ) -> Result<bool, UseCaseError> {
        let losses: Vec<_> = losses.iter().map(loss_there).collect();
        let mut tx = self.0.begin().await?;
        let accepted =
            properties::accept_losses(&mut tx, &there(seen), &losses, reason.as_str(), decided_by)
                .await?;
        tx.commit().await?;
        Ok(accepted)
    }

    async fn undo(&self, loss_id: Uuid, now: OffsetDateTime) -> Result<bool, UseCaseError> {
        let mut conn = self.0.acquire().await?;
        properties::undo_loss(&mut conn, loss_id, now).await
    }
}
