use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::{
    DealAttempt, DealEdit, DealOutcome, DealRepository, NewCard,
};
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
    attempts: Mutex<Vec<(DealAttempt, Uuid)>>,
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

    async fn registered_by(
        &self,
        scope: Scope,
        attempt: &DealAttempt,
    ) -> Result<Option<Deal>, UseCaseError> {
        let attempts = self.attempts.lock().unwrap().clone();
        let first = attempts
            .into_iter()
            .find(|(first, _)| first.attempt == attempt.attempt);
        match first {
            None => Ok(None),
            Some((first, _)) if first != *attempt => Err(DealAttempt::another_content()),
            Some((_, id)) => self.find_by_id(scope, id).await,
        }
    }

    async fn insert(
        &self,
        _scope: Scope,
        card: &NewCard,
        _author_id: Uuid,
        attempt: Option<&DealAttempt>,
        events: &[OutboxEvent],
    ) -> Result<Option<Deal>, UseCaseError> {
        let attempts = attempt.map(|attempt| (attempt.clone(), card.deal.id()));
        self.attempts.lock().unwrap().extend(attempts);
        self.contacts.lock().unwrap().extend(card.contact.clone());
        self.deals.lock().unwrap().push(card.deal.clone());
        self.leads.lock().unwrap().push(card.lead.clone());
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(None)
    }

    async fn update(
        &self,
        _scope: Scope,
        edit: DealEdit<'_>,
        _author_id: Uuid,
    ) -> Result<(), UseCaseError> {
        self.replace(edit.before, Some(edit.after))?;
        self.events.lock().unwrap().push(edit.event.clone());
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
