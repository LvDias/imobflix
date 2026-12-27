use std::sync::Arc;

use shared_kernel::{Actor, PageMeta, PageRequest, UseCaseError};
use uuid::Uuid;

use super::{StatementImportDesk, account_name};
use crate::application::repositories::traits::ConfirmedImportRepository;
use crate::enterprise::entities::ConfirmedImport;

pub struct ListConfirmedImportsRequest {
    pub book_id: Uuid,
    pub page: PageRequest,
}

pub struct ListConfirmedImportsResponse {
    /// Each one with the name of its account.
    pub data: Vec<(ConfirmedImport, String)>,
    pub meta: PageMeta,
}

pub struct ListConfirmedImportsUseCase {
    desk: StatementImportDesk,
    imports: Arc<dyn ConfirmedImportRepository>,
}

impl ListConfirmedImportsUseCase {
    pub fn new(desk: StatementImportDesk, imports: Arc<dyn ConfirmedImportRepository>) -> Self {
        Self { desk, imports }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListConfirmedImportsRequest,
    ) -> Result<ListConfirmedImportsResponse, UseCaseError> {
        let (workspace_id, book_id) = (actor.workspace_id(), request.book_id);
        self.desk.book_access.open(actor, book_id).await?;
        let catalog = self
            .desk
            .entry_repository
            .catalog(workspace_id, book_id)
            .await?;
        let (imports, total) = self
            .imports
            .list(workspace_id, book_id, request.page)
            .await?;
        Ok(ListConfirmedImportsResponse {
            data: imports
                .into_iter()
                .map(|import| {
                    let account = account_name(&catalog, import.account_id)?;
                    Ok((import, account))
                })
                .collect::<Result<_, UseCaseError>>()?,
            meta: request.page.meta(total),
        })
    }
}
