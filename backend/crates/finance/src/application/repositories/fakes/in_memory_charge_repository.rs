use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use super::InMemoryEntryRepository;
use crate::application::action::Action;
use crate::application::repositories::traits::{
    ChargeChange, ChargeRepository, EntryRepository, PaymentChange,
};
use crate::enterprise::entities::{ChargePayment, RecurringCharge};

struct Email {
    id: Uuid,
    person: (Uuid, Uuid),
    day: Date,
    next_attempt_at: OffsetDateTime,
    sent: bool,
}

pub struct InMemoryChargeRepository {
    entries: Arc<InMemoryEntryRepository>,
    charges: Mutex<Vec<RecurringCharge>>,
    payments: Mutex<Vec<ChargePayment>>,
    actions: Mutex<Vec<(Action, Uuid)>>,
    events: Mutex<Vec<OutboxEvent>>,
    emails: Mutex<Vec<Email>>,
}

impl InMemoryChargeRepository {
    pub fn new(entries: Arc<InMemoryEntryRepository>) -> Self {
        Self {
            entries,
            charges: Mutex::default(),
            payments: Mutex::default(),
            actions: Mutex::default(),
            events: Mutex::default(),
            emails: Mutex::default(),
        }
    }

    pub fn insert(&self, charge: RecurringCharge) {
        self.charges.lock().unwrap().push(charge);
    }

    pub fn charges(&self) -> Vec<RecurringCharge> {
        self.charges.lock().unwrap().clone()
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.events.lock().unwrap().clone()
    }
}

#[async_trait]
impl ChargeRepository for InMemoryChargeRepository {
    async fn registered_by(&self, action: &Action) -> Result<Option<Uuid>, UseCaseError> {
        let actions = self.actions.lock().unwrap();
        let found = actions.iter().find(|(done, _)| done == action);
        Ok(found.map(|(_, id)| *id))
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        book_ids: &[Uuid],
    ) -> Result<Vec<RecurringCharge>, UseCaseError> {
        let mut charges = self.charges();
        charges.retain(|charge| {
            charge.workspace_id() == workspace_id && book_ids.contains(&charge.book_id())
        });
        Ok(charges)
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Option<RecurringCharge>, UseCaseError> {
        let charges = self.list(workspace_id, &[book_id]).await?;
        Ok(charges.into_iter().find(|charge| charge.id() == id))
    }

    async fn last_payments(
        &self,
        _workspace_id: Uuid,
        _book_id: Uuid,
        charge_id: Uuid,
        limit: u32,
    ) -> Result<Vec<ChargePayment>, UseCaseError> {
        let mut payments = self.payments.lock().unwrap().clone();
        payments.retain(|payment| payment.charge_id == charge_id);
        payments.sort_by_key(|payment| std::cmp::Reverse(payment.due_date));
        payments.truncate(limit as usize);
        Ok(payments)
    }

    async fn create(
        &self,
        charge: &RecurringCharge,
        action: &Action,
        event: &OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        if let Some(id) = self.registered_by(action).await? {
            return Ok(id);
        }
        let mut actions = self.actions.lock().unwrap();
        actions.push((action.clone(), charge.id()));
        self.insert(charge.clone());
        self.events.lock().unwrap().push(event.clone());
        Ok(charge.id())
    }

    async fn save(&self, change: &ChargeChange) -> Result<(), UseCaseError> {
        let stale = || UseCaseError::Conflict("recurring charge".into());
        if !self.charges().contains(&change.before) {
            return Err(stale());
        }
        if let Some((_, batch)) = &change.payment {
            self.entries.save(batch).await?;
        }
        let mut payments = self.payments.lock().unwrap();
        match &change.payment {
            Some((PaymentChange::Recorded(payment, action), _)) => {
                let mut actions = self.actions.lock().unwrap();
                actions.extend(action.clone().map(|action| (action, payment.entry_id)));
                payments.push(payment.clone());
            }
            Some((PaymentChange::Undone(payment), _)) => payments.retain(|kept| kept != payment),
            None => {}
        }
        let mut charges = self.charges.lock().unwrap();
        let stored = charges.iter_mut().find(|charge| **charge == change.before);
        *stored.ok_or_else(stale)? = change.after.clone();
        self.events.lock().unwrap().push(change.event.clone());
        Ok(())
    }

    async fn workspaces_with_notices(&self) -> Result<Vec<Uuid>, UseCaseError> {
        let mut ids: Vec<Uuid> = self
            .charges()
            .iter()
            .map(RecurringCharge::workspace_id)
            .collect();
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    async fn claim_email(
        &self,
        workspace_id: Uuid,
        user_id: Uuid,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let mut emails = self.emails.lock().unwrap();
        let person = (workspace_id, user_id);
        let next_attempt_at = now + Duration::minutes(5);
        let known = emails
            .iter_mut()
            .find(|email| email.person == person && email.day == day);
        if let Some(email) = known {
            if email.sent || email.next_attempt_at > now {
                return Ok(None);
            }
            email.next_attempt_at = next_attempt_at;
            return Ok(Some(email.id));
        }
        let id = Uuid::now_v7();
        emails.push(Email {
            id,
            person,
            day,
            next_attempt_at,
            sent: false,
        });
        Ok(Some(id))
    }

    async fn email_sent(
        &self,
        _workspace_id: Uuid,
        id: Uuid,
        _now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut emails = self.emails.lock().unwrap();
        for email in emails.iter_mut().filter(|email| email.id == id) {
            email.sent = true;
        }
        Ok(())
    }

    async fn clear_emails(&self, before: Date) -> Result<(), UseCaseError> {
        self.emails
            .lock()
            .unwrap()
            .retain(|email| email.day >= before);
        Ok(())
    }
}
