use async_trait::async_trait;
use shared_kernel::{Encryption, OutboxEvent, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::application::repositories::traits::{DealOutcome, DealRepository, NewCard};
use crate::enterprise::entities::{Deal, HistoryChange};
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

async fn place(
    conn: &mut PgConnection,
    before: &Deal,
    after: &Deal,
    placement: Placement,
    outcome: Option<HistoryChange>,
    author_id: Uuid,
) -> Result<(), UseCaseError> {
    let (workspace_id, stage_id) = (after.workspace_id(), after.data().stage_id);
    let position = places::choose(conn, workspace_id, stage_id, after.id(), placement).await?;
    let current = deals::find(conn, workspace_id, before.id())
        .await?
        .ok_or_else(|| UseCaseError::Conflict("deal".into()))?;
    let change = DealUpdate {
        before: &before.at(current.data().position),
        after: &after.at(position),
        outcome,
    };
    deals::update(conn, change, Some(author_id), clock::now()).await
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
        let mut tx = self.pool.begin().await?;
        place(&mut tx, before, after, placement, None, author_id).await?;
        if let Some(event) = event {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn conclude(
        &self,
        outcome: DealOutcome<'_>,
        author_id: Uuid,
    ) -> Result<(), UseCaseError> {
        let DealOutcome {
            before,
            after,
            change,
            checked_contacts,
            events,
        } = outcome;
        let mut tx = self.pool.begin().await?;
        contacts::hold_unchanged(&mut tx, before.workspace_id(), &checked_contacts).await?;
        place(
            &mut tx,
            before,
            after,
            Placement::First,
            Some(change),
            author_id,
        )
        .await?;
        for event in events {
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
