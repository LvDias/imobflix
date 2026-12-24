use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{DealOutcome, DealRepository, NewCard};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, Deal, HistoryChange, Lead};
use crate::enterprise::value_objects::Placement;

#[derive(Default)]
pub struct InMemoryDealRepository {
    deals: Mutex<Vec<Deal>>,
    contacts: Mutex<Vec<Contact>>,
    leads: Mutex<Vec<Lead>>,
    placements: Mutex<Vec<Placement>>,
    outcomes: Mutex<Vec<HistoryChange>>,
    events: Mutex<Vec<OutboxEvent>>,
}

impl InMemoryDealRepository {
    pub fn with(self, deal: Deal) -> Self {
        self.deals.lock().unwrap().push(deal);
        self
    }

    pub fn deals(&self) -> Vec<Deal> {
        self.deals.lock().unwrap().clone()
    }

    pub fn contacts(&self) -> Vec<Contact> {
        self.contacts.lock().unwrap().clone()
    }

    pub fn leads(&self) -> Vec<Lead> {
        self.leads.lock().unwrap().clone()
    }

    pub fn placements(&self) -> Vec<Placement> {
        self.placements.lock().unwrap().clone()
    }

    pub fn outcomes(&self) -> Vec<HistoryChange> {
        self.outcomes.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }

    fn replace(&self, before: &Deal, after: Option<&Deal>) -> Result<(), UseCaseError> {
        let mut deals = self.deals.lock().unwrap();
        let index = deals
            .iter()
            .position(|deal| deal == before)
            .ok_or_else(|| UseCaseError::Conflict("deal".into()))?;
        deals.remove(index);
        deals.extend(after.cloned());
        Ok(())
    }
}

#[async_trait]
impl DealRepository for InMemoryDealRepository {
    async fn find_by_id(&self, scope: Scope, id: Uuid) -> Result<Option<Deal>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let deals = self.deals.lock().unwrap();
        let found = |deal: &&Deal| deal.workspace_id() == workspace_id && deal.id() == id;
        Ok(deals.iter().find(found).cloned())
    }

    async fn insert(
        &self,
        _scope: Scope,
        card: &NewCard,
        _author_id: Uuid,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError> {
        self.contacts.lock().unwrap().extend(card.contact.clone());
        self.deals.lock().unwrap().push(card.deal.clone());
        self.leads.lock().unwrap().push(card.lead.clone());
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(())
    }

    async fn update(
        &self,
        _scope: Scope,
        _: &[Uuid],
        before: &Deal,
        after: &Deal,
        _author_id: Uuid,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.replace(before, Some(after))?;
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }

    async fn place(
        &self,
        _scope: Scope,
        before: &Deal,
        after: &Deal,
        placement: Placement,
        _author_id: Uuid,
        event: Option<&OutboxEvent>,
    ) -> Result<(), UseCaseError> {
        self.replace(before, Some(after))?;
        self.placements.lock().unwrap().push(placement);
        self.events.lock().unwrap().extend(event.cloned());
        Ok(())
    }

    async fn conclude(
        &self,
        _scope: Scope,
        outcome: DealOutcome<'_>,
        _author_id: Uuid,
    ) -> Result<(), UseCaseError> {
        self.replace(outcome.before, Some(outcome.after))?;
        self.placements.lock().unwrap().push(Placement::First);
        self.outcomes.lock().unwrap().push(outcome.change);
        self.events
            .lock()
            .unwrap()
            .extend_from_slice(outcome.events);
        Ok(())
    }

    async fn remove(
        &self,
        _scope: Scope,
        deal: &Deal,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.replace(deal, None)?;
        self.events.lock().unwrap().push(event.clone());
        Ok(())
    }
}
