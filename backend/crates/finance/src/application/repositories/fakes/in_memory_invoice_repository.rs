use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::InMemoryEntryRepository;
use crate::application::invoice_change::{EntryMove, PaymentOrder, reopen, totals_of};
use crate::application::repositories::traits::{BilledDay, EntryRepository, InvoiceRepository};
use crate::enterprise::entities::{
    Card, Entry, InvoicePayment, InvoicePeriod, PreviousBillingDays,
};
use crate::enterprise::value_objects::EntryStatus;

#[derive(Default)]
struct State {
    previous_days: Vec<(Uuid, PreviousBillingDays)>,
    payments: Vec<InvoicePayment>,
    moves: Vec<(Entry, Date)>,
    events: Vec<OutboxEvent>,
}

pub struct InMemoryInvoiceRepository {
    entries: Arc<InMemoryEntryRepository>,
    state: Mutex<State>,
}

impl InMemoryInvoiceRepository {
    pub fn over(entries: Arc<InMemoryEntryRepository>) -> Self {
        Self {
            entries,
            state: Mutex::default(),
        }
    }

    pub fn set_previous_days(&self, days: Vec<(Uuid, PreviousBillingDays)>) {
        self.state.lock().unwrap().previous_days = days;
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.state.lock().unwrap().events.clone()
    }

    fn day_of(&self, entry: &Entry) -> Date {
        let state = self.state.lock().unwrap();
        let mut moves = state.moves.iter().rev();
        moves
            .find(|(moved, _)| {
                moved.id() == entry.id()
                    && moved.data().card_id == entry.data().card_id
                    && moved.data().date == entry.data().date
            })
            .map_or(entry.data().date, |(_, billed_on)| *billed_on)
    }

    fn of_book(&self, workspace_id: Uuid, book_id: Uuid) -> Vec<Entry> {
        let mut entries = self.entries.entries();
        entries.retain(|entry| entry.workspace_id() == workspace_id && entry.book_id() == book_id);
        entries
    }

    fn of_card(&self, card: &Card) -> Vec<Entry> {
        let mut entries = self.of_book(card.workspace_id(), card.book_id());
        entries.retain(|entry| entry.data().card_id == Some(card.id()));
        entries
    }
}

#[async_trait]
impl InvoiceRepository for InMemoryInvoiceRepository {
    async fn previous_days(
        &self,
        _workspace_id: Uuid,
        _book_id: Uuid,
    ) -> Result<Vec<(Uuid, PreviousBillingDays)>, UseCaseError> {
        Ok(self.state.lock().unwrap().previous_days.clone())
    }

    async fn billed_days(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Vec<BilledDay>, UseCaseError> {
        let entries = self.of_book(workspace_id, book_id);
        Ok(entries
            .iter()
            .filter_map(|entry| {
                Some(BilledDay {
                    card_id: entry.data().card_id?,
                    billed_on: self.day_of(entry),
                    totals: totals_of(std::slice::from_ref(entry)),
                })
            })
            .collect())
    }

    async fn entries(
        &self,
        card: &Card,
        period: &InvoicePeriod,
    ) -> Result<Vec<Entry>, UseCaseError> {
        let mut entries = self.of_card(card);
        entries
            .retain(|entry| (period.first_day..=period.closing_on).contains(&self.day_of(entry)));
        entries.sort_by_key(|entry| std::cmp::Reverse((entry.data().date, entry.id())));
        Ok(entries)
    }

    async fn payments(
        &self,
        card: &Card,
        closing_on: Date,
    ) -> Result<Vec<InvoicePayment>, UseCaseError> {
        let mut payments = self.state.lock().unwrap().payments.clone();
        payments.retain(|payment| payment.card_id == card.id() && payment.closing_on == closing_on);
        Ok(payments)
    }

    async fn payment(&self, card: &Card, id: Uuid) -> Result<Option<InvoicePayment>, UseCaseError> {
        let payments = self.state.lock().unwrap().payments.clone();
        Ok(payments
            .into_iter()
            .find(|payment| payment.card_id == card.id() && payment.id == id))
    }

    async fn billed_on(&self, entry: &Entry) -> Result<Date, UseCaseError> {
        Ok(self.day_of(entry))
    }

    async fn pay(&self, order: &PaymentOrder) -> Result<Uuid, UseCaseError> {
        let id = Uuid::now_v7();
        let mut pending = self.entries(&order.card, &order.period).await?;
        pending.retain(|entry| entry.data().status == EntryStatus::Pending);
        let change = order.settle(id, pending)?;
        self.entries.save(&change.batch).await?;
        self.entries.record_action(&order.action, vec![id]);
        let mut state = self.state.lock().unwrap();
        state.payments.push(change.payment);
        state.events.push(change.event);
        Ok(id)
    }

    async fn undo(
        &self,
        actor: &Actor,
        card: &Card,
        payment: &InvoicePayment,
    ) -> Result<(), UseCaseError> {
        let mut settled = self.of_card(card);
        settled.retain(|entry| entry.data().invoice_payment_id == Some(payment.id));
        let change = reopen(actor, payment.clone(), settled)?;
        self.entries.save(&change.batch).await?;
        let mut state = self.state.lock().unwrap();
        state.payments.retain(|known| known.id != payment.id);
        state.events.push(change.event);
        Ok(())
    }

    async fn move_entry(&self, change: &EntryMove) -> Result<(), UseCaseError> {
        if self.day_of(&change.entry) != change.billed_before {
            return Err(UseCaseError::Conflict("entry".into()));
        }
        let mut state = self.state.lock().unwrap();
        state.moves.push((change.entry.clone(), change.billed_on));
        state.events.push(change.event.clone());
        Ok(())
    }
}
