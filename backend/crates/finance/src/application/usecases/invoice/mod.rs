pub mod get;
pub mod get_entry_invoice;
pub mod list_cards;
pub mod move_entry;
pub mod pay;
#[cfg(test)]
mod scene;
pub mod undo;

use std::collections::HashSet;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::entry_details::EntryDetails;
use crate::application::repositories::traits::{
    EntryListRepository, EntryRepository, InvoiceRepository,
};
use crate::enterprise::entities::{
    BillingCalendar, BillingDays, BookCatalog, Card, Entry, InvoicePayment, InvoicePeriod,
    InvoiceStatus, InvoiceTotals, PreviousBillingDays,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvoiceSummary {
    pub period: InvoicePeriod,
    pub totals: InvoiceTotals,
    pub status: Option<InvoiceStatus>,
}

impl InvoiceSummary {
    fn new(period: InvoicePeriod, totals: InvoiceTotals, today: Date) -> Self {
        Self {
            period,
            totals,
            status: period.status(&totals, today),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentDetails {
    pub payment: InvoicePayment,
    pub account: String,
}

impl PaymentDetails {
    fn new(catalog: &BookCatalog, payment: InvoicePayment) -> Result<Self, UseCaseError> {
        let account = catalog
            .account(payment.account_id)
            .ok_or_else(|| UseCaseError::Internal("payment account without a record".into()))?;
        Ok(Self {
            account: account.data().name.clone(),
            payment,
        })
    }
}

pub struct EntryInvoice {
    pub current: InvoicePeriod,
    pub previous: Option<InvoicePeriod>,
    pub next: Option<InvoicePeriod>,
}

#[derive(Clone)]
pub struct InvoiceDesk {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    entry_list_repository: Arc<dyn EntryListRepository>,
    invoice_repository: Arc<dyn InvoiceRepository>,
}

struct EntryPlace {
    entry: Entry,
    card: Card,
    billed_on: Date,
    current: InvoicePeriod,
    choices: [InvoicePeriod; 3],
    has_hidden_side: bool,
}

impl EntryPlace {
    fn invoice(&self) -> EntryInvoice {
        let is_fixed = self.entry.data().invoice_payment_id.is_some()
            || self.card.is_removed()
            || self.has_hidden_side;
        let mut choices = self.choices.iter().copied().filter(|_| !is_fixed);
        let mut later = choices.clone();
        EntryInvoice {
            current: self.current,
            previous: choices.rfind(|choice| choice.closing_on < self.current.closing_on),
            next: later.find(|choice| choice.closing_on > self.current.closing_on),
        }
    }
}

impl InvoiceDesk {
    pub fn new(
        book_access: BookAccess,
        entry_repository: Arc<dyn EntryRepository>,
        entry_list_repository: Arc<dyn EntryListRepository>,
        invoice_repository: Arc<dyn InvoiceRepository>,
    ) -> Self {
        Self {
            book_access,
            entry_repository,
            entry_list_repository,
            invoice_repository,
        }
    }

    async fn catalog(&self, actor: &Actor, book_id: Uuid) -> Result<BookCatalog, UseCaseError> {
        let book = self.book_access.open(actor, book_id).await?;
        self.entry_repository
            .catalog(actor.workspace_id(), book.id())
            .await
    }

    pub(crate) async fn calendar(&self, card: &Card) -> Result<BillingCalendar, UseCaseError> {
        let previous = self
            .invoice_repository
            .previous_days(card.workspace_id(), card.book_id())
            .await?;
        Ok(calendar_of(card, &previous))
    }

    async fn hidden_transfers(
        &self,
        actor: &Actor,
        entries: &[Entry],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        let transfer_ids: Vec<Uuid> = entries
            .iter()
            .filter_map(|entry| entry.data().transfer_id)
            .collect();
        let Some(entry) = entries.first().filter(|_| !transfer_ids.is_empty()) else {
            return Ok(HashSet::new());
        };
        let visible_books = self.book_access.transfer_sides(actor, entry.book_id());
        let visible_books = visible_books.await?;
        let hidden = self
            .entry_list_repository
            .transfers_with_hidden_side(actor.workspace_id(), &visible_books, &transfer_ids)
            .await?;
        Ok(hidden.into_iter().collect())
    }

    async fn details(
        &self,
        actor: &Actor,
        catalog: &BookCatalog,
        entries: Vec<Entry>,
    ) -> Result<Vec<EntryDetails>, UseCaseError> {
        let hidden = self.hidden_transfers(actor, &entries).await?;
        entries
            .into_iter()
            .map(|entry| {
                let transfer_id = entry.data().transfer_id;
                let has_hidden_side = transfer_id.is_some_and(|id| hidden.contains(&id));
                EntryDetails::new(catalog, entry, has_hidden_side)
            })
            .collect()
    }

    async fn payment(
        &self,
        catalog: &BookCatalog,
        card: &Card,
        id: Uuid,
    ) -> Result<PaymentDetails, UseCaseError> {
        let payment = self.invoice_repository.payment(card, id).await?;
        PaymentDetails::new(
            catalog,
            payment.ok_or(UseCaseError::NotFound("invoice_payment"))?,
        )
    }

    async fn place(
        &self,
        actor: &Actor,
        book_id: Uuid,
        entry_id: Uuid,
    ) -> Result<EntryPlace, UseCaseError> {
        let catalog = self.catalog(actor, book_id).await?;
        let entry = self
            .entry_repository
            .find(actor.workspace_id(), book_id, &[entry_id])
            .await?
            .pop()
            .ok_or(UseCaseError::NotFound("entry"))?;
        let card = entry
            .data()
            .card_id
            .and_then(|id| catalog.card(id))
            .cloned()
            .ok_or(UseCaseError::NotFound("invoice"))?;
        let calendar = self.calendar(&card).await?;
        let billed_on = self.invoice_repository.billed_on(&entry).await?;
        let home = calendar.invoice_of(entry.data().date);
        let hidden = self.hidden_transfers(actor, std::slice::from_ref(&entry));
        Ok(EntryPlace {
            has_hidden_side: !hidden.await?.is_empty(),
            entry,
            card,
            billed_on,
            current: calendar.invoice_of(billed_on),
            choices: [calendar.before(&home), home, calendar.after(&home)],
        })
    }
}

pub(crate) fn calendar_of(
    card: &Card,
    previous: &[(Uuid, PreviousBillingDays)],
) -> BillingCalendar {
    let current = BillingDays {
        closing: card.data().closing_day,
        due: card.data().due_day,
    };
    let previous = previous
        .iter()
        .filter(|(card_id, _)| *card_id == card.id())
        .map(|(_, days)| *days);
    BillingCalendar::new(current, previous)
}

fn card_of(catalog: &BookCatalog, id: Uuid) -> Result<&Card, UseCaseError> {
    catalog.card(id).ok_or(UseCaseError::NotFound("card"))
}

fn ensure_active(card: &Card, message: &str) -> Result<(), UseCaseError> {
    if card.is_removed() {
        return Err(UseCaseError::Refused(message.into()));
    }
    Ok(())
}
