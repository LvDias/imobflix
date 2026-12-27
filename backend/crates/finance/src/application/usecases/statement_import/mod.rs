pub mod clean_up;
pub mod confirm;
pub mod get;
pub mod get_confirmed;
pub mod list_confirmed;
pub mod register;
#[cfg(test)]
mod scene;
pub mod undo;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::entry_details::EntryDetails;
use crate::application::repositories::traits::{
    EntryListRepository, EntryRepository, StatementImportRepository,
};
use crate::enterprise::entities::{
    BookCatalog, CheckedLine, Entry, PaidInvoice, RecordedMove, StatementImport,
};

pub struct StatementPreview {
    pub statement: StatementImport,
    pub account: String,
    pub checked: Vec<CheckedLine>,
    pub similar: HashMap<Uuid, EntryDetails>,
    pub invoices: Vec<PaidInvoice>,
    pub moves: Vec<RecordedMove>,
}

#[derive(Clone)]
pub struct StatementImportDesk {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    entry_list_repository: Arc<dyn EntryListRepository>,
    statement_import_repository: Arc<dyn StatementImportRepository>,
}

impl StatementImportDesk {
    pub fn new(
        book_access: BookAccess,
        entry_repository: Arc<dyn EntryRepository>,
        entry_list_repository: Arc<dyn EntryListRepository>,
        statement_import_repository: Arc<dyn StatementImportRepository>,
    ) -> Self {
        Self {
            book_access,
            entry_repository,
            entry_list_repository,
            statement_import_repository,
        }
    }

    async fn find(
        &self,
        actor: &Actor,
        book_id: Uuid,
        id: Uuid,
        now: OffsetDateTime,
    ) -> Result<StatementImport, UseCaseError> {
        self.statement_import_repository
            .find(actor.workspace_id(), book_id, actor.user_id(), id, now)
            .await?
            .ok_or(UseCaseError::NotFound("statement import"))
    }

    async fn hidden_transfers(
        &self,
        actor: &Actor,
        book_id: Uuid,
        entries: &[Entry],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let transfer_ids: Vec<Uuid> = entries
            .iter()
            .filter_map(|entry| entry.data().transfer_id)
            .collect();
        if transfer_ids.is_empty() {
            return Ok(Vec::new());
        }
        let visible_books = self.book_access.transfer_sides(actor, book_id).await?;
        self.entry_list_repository
            .transfers_with_hidden_side(actor.workspace_id(), &visible_books, &transfer_ids)
            .await
    }

    async fn preview(
        &self,
        actor: &Actor,
        statement: StatementImport,
    ) -> Result<StatementPreview, UseCaseError> {
        let (workspace_id, book_id) = (statement.workspace_id, statement.book_id);
        let history = self.statement_import_repository.history(&statement).await?;
        let checked = statement.checked(&history);
        let similar: HashSet<Uuid> = checked.iter().filter_map(|line| line.similar).collect();
        let entries: Vec<_> = history
            .entries
            .into_iter()
            .filter(|entry| similar.contains(&entry.id()))
            .collect();
        let hidden = self.hidden_transfers(actor, book_id, &entries).await?;
        let catalog = self.entry_repository.catalog(workspace_id, book_id).await?;
        let account = account_name(&catalog, statement.account_id)?;
        let similar = entries
            .into_iter()
            .map(|entry| {
                let transfer_id = entry.data().transfer_id;
                let has_hidden_side = transfer_id.is_some_and(|id| hidden.contains(&id));
                let id = entry.id();
                Ok((id, EntryDetails::new(&catalog, entry, has_hidden_side)?))
            })
            .collect::<Result<_, UseCaseError>>()?;
        Ok(StatementPreview {
            statement,
            account,
            checked,
            similar,
            invoices: history.invoices,
            moves: history.moves,
        })
    }
}

fn account_name(catalog: &BookCatalog, id: Uuid) -> Result<String, UseCaseError> {
    catalog
        .account(id)
        .map(|account| account.data().name.clone())
        .ok_or_else(|| UseCaseError::Internal("statement account without a record".into()))
}
