use async_trait::async_trait;
use shared_kernel::{Encryption, OutboxEvent, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::membership;
use crate::application::repositories::traits::{
    DealOutcome, DealRepository, NewCard, RequestsToErase,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Deal, HistoryChange};
use crate::enterprise::value_objects::Placement;
use crate::infra::database::deals::{self, DealUpdate};
use crate::infra::database::departure_hold::{self, HoldEnd};
use crate::infra::database::postgres_erasure_request_repository::changes_of;
use crate::infra::database::{contacts, erasure_closings, leads, places};

/// The same words with or without an individual account to receive the customer.
const CUSTOMER_LEAVES: &str = "O cliente sai da imobiliária. Confirme para continuar.";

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
    scope: Scope,
    before: &Deal,
    after: &Deal,
    placement: Placement,
    outcome: Option<HistoryChange>,
    author_id: Uuid,
) -> Result<(), UseCaseError> {
    let stage_id = after.data().stage_id;
    let position = places::choose(conn, scope, stage_id, after.id(), placement).await?;
    let current = deals::find(conn, scope, before.id())
        .await?
        .ok_or_else(|| UseCaseError::Conflict("deal".into()))?;
    let change = DealUpdate {
        scope,
        before: &before.at(current.data().position),
        after: &after.at(position),
        outcome,
    };
    deals::update(conn, change, Some(author_id), clock::now()).await
}

#[async_trait]
impl DealRepository for PostgresDealRepository {
    async fn find_by_id(&self, scope: Scope, id: Uuid) -> Result<Option<Deal>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        deals::find(&mut conn, scope, id).await
    }

    async fn insert(
        &self,
        scope: Scope,
        card: &NewCard,
        author_id: Uuid,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError> {
        let NewCard {
            contact,
            origin,
            deal,
            lead,
        } = card;
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        if let Some(contact) = contact {
            contacts::insert(&mut tx, &self.encryption, contact, *origin).await?;
        }
        contacts::hold(&mut tx, scope, &[lead.data().contact_id])
            .await
            .map_err(contact_gone("contact_id"))?;
        let stage_id = deal.data().stage_id;
        let position =
            places::choose(&mut tx, scope, stage_id, deal.id(), Placement::First).await?;
        deals::insert(
            &mut tx,
            scope,
            &deal.at(position),
            Some(author_id),
            clock::now(),
        )
        .await?;
        leads::insert(&mut tx, lead).await?;
        for event in events {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn update(
        &self,
        scope: Scope,
        receivers: &[Uuid],
        before: &Deal,
        after: &Deal,
        author_id: Uuid,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let change = DealUpdate {
            scope,
            before,
            after,
            outcome: None,
        };
        let mut tx = membership::begin(&self.pool, scope, receivers).await?;
        deals::refuse_leaving_own_customer(&mut tx, scope, after).await?;
        deals::update(&mut tx, change, Some(author_id), clock::now())
            .await
            .map_err(contact_gone("parties"))?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn place(
        &self,
        scope: Scope,
        before: &Deal,
        after: &Deal,
        placement: Placement,
        author_id: Uuid,
        event: Option<&OutboxEvent>,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        place(&mut tx, scope, before, after, placement, None, author_id).await?;
        if let Some(event) = event {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn conclude(
        &self,
        scope: Scope,
        outcome: DealOutcome<'_>,
        author_id: Uuid,
    ) -> Result<(), UseCaseError> {
        let DealOutcome {
            actor,
            before,
            after,
            change,
            checked_contacts,
            events,
            requests,
            confirms_departure,
        } = outcome;
        let ends_as = match change {
            HistoryChange::DealClosed { .. } => Some(HoldEnd::Closed),
            HistoryChange::DealLost { .. } => Some(HoldEnd::Lost),
            _ => None,
        };
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        if ends_as.is_some() {
            departure_hold::hold_customers(&mut tx, before.workspace_id(), before.id()).await?;
        }
        if ends_as == Some(HoldEnd::Closed) {
            let deal = (before.workspace_id(), before.id());
            departure_hold::refuse_after_the_term(&mut tx, deal, clock::now()).await?;
        }
        if requests.is_some() {
            erasure_closings::hold_contacts(&mut tx, before.workspace_id(), before.id()).await?;
        }
        contacts::hold_unchanged(&mut tx, before.workspace_id(), &checked_contacts).await?;
        place(
            &mut tx,
            scope,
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
        if let Some(RequestsToErase {
            people,
            shown,
            audit,
        }) = requests
        {
            let ids = match (after.closing(), before.closing()) {
                (Some(closing), _) => {
                    let closed = (after.id(), closing);
                    erasure_closings::record(
                        &mut tx,
                        scope,
                        closed,
                        (&people, &shown),
                        clock::now(),
                    )
                    .await?
                }
                (None, Some(ended)) => {
                    erasure_closings::end(&mut tx, before.workspace_id(), ended.id).await?
                }
                (None, None) => Vec::new(),
            };
            for change in changes_of(&mut tx, &ids).await? {
                outbox::publish(&mut tx, &audit(change)?).await?;
            }
        }
        if let Some(how) = ends_as {
            let left =
                departure_hold::end(&mut tx, actor, before.id(), None, how, clock::now()).await?;
            if left && !confirms_departure {
                return Err(UseCaseError::validation(
                    "confirms_departure",
                    CUSTOMER_LEAVES,
                ));
            }
        }
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        scope: Scope,
        deal: &Deal,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        deals::remove(&mut tx, scope, deal, clock::now()).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
