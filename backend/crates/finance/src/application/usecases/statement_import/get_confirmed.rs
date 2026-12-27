use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{StatementImportDesk, account_name};
use crate::application::entry_details::EntryDetails;
use crate::application::repositories::traits::ConfirmedImportRepository;
use crate::enterprise::entities::{ConfirmedImport, Entry, PreviousEntry, UndoObstacle};

pub struct GetConfirmedImportRequest {
    pub book_id: Uuid,
    pub id: Uuid,
}

pub struct EntryToUndo {
    pub details: EntryDetails,
    /// With the name of its account.
    pub previous: Option<(PreviousEntry, Option<String>)>,
    pub obstacle: Option<UndoObstacle>,
}

pub struct ConfirmedImportDetails {
    pub import: ConfirmedImport,
    pub account: String,
    /// Empty once it was undone.
    pub entries: Vec<EntryToUndo>,
}

pub struct GetConfirmedImportResponse {
    pub data: ConfirmedImportDetails,
}

pub struct GetConfirmedImportUseCase {
    desk: StatementImportDesk,
    imports: Arc<dyn ConfirmedImportRepository>,
}

impl GetConfirmedImportUseCase {
    pub fn new(desk: StatementImportDesk, imports: Arc<dyn ConfirmedImportRepository>) -> Self {
        Self { desk, imports }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetConfirmedImportRequest,
    ) -> Result<GetConfirmedImportResponse, UseCaseError> {
        let (workspace_id, book_id) = (actor.workspace_id(), request.book_id);
        self.desk.book_access.open(actor, book_id).await?;
        let (import, mut imported) = self
            .imports
            .find(workspace_id, book_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("statement import"))?;
        if import.undone_at.is_some() {
            imported.clear();
        }
        let entries: Vec<Entry> = imported.iter().map(|one| one.entry.clone()).collect();
        let hidden = self.desk.hidden_transfers(actor, book_id, &entries).await?;
        let catalog = self
            .desk
            .entry_repository
            .catalog(workspace_id, book_id)
            .await?;
        let entries = imported
            .into_iter()
            .map(|one| {
                let obstacle = one.obstacle();
                let previous = one
                    .previous
                    .map(|previous| {
                        let account = previous
                            .account_id
                            .map(|id| account_name(&catalog, id))
                            .transpose()?;
                        Ok::<_, UseCaseError>((previous, account))
                    })
                    .transpose()?;
                let transfer_id = one.entry.data().transfer_id;
                let has_hidden_side = transfer_id.is_some_and(|id| hidden.contains(&id));
                Ok(EntryToUndo {
                    details: EntryDetails::new(&catalog, one.entry, has_hidden_side)?,
                    previous,
                    obstacle,
                })
            })
            .collect::<Result<_, UseCaseError>>()?;
        Ok(GetConfirmedImportResponse {
            data: ConfirmedImportDetails {
                account: account_name(&catalog, import.account_id)?,
                import,
                entries,
            },
        })
    }
}
