use std::sync::Arc;

use shared_kernel::{
    Actor, AuditAction, AuditChanges, AuditEntry, OpenedFile, SignedInUser, Storage, UseCaseError,
    clock,
};
use time::OffsetDateTime;

use super::request::Confirmation;
use super::{gone, require_holder};
use crate::application::identity::{ConfirmedIdentity, IdentityCheck};
use crate::application::ports::AccountSheets;
use crate::application::repositories::traits::{AccountExportRepository, OwnDataRepository};
use crate::application::usecases::own_data::{held_until, on_hold};
use crate::enterprise::entities::AccountExport;

pub struct DownloadAccountExportUseCase {
    pub account_export_repository: Arc<dyn AccountExportRepository>,
    pub own_data_repository: Arc<dyn OwnDataRepository>,
    pub sheets: Arc<dyn AccountSheets>,
    pub storage: Arc<dyn Storage>,
    pub identity_check: IdentityCheck,
}

impl DownloadAccountExportUseCase {
    pub async fn handle(
        &self,
        actor: &Actor,
        signed_in: &SignedInUser,
        request: Confirmation,
    ) -> Result<OpenedFile, UseCaseError> {
        let exports = self.account_export_repository.as_ref();
        require_holder(actor, exports).await?;
        let now = clock::now();
        if let Some(until) =
            held_until(self.own_data_repository.as_ref(), actor.user_id(), now).await?
        {
            return Err(on_hold(until, now));
        }
        let export = exports
            .last(actor.workspace_id(), actor.user_id())
            .await?
            .filter(|export| export.is_open_to_download(now))
            .ok_or_else(gone)?;
        let (password, code) = (&request.current_password, Some(request.code.as_str()));
        let identity = self
            .identity_check
            .confirm(signed_in, password, code, &request.ip_subject, now)
            .await?;
        let opened = self.open(actor, &export, &identity, now).await;
        self.identity_check.finish(identity, opened, now).await
    }

    async fn open(
        &self,
        actor: &Actor,
        export: &AccountExport,
        identity: &ConfirmedIdentity,
        now: OffsetDateTime,
    ) -> Result<OpenedFile, UseCaseError> {
        let started_at = export.started_at.ok_or_else(gone)?;
        let account = export.workspace_id;
        if self.sheets.somebody_left_since(account, started_at).await? {
            let exports = self.account_export_repository.as_ref();
            exports.end(account, export.id, now).await?;
            return Err(UseCaseError::Refused(
                "Um cliente foi apagado, ou pediu para ser, depois que este arquivo foi feito. Peça outro."
                    .into(),
            ));
        }
        let file = self.storage.open(account, &export.storage_key()).await?;
        let file = file.ok_or_else(gone)?;
        let changes = AuditChanges::new();
        let audit = AuditEntry::new(
            actor,
            AuditAction::Revealed,
            "account_export",
            export.id,
            changes,
        )
        .into_event(account)?;
        self.account_export_repository
            .record_download(export, identity, &audit, now)
            .await?;
        Ok(file)
    }
}
