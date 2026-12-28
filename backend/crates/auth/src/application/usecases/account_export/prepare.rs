use std::sync::Arc;

use shared_kernel::{Storage, UseCaseError, clock};
use time::OffsetDateTime;
use tokio::time::timeout;

use super::LIFETIME;
use super::file::{self, BuiltFile};
use crate::application::ports::AccountSheets;
use crate::application::repositories::traits::{AccountExportRepository, BuiltExport};
use crate::enterprise::entities::AccountExport;

const MOST_BYTES: usize = 32 * 1024 * 1024;
const BUILD_WITHIN: std::time::Duration = std::time::Duration::from_secs(15 * 60);

pub struct PrepareAccountExportUseCase {
    pub account_export_repository: Arc<dyn AccountExportRepository>,
    pub sheets: Arc<dyn AccountSheets>,
    pub storage: Arc<dyn Storage>,
    /// Off, it only takes away what was left.
    pub is_enabled: bool,
}

impl PrepareAccountExportUseCase {
    /// Removes one file that must go and prepares one that waits. False when there was neither.
    pub async fn handle(&self, now: OffsetDateTime) -> Result<bool, UseCaseError> {
        if let Err(error) = self.end_with_somebody_erased(now).await {
            tracing::error!(%error, "the ready files of the accounts were not looked at, will retry");
        }
        // A file that does not go never keeps the others waiting.
        let removed = self.remove_next(now).await.unwrap_or_else(|error| {
            tracing::error!(%error, "a file of an account was not erased, will retry");
            false
        });
        if !self.is_enabled {
            return Ok(removed);
        }
        let Some(export) = self.account_export_repository.claim(now).await? else {
            return Ok(removed);
        };
        let built = match timeout(BUILD_WITHIN, self.build(&export, now)).await {
            Ok(Ok(built)) => built,
            failed => {
                let cause = match failed {
                    Ok(Err(error)) => error.to_string(),
                    _ => "it took too long".to_string(),
                };
                tracing::error!(id = %export.id, cause, "the file of an account was not prepared");
                self.delete(&export).await?;
                BuiltExport::Failed
            }
        };
        self.account_export_repository
            .finish(&export, built)
            .await?;
        Ok(true)
    }

    async fn build(
        &self,
        export: &AccountExport,
        now: OffsetDateTime,
    ) -> Result<BuiltExport, UseCaseError> {
        let (sheets, account) = (self.sheets.as_ref(), export.workspace_id);
        let file = file::build(sheets, account, MOST_BYTES, now).await?;
        let Some(BuiltFile { bytes, left_out }) = file else {
            tracing::warn!(id = %export.id, "the file of an account is too large");
            return Ok(BuiltExport::TooLarge);
        };
        let key = export.storage_key();
        self.storage
            .put(account, &key, bytes, "application/zip")
            .await?;
        Ok(BuiltExport::Ready {
            expires_at: clock::now() + LIFETIME,
            left_out,
        })
    }

    /// Nobody may come for the file, and it would keep who was erased until its term.
    async fn end_with_somebody_erased(&self, now: OffsetDateTime) -> Result<(), UseCaseError> {
        let exports = self.account_export_repository.as_ref();
        for export in exports.ready(now).await? {
            let Some(started_at) = export.started_at else {
                continue;
            };
            let account = export.workspace_id;
            if self.sheets.somebody_left_since(account, started_at).await? {
                exports.end(account, export.id, now).await?;
            }
        }
        Ok(())
    }

    async fn remove_next(&self, now: OffsetDateTime) -> Result<bool, UseCaseError> {
        let exports = self.account_export_repository.as_ref();
        let Some(export) = exports.next_to_remove(now, self.is_enabled).await? else {
            return Ok(false);
        };
        self.delete(&export).await?;
        exports.removed(export.workspace_id, export.id).await?;
        Ok(true)
    }

    async fn delete(&self, export: &AccountExport) -> Result<(), UseCaseError> {
        self.storage
            .delete(export.workspace_id, &export.storage_key())
            .await
    }
}
