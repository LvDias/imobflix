use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Encryption, OutboxEvent, UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::membership;
use crate::application::repositories::traits::{
    DealEdit, DealOutcome, DealRepository, DevelopmentCopied, LinkCopied, NewCard, PropertyCopied,
    RequestsToErase,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Deal, HistoryChange};
use crate::enterprise::value_objects::Placement;
use crate::infra::database::deals::{self, DealUpdate};
use crate::infra::database::departure_hold::{self, Held, HoldEnd};
use crate::infra::database::owned_properties::OwnedProperties;
use crate::infra::database::postgres_erasure_request_repository::changes_of;
use crate::infra::database::{closing_owners, contacts, erasure_closings, leads, places};

/// Until the transaction ends, the property is not removed, changed or anonymized. `Conflict` when it
/// already was since that version. Taken after the contacts and the deals.
#[async_trait]
pub trait PropertyLock: Send + Sync {
    async fn hold(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
        version: i64,
    ) -> Result<(), UseCaseError>;

    /// The same for a development, with its floor plans and prices.
    async fn hold_development(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        copied: DevelopmentCopied,
    ) -> Result<(), UseCaseError>;

    /// Who owns it now, to hold them before the deal.
    async fn owners(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError>;

    /// Until the transaction ends, nobody else becomes an owner or stops being one.
    async fn hold_owners(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Vec<Uuid>, UseCaseError>;
}

pub struct PostgresDealRepository {
    pool: PgPool,
    encryption: Encryption,
    property_lock: Arc<dyn PropertyLock>,
    properties: Arc<dyn OwnedProperties>,
}

impl PostgresDealRepository {
    pub fn new(
        pool: PgPool,
        encryption: Encryption,
        property_lock: Arc<dyn PropertyLock>,
        properties: Arc<dyn OwnedProperties>,
    ) -> Self {
        Self {
            pool,
            encryption,
            property_lock,
            properties,
        }
    }

    async fn hold_linked(
        &self,
        conn: &mut PgConnection,
        scope: Scope,
        linked: Option<LinkCopied>,
    ) -> Result<(), UseCaseError> {
        let (lock, workspace_id) = (&self.property_lock, scope.workspace_id());
        match linked {
            Some(LinkCopied::Property(PropertyCopied { id, version })) => {
                lock.hold(conn, workspace_id, id, version).await
            }
            Some(LinkCopied::Development(copied)) => {
                lock.hold_development(conn, workspace_id, copied).await
            }
            None => Ok(()),
        }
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
            linked,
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
        self.hold_linked(&mut tx, scope, *linked).await?;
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
        edit: DealEdit<'_>,
        author_id: Uuid,
    ) -> Result<(), UseCaseError> {
        let DealEdit {
            receivers,
            before,
            after,
            linked,
            event,
        } = edit;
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
        self.hold_linked(&mut tx, scope, linked).await?;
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
            confirmed,
        } = outcome;
        let workspace_id = before.workspace_id();
        let sold = after.closing().zip(before.data().property.id);
        let ends_as = match change {
            HistoryChange::DealClosed { .. } => Some(HoldEnd::Closed),
            HistoryChange::DealLost { .. } => Some(HoldEnd::Lost),
            _ => None,
        };
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let owner_ids = match sold {
            Some((_, property_id)) => {
                let owners = self
                    .property_lock
                    .owners(&mut tx, workspace_id, property_id);
                owners.await?
            }
            None => Vec::new(),
        };
        // Reopening changes their requests to be erased. An individual account has none.
        let reopened = match (before.closing(), after.closing()) {
            (Some(ended), None) if scope.agency_member().is_some() => Some(ended.id),
            _ => None,
        };
        let recorded_ids = match reopened {
            Some(ended) => closing_owners::of(&mut tx, workspace_id, ended).await?,
            None => Vec::new(),
        };
        let deal = (workspace_id, before.id());
        let with = Held {
            parties: requests.is_some(),
            owner_ids: match reopened {
                Some(_) => &recorded_ids,
                None => &owner_ids,
            },
        };
        departure_hold::hold_customers(&mut tx, deal, with).await?;
        if let Some(ended) = reopened
            && closing_owners::of(&mut tx, workspace_id, ended).await? != recorded_ids
        {
            return Err(UseCaseError::Conflict("deal".into()));
        }
        if ends_as == Some(HoldEnd::Closed) {
            departure_hold::refuse_after_the_term(&mut tx, deal, clock::now()).await?;
        }
        contacts::hold_unchanged(&mut tx, workspace_id, &checked_contacts).await?;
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
        let properties = self.properties.as_ref();
        if ends_as.is_some() {
            let sold = sold.map(|(_, property_id)| property_id);
            departure_hold::lock_properties(&mut tx, properties, deal, sold).await?;
        }
        if let Some((closing, property_id)) = sold {
            let lock = &self.property_lock;
            let current = lock.hold_owners(&mut tx, workspace_id, property_id).await?;
            if current != owner_ids {
                return Err(UseCaseError::Conflict("property".into()));
            }
            let closed = (after.id(), closing.id);
            closing_owners::record(&mut tx, workspace_id, closed, &current, clock::now()).await?;
        }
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
                    // The same ones as with the property locked: another list was refused above.
                    let closed = (after.id(), closing, owner_ids.as_slice());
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
                    erasure_closings::end(&mut tx, workspace_id, ended.id).await?
                }
                (None, None) => Vec::new(),
            };
            for change in changes_of(&mut tx, &ids).await? {
                outbox::publish(&mut tx, &audit(change)?).await?;
            }
        }
        if let Some(how) = ends_as {
            let by = (actor, properties);
            let takes =
                departure_hold::end(&mut tx, by, before.id(), None, how, clock::now()).await?;
            departure_hold::refuse_unconfirmed(takes, confirmed)?;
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
