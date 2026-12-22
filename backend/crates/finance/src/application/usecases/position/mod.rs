pub mod register;
pub mod remove;
pub mod update;

use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::position_data::PositionData;
use crate::application::repositories::traits::{EntryRepository, PositionRepository};
use crate::enterprise::entities::BookRecord;

pub struct PositionDetails<D> {
    pub record: BookRecord<D>,
    pub card: Option<String>,
}

pub struct PositionDesk<D> {
    pub book_access: BookAccess,
    pub entry_repository: Arc<dyn EntryRepository>,
    pub position_repository: Arc<dyn PositionRepository<D>>,
}

impl<D> Clone for PositionDesk<D> {
    fn clone(&self) -> Self {
        Self {
            book_access: self.book_access.clone(),
            entry_repository: self.entry_repository.clone(),
            position_repository: self.position_repository.clone(),
        }
    }
}

impl<D: PositionData> PositionDesk<D> {
    pub async fn list(
        &self,
        actor: &Actor,
        book_id: Uuid,
    ) -> Result<Vec<BookRecord<D>>, UseCaseError> {
        self.book_access.open(actor, book_id).await?;
        self.position_repository
            .list(actor.workspace_id(), book_id)
            .await
    }

    pub async fn find(
        &self,
        actor: &Actor,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<BookRecord<D>, UseCaseError> {
        self.book_access.open(actor, book_id).await?;
        self.position_repository
            .find(actor.workspace_id(), book_id, id)
            .await?
            .ok_or(UseCaseError::NotFound(D::ENTITY.as_str()))
    }

    pub async fn details(
        &self,
        actor: &Actor,
        book_id: Uuid,
        records: Vec<BookRecord<D>>,
    ) -> Result<Vec<PositionDetails<D>>, UseCaseError> {
        if records
            .iter()
            .all(|record| record.data().card_id().is_none())
        {
            let without_card = |record| PositionDetails { record, card: None };
            return Ok(records.into_iter().map(without_card).collect());
        }
        let catalog = self
            .entry_repository
            .catalog(actor.workspace_id(), book_id)
            .await?;
        Ok(records
            .into_iter()
            .map(|record| {
                let card = record.data().card_id().and_then(|id| catalog.card(id));
                PositionDetails {
                    card: card.map(|card| card.data().name.clone()),
                    record,
                }
            })
            .collect())
    }

    async fn details_of(
        &self,
        actor: &Actor,
        record: BookRecord<D>,
    ) -> Result<PositionDetails<D>, UseCaseError> {
        self.details(actor, record.book_id(), vec![record])
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound(D::ENTITY.as_str()))
    }

    async fn check_card(
        &self,
        actor: &Actor,
        book_id: Uuid,
        data: &D,
        kept: Option<Uuid>,
    ) -> Result<(), UseCaseError> {
        let Some(id) = data.card_id().filter(|id| kept != Some(*id)) else {
            return Ok(());
        };
        let catalog = self
            .entry_repository
            .catalog(actor.workspace_id(), book_id)
            .await?;
        catalog
            .card(id)
            .filter(|card| !card.is_removed())
            .map(|_| ())
            .ok_or_else(|| UseCaseError::validation("card", "Escolha um cartão deste livro."))
    }
}

pub fn ensure_version<D: PositionData>(
    record: &BookRecord<D>,
    expected_version: i32,
) -> Result<(), UseCaseError> {
    if record.version() == expected_version {
        Ok(())
    } else {
        Err(UseCaseError::Conflict(D::ENTITY.as_str().into()))
    }
}

#[cfg(test)]
pub mod scene;
#[cfg(test)]
mod tests;
