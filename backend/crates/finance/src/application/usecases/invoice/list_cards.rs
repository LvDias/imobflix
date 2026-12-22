use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{InvoiceDesk, InvoiceSummary, calendar_of};
use crate::enterprise::entities::{Card, InvoiceTotals};

pub struct ListCardUsageRequest {
    pub book_id: Uuid,
    pub today: Date,
}

pub struct CardUsage {
    pub card: Card,
    pub used: i64,
    pub available: i64,
    pub invoice: InvoiceSummary,
}

pub struct ListCardUsageResponse {
    pub data: Vec<CardUsage>,
}

pub struct ListCardUsageUseCase {
    desk: InvoiceDesk,
}

impl ListCardUsageUseCase {
    pub fn new(desk: InvoiceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListCardUsageRequest,
    ) -> Result<ListCardUsageResponse, UseCaseError> {
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        let invoices = &self.desk.invoice_repository;
        let workspace_id = actor.workspace_id();
        let previous = invoices
            .previous_days(workspace_id, request.book_id)
            .await?;
        let billed = invoices.billed_days(workspace_id, request.book_id).await?;
        let cards = catalog.cards.into_iter().filter(|card| !card.is_removed());
        let data = cards
            .map(|card| {
                let calendar = calendar_of(&card, &previous);
                let days = || billed.iter().filter(|day| day.card_id == card.id());
                let first_pending = days()
                    .filter(|day| day.totals.pending_count > 0)
                    .map(|day| day.billed_on)
                    .min();
                let period = calendar.invoice_of(first_pending.unwrap_or(request.today));
                let totals = days()
                    .filter(|day| (period.first_day..=period.closing_on).contains(&day.billed_on))
                    .fold(InvoiceTotals::default(), |sum, day| sum.plus(day.totals));
                let used = days().map(|day| day.totals.pending).sum();
                CardUsage {
                    used,
                    available: card.data().limit.cents() - used,
                    invoice: InvoiceSummary::new(period, totals, request.today),
                    card,
                }
            })
            .collect();
        Ok(ListCardUsageResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::invoice::scene::{Scene, TODAY, status};
    use crate::enterprise::entities::{EntryData, InvoiceStatus};
    use crate::enterprise::value_objects::EntryStatus;
    use crate::test_support::{cents, owner};

    async fn list(scene: &Scene, actor: &Actor) -> Result<Vec<CardUsage>, UseCaseError> {
        let request = ListCardUsageRequest {
            book_id: scene.book_id(),
            today: TODAY,
        };
        let use_case = ListCardUsageUseCase::new(scene.desk.clone());
        Ok(use_case.handle(actor, request).await?.data)
    }

    #[tokio::test]
    async fn the_used_limit_is_everything_pending_and_the_oldest_invoice_comes_first() {
        let scene = Scene::new();
        let empty = list(&scene, &scene.owner).await.unwrap().remove(0);
        assert_eq!((empty.used, empty.available), (0, 1_000_000));
        assert_eq!(empty.invoice.period.closing_on, date!(2026 - 01 - 25));
        assert_eq!(empty.invoice.status, Some(InvoiceStatus::Open));

        scene.buy(date!(2025 - 11 - 26), 400_000).await;
        scene.buy(date!(2025 - 12 - 26), 500_000).await;
        scene.buy(date!(2026 - 11 - 26), 150_000).await;
        scene
            .store(EntryData {
                status: EntryStatus::Cancelled,
                date: date!(2025 - 06 - 01),
                amount: cents(999),
                ..scene.catalog.card_entry()
            })
            .await;
        let card = list(&scene, &scene.owner).await.unwrap().remove(0);
        assert_eq!((card.used, card.available), (1_050_000, -50_000));
        assert_eq!(card.invoice.period.closing_on, date!(2025 - 12 - 25));
        assert_eq!(card.invoice.totals.pending, 400_000);
        assert_eq!(card.invoice.status, Some(InvoiceStatus::Late));
    }

    #[tokio::test]
    async fn a_removed_card_is_out_and_another_workspace_finds_no_book() {
        let scene = Scene::new();
        scene.remove_card();
        assert!(list(&scene, &scene.owner).await.unwrap().is_empty());
        assert_eq!(status(list(&scene, &owner(Uuid::now_v7())).await), 404);
        assert_eq!(status(list(&scene, &scene.outsider).await), 404);
    }
}
