use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{StatementImportDesk, account_name};
use crate::application::audit::{self, AuditField, FinanceEntity};
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::{ConfirmedImportRepository, ImportUndoing};
use crate::enterprise::entities::{BookCatalog, ConfirmedImport};

pub struct UndoStatementImportRequest {
    pub book_id: Uuid,
    pub id: Uuid,
}

pub struct UndoStatementImportResponse {
    pub data: ConfirmedImport,
    pub account: String,
}

pub struct UndoStatementImportUseCase {
    desk: StatementImportDesk,
    imports: Arc<dyn ConfirmedImportRepository>,
}

impl UndoStatementImportUseCase {
    pub fn new(desk: StatementImportDesk, imports: Arc<dyn ConfirmedImportRepository>) -> Self {
        Self { desk, imports }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoStatementImportRequest,
    ) -> Result<UndoStatementImportResponse, UseCaseError> {
        actor.require_change()?;
        let (workspace_id, book_id) = (actor.workspace_id(), request.book_id);
        self.desk.book_access.open(actor, book_id).await?;
        let catalog = self
            .desk
            .entry_repository
            .catalog(workspace_id, book_id)
            .await?;
        let undone = self.undo(actor, &catalog, request.id).await;
        let (import, _) = self
            .imports
            .find(workspace_id, book_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("statement import"))?;
        // Somebody else, or the first of two taps, may have undone it meanwhile.
        if import.undone_at.is_none() {
            undone?;
        }
        Ok(UndoStatementImportResponse {
            account: account_name(&catalog, import.account_id)?,
            data: import,
        })
    }

    async fn undo(
        &self,
        actor: &Actor,
        catalog: &BookCatalog,
        id: Uuid,
    ) -> Result<(), UseCaseError> {
        let (import, entries) = self
            .imports
            .find(catalog.workspace_id, catalog.book_id, id)
            .await?
            .ok_or(UseCaseError::NotFound("statement import"))?;
        if import.undone_at.is_some() {
            return Ok(());
        }
        if entries.iter().any(|one| one.obstacle().is_some()) {
            return Err(UseCaseError::Refused(
                "Nada foi desfeito: há lançamentos desta importação que mudaram depois dela."
                    .into(),
            ));
        }
        let mut batch = EntryBatch::new(actor);
        // The order in which the batch keeps them: of thousands, none has to move.
        let mut by_id: Vec<_> = entries.iter().collect();
        by_id.sort_by_key(|one| one.entry.id());
        for one in by_id {
            batch = batch.update(one.entry.clone(), one.undone(catalog)?);
        }
        let event = audit::updated(
            actor,
            FinanceEntity::StatementImport,
            import.id,
            vec![AuditField::shown("undone", false)],
            vec![AuditField::shown("undone", true)],
        )?;
        self.imports
            .undo(&ImportUndoing {
                import: &import,
                entries: &entries,
                batch: &batch,
                event: &event,
            })
            .await
    }
}
