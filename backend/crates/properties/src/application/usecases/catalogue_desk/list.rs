use shared_kernel::{Actor, PageRequest, UseCaseError};

use super::{CatalogueDesk, DeskFilter, DeskRowView, OwnProperty, allow_look};
use crate::application::usecases::property::list::code_number;
use crate::enterprise::value_objects::text;

pub struct ListOffersUseCase {
    desk: CatalogueDesk,
}

impl ListOffersUseCase {
    pub fn new(desk: CatalogueDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        filter: DeskFilter,
        page: PageRequest,
    ) -> Result<(Vec<DeskRowView>, u64), UseCaseError> {
        allow_look(actor)?;
        let filter = DeskFilter {
            search: text::line("search", filter.search, text::TITLE)?,
            ..filter
        };
        let code = filter.search.as_deref().and_then(code_number);
        let repository = &self.desk.catalogue_desk_repository;
        let rows = repository.rows(actor.workspace_id(), &filter, code, page);
        let (rows, total) = rows.await?;
        Ok((self.desk.views(rows).await?, total))
    }
}

/// What the desk knows of the own account, for the requests of others: no texts nor photos.
pub struct FindOwnPropertiesUseCase {
    desk: CatalogueDesk,
}

impl FindOwnPropertiesUseCase {
    pub fn new(desk: CatalogueDesk) -> Self {
        Self { desk }
    }

    pub async fn of_codes(
        &self,
        actor: &Actor,
        code_numbers: &[i32],
    ) -> Result<Vec<OwnProperty>, UseCaseError> {
        allow_look(actor)?;
        let repository = &self.desk.catalogue_desk_repository;
        repository
            .of_codes(actor.workspace_id(), code_numbers)
            .await
    }

    /// How many offers wait for the captor after a restore.
    pub async fn count_waiting(&self, actor: &Actor) -> Result<u32, UseCaseError> {
        allow_look(actor)?;
        let repository = &self.desk.catalogue_desk_repository;
        repository.count_waiting(actor.workspace_id()).await
    }
}
