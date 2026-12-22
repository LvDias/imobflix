use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{InvoiceDesk, InvoiceSummary, PaymentDetails, card_of};
use crate::application::entry_details::EntryDetails;
use crate::application::invoice_change::totals_of;
use crate::enterprise::entities::{Card, InvoicePeriod};

pub struct GetInvoiceRequest {
    pub book_id: Uuid,
    pub card_id: Uuid,
    pub closing_on: Date,
    pub today: Date,
}

pub struct InvoiceDetails {
    pub card: Card,
    pub summary: InvoiceSummary,
    pub previous: InvoicePeriod,
    pub next: InvoicePeriod,
    pub entries: Vec<EntryDetails>,
    pub payments: Vec<PaymentDetails>,
}

pub struct GetInvoiceResponse {
    pub data: InvoiceDetails,
}

pub struct GetInvoiceUseCase {
    desk: InvoiceDesk,
}

impl GetInvoiceUseCase {
    pub fn new(desk: InvoiceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetInvoiceRequest,
    ) -> Result<GetInvoiceResponse, UseCaseError> {
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        let card = card_of(&catalog, request.card_id)?;
        let calendar = self.desk.calendar(card).await?;
        let period = calendar
            .closing_on(request.closing_on)
            .ok_or(UseCaseError::NotFound("invoice"))?;
        let invoices = &self.desk.invoice_repository;
        let entries = invoices.entries(card, &period).await?;
        let payments = invoices.payments(card, period.closing_on).await?;
        Ok(GetInvoiceResponse {
            data: InvoiceDetails {
                card: card.clone(),
                summary: InvoiceSummary::new(period, totals_of(&entries), request.today),
                previous: calendar.before(&period),
                next: calendar.after(&period),
                entries: self.desk.details(actor, &catalog, entries).await?,
                payments: payments
                    .into_iter()
                    .map(|payment| PaymentDetails::new(&catalog, payment))
                    .collect::<Result<_, _>>()?,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::invoice::scene::{Scene, TODAY, status};
    use crate::enterprise::entities::{BillingDays, EntryData, InvoiceStatus, PreviousBillingDays};
    use crate::enterprise::value_objects::EntryStatus;
    use crate::test_support::{card, owner};

    #[tokio::test]
    async fn an_invoice_has_its_purchases_and_a_cancelled_one_outside_the_total() {
        let scene = Scene::new();
        let first = scene.buy(date!(2025 - 11 - 26), 100).await;
        let last = scene.buy(date!(2025 - 12 - 25), 250).await;
        scene.buy(date!(2025 - 11 - 25), 7).await;
        scene.buy(date!(2025 - 12 - 26), 9).await;
        let cancelled = EntryData {
            date: date!(2025 - 12 - 01),
            status: EntryStatus::Cancelled,
            ..scene.catalog.card_entry()
        };
        let cancelled = scene.store(cancelled).await;

        let invoice = scene.invoice(date!(2025 - 12 - 25)).await.unwrap();
        let ids: Vec<Uuid> = invoice.entries.iter().map(|item| item.entry.id()).collect();
        assert_eq!(ids, [last.id(), cancelled.id(), first.id()]);
        assert_eq!(invoice.summary.totals.pending, 350);
        assert_eq!(invoice.summary.totals.pending_count, 2);
        assert_eq!(invoice.summary.status, Some(InvoiceStatus::Late));
        assert_eq!(invoice.summary.period.month().number(), 1);
        assert_eq!(invoice.previous.closing_on, date!(2025 - 11 - 25));
        assert_eq!(invoice.next.closing_on, date!(2026 - 01 - 25));
        let empty = scene.invoice(date!(2025 - 10 - 25)).await.unwrap();
        assert_eq!(empty.summary.status, None);
        assert_eq!(status(scene.invoice(date!(2025 - 12 - 24)).await), 404);
    }

    #[tokio::test]
    async fn new_days_of_the_card_leave_the_closed_invoice_alone() {
        let scene = Scene::new();
        scene.buy(date!(2025 - 12 - 25), 250).await;
        let before = scene.invoice(date!(2025 - 12 - 25)).await.unwrap();
        scene.change_card(
            card("Cartão", 1_000_000, 10, 20),
            Some(date!(2026 - 01 - 14)),
        );
        let after = scene.invoice(date!(2025 - 12 - 25)).await.unwrap();
        assert_eq!(after.summary, before.summary);
        assert_eq!(after.next.closing_on, date!(2026 - 02 - 10));
        assert_eq!(status(scene.invoice(date!(2025 - 12 - 10)).await), 404);
    }

    #[tokio::test]
    async fn the_old_days_of_another_card_change_nothing_in_this_one() {
        let scene = Scene::new();
        let other = card("Outro", 1_000_000, 10, 20);
        let days = BillingDays {
            closing: other.closing_day,
            due: other.due_day,
        };
        let previous = PreviousBillingDays {
            valid_until: date!(2026 - 01 - 14),
            days,
        };
        scene
            .invoices
            .set_previous_days(vec![(Uuid::now_v7(), previous)]);
        assert!(scene.invoice(date!(2025 - 12 - 25)).await.is_ok());
        assert_eq!(status(scene.invoice(date!(2025 - 12 - 10)).await), 404);
    }

    #[tokio::test]
    async fn the_other_side_of_a_transfer_shows_nothing_to_who_cannot_open_its_book() {
        let scene = Scene::new();
        scene.paired_purchase().await;
        let closing_on = date!(2025 - 12 - 25);
        let seen = scene.invoice(closing_on).await.unwrap().entries.remove(0);
        assert!(!seen.has_hidden_side);
        let seen = scene
            .invoice_seen_by(&scene.member, closing_on)
            .await
            .unwrap()
            .entries
            .remove(0);
        assert!(seen.has_hidden_side && seen.entry.data().transfer_id.is_none());
        assert_eq!(
            seen.entry.data().description,
            "Transferência com outro livro"
        );
        assert_eq!(seen.entry.data().note, None);
    }

    #[tokio::test]
    async fn who_does_not_open_the_book_or_another_card_finds_nothing() {
        let scene = Scene::new();
        for actor in [&owner(Uuid::now_v7()), &scene.outsider] {
            let seen = scene.invoice_seen_by(actor, date!(2025 - 12 - 25)).await;
            assert_eq!(status(seen), 404);
        }
        let request = GetInvoiceRequest {
            book_id: scene.book_id(),
            card_id: scene.catalog.account,
            closing_on: date!(2025 - 12 - 25),
            today: TODAY,
        };
        let use_case = GetInvoiceUseCase::new(scene.desk.clone());
        assert_eq!(status(use_case.handle(&scene.owner, request).await), 404);
    }
}
