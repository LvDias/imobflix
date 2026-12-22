use shared_kernel::{Actor, OutboxEvent, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::action::Action;
use super::audit::{self, AuditField, FinanceEntity};
use super::entry_batch::EntryBatch;
use crate::enterprise::entities::{
    Card, Entry, EntryData, EntryRecord, InvoicePayment, InvoicePeriod, InvoiceTotals,
};
use crate::enterprise::value_objects::EntryStatus;

pub struct PaymentOrder {
    pub actor: Actor,
    pub action: Action,
    pub card: Card,
    pub period: InvoicePeriod,
    pub account_id: Uuid,
    pub paid_on: Date,
    pub expected_total: i64,
}

pub struct InvoiceChange {
    pub payment: InvoicePayment,
    pub batch: EntryBatch,
    pub event: OutboxEvent,
}

impl PaymentOrder {
    pub fn settle(&self, id: Uuid, pending: Vec<Entry>) -> Result<InvoiceChange, UseCaseError> {
        if pending.is_empty() {
            return Err(UseCaseError::Refused(
                "Esta fatura não tem nada a pagar.".into(),
            ));
        }
        let totals = totals_of(&pending);
        if totals.pending != self.expected_total {
            return Err(UseCaseError::Refused(format!(
                "A fatura mudou. O total agora é R$ {}. Confira antes de registrar.",
                reais(totals.pending)
            )));
        }
        let payment = InvoicePayment {
            id,
            workspace_id: self.card.workspace_id(),
            book_id: self.card.book_id(),
            card_id: self.card.id(),
            closing_on: self.period.closing_on,
            paid_on: self.paid_on,
            account_id: self.account_id,
            total: totals.pending,
            entry_count: totals.pending_count,
        };
        let entity = FinanceEntity::InvoicePayment;
        Ok(InvoiceChange {
            event: audit::created(&self.actor, entity, payment.id, fields(&payment))?,
            batch: batch(&self.actor, pending, EntryStatus::Settled, Some(payment.id)),
            payment,
        })
    }
}

pub fn reopen(
    actor: &Actor,
    payment: InvoicePayment,
    settled: Vec<Entry>,
) -> Result<InvoiceChange, UseCaseError> {
    let entity = FinanceEntity::InvoicePayment;
    Ok(InvoiceChange {
        event: audit::deleted(actor, entity, payment.id, fields(&payment))?,
        batch: batch(actor, settled, EntryStatus::Pending, None),
        payment,
    })
}

pub struct EntryMove {
    pub card: Card,
    pub entry: Entry,
    pub billed_before: Date,
    pub billed_on: Date,
    pub event: OutboxEvent,
}

pub fn moved(
    actor: &Actor,
    entry: &Entry,
    from: &InvoicePeriod,
    to: &InvoicePeriod,
) -> Result<OutboxEvent, UseCaseError> {
    let closing = |period: &InvoicePeriod| {
        let day = period.closing_on.to_string();
        vec![AuditField::shown("invoice_closing_on", day)]
    };
    let entity = FinanceEntity::Entry;
    audit::updated(actor, entity, entry.id(), closing(from), closing(to))
}

pub fn totals_of(entries: &[Entry]) -> InvoiceTotals {
    entries
        .iter()
        .fold(InvoiceTotals::default(), |totals, entry| {
            let cents = entry.data().amount.cents();
            totals.plus(InvoiceTotals::of(entry.data().status, cents, 1))
        })
}

fn batch(
    actor: &Actor,
    entries: Vec<Entry>,
    status: EntryStatus,
    invoice_payment_id: Option<Uuid>,
) -> EntryBatch {
    entries
        .into_iter()
        .fold(EntryBatch::new(actor), |batch, before| {
            let after = Entry::restore(EntryRecord {
                id: before.id(),
                workspace_id: before.workspace_id(),
                book_id: before.book_id(),
                group: before.group(),
                installment: before.installment(),
                version: before.version(),
                data: EntryData {
                    status,
                    invoice_payment_id,
                    ..before.data().clone()
                },
            });
            batch.update(before, after)
        })
}

fn fields(payment: &InvoicePayment) -> Vec<AuditField> {
    vec![
        AuditField::shown("book_id", payment.book_id.to_string()),
        AuditField::shown("card_id", payment.card_id.to_string()),
        AuditField::shown("closing_on", payment.closing_on.to_string()),
        AuditField::shown("date", payment.paid_on.to_string()),
        AuditField::shown("account_id", payment.account_id.to_string()),
        AuditField::shown("amount_cents", payment.total),
        AuditField::shown("entry_count", payment.entry_count),
    ]
}

fn reais(cents: i64) -> String {
    let whole = (cents / 100).to_string();
    let grouped = whole
        .char_indices()
        .fold(String::new(), |mut text, (index, digit)| {
            if index > 0 && (whole.len() - index).is_multiple_of(3) {
                text.push('.');
            }
            text.push(digit);
            text
        });
    format!("{grouped},{:02}", cents % 100)
}

#[cfg(test)]
mod tests {
    use super::reais;

    #[test]
    fn money_in_a_message_reads_as_in_brazil() {
        for (cents, expected) in [
            (1, "0,01"),
            (99_999, "999,99"),
            (125_000, "1.250,00"),
            (99_999_999_999, "999.999.999,99"),
        ] {
            assert_eq!(reais(cents), expected);
        }
    }
}
