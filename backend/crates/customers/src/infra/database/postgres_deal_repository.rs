use async_trait::async_trait;
use shared_kernel::{Encryption, OutboxEvent, UseCaseError, clock, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::repositories::traits::{DealRepository, NewCard};
use crate::enterprise::entities::Deal;
use crate::enterprise::value_objects::Placement;
use crate::infra::database::deals::{self, DealUpdate};
use crate::infra::database::{contacts, leads, places};

pub struct PostgresDealRepository {
    pool: PgPool,
    encryption: Encryption,
}

impl PostgresDealRepository {
    pub fn new(pool: PgPool, encryption: Encryption) -> Self {
        Self { pool, encryption }
    }
}

fn contact_gone(field: &'static str) -> impl Fn(UseCaseError) -> UseCaseError {
    move |error| match error {
        UseCaseError::NotFound("contact") => {
            UseCaseError::validation(field, "Este cliente não está mais cadastrado.")
        }
        error => error,
    }
}

#[async_trait]
impl DealRepository for PostgresDealRepository {
    async fn find_by_id(&self, workspace_id: Uuid, id: Uuid) -> Result<Option<Deal>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        deals::find(&mut conn, workspace_id, id).await
    }

    async fn insert(
        &self,
        card: &NewCard,
        author_id: Uuid,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError> {
        let NewCard {
            contact,
            deal,
            lead,
        } = card;
        let workspace_id = deal.workspace_id();
        let mut tx = self.pool.begin().await?;
        if let Some(contact) = contact {
            contacts::insert(&mut tx, &self.encryption, contact).await?;
        }
        contacts::hold(&mut tx, workspace_id, &[lead.data().contact_id])
            .await
            .map_err(contact_gone("contact_id"))?;
        let stage_id = deal.data().stage_id;
        let position =
            places::choose(&mut tx, workspace_id, stage_id, deal.id(), Placement::First).await?;
        deals::insert(&mut tx, &deal.at(position), Some(author_id), clock::now()).await?;
        leads::insert(&mut tx, lead).await?;
        for event in events {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        before: &Deal,
        after: &Deal,
        author_id: Uuid,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let change = DealUpdate {
            before,
            after,
            outcome: None,
        };
        let mut tx = self.pool.begin().await?;
        deals::update(&mut tx, change, Some(author_id), clock::now())
            .await
            .map_err(contact_gone("parties"))?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn place(
        &self,
        before: &Deal,
        after: &Deal,
        placement: Placement,
        author_id: Uuid,
        event: Option<&OutboxEvent>,
    ) -> Result<(), UseCaseError> {
        let (workspace_id, stage_id) = (after.workspace_id(), after.data().stage_id);
        let mut tx = self.pool.begin().await?;
        let position =
            places::choose(&mut tx, workspace_id, stage_id, after.id(), placement).await?;
        let current = deals::find(&mut tx, workspace_id, before.id())
            .await?
            .ok_or_else(|| UseCaseError::Conflict("deal".into()))?;
        let change = DealUpdate {
            before: &before.at(current.data().position),
            after: &after.at(position),
            outcome: None,
        };
        deals::update(&mut tx, change, Some(author_id), clock::now()).await?;
        if let Some(event) = event {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn remove(&self, deal: &Deal, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        deals::remove(&mut tx, deal, clock::now()).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
