use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{EntryInvoice, InvoiceDesk, ensure_active};
use crate::application::invoice_change::{EntryMove, moved};

pub struct MoveEntryRequest {
    pub book_id: Uuid,
    pub entry_id: Uuid,
    pub closing_on: Date,
}

pub struct MoveEntryResponse {
    pub data: EntryInvoice,
}

pub struct MoveEntryUseCase {
    desk: InvoiceDesk,
}

impl MoveEntryUseCase {
    pub fn new(desk: InvoiceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: MoveEntryRequest,
    ) -> Result<MoveEntryResponse, UseCaseError> {
        actor.require_change()?;
        let mut place = self
            .desk
            .place(actor, request.book_id, request.entry_id)
            .await?;
        if place.has_hidden_side {
            return Err(UseCaseError::Forbidden);
        }
        if place.entry.data().invoice_payment_id.is_some() {
            return Err(UseCaseError::Refused(
                "Esta fatura está paga. Desfaça o pagamento para alterar.".into(),
            ));
        }
        ensure_active(&place.card, "Este cartão foi excluído.")?;
        if request.closing_on == place.current.closing_on {
            return Ok(MoveEntryResponse {
                data: place.invoice(),
            });
        }
        let target = place
            .choices
            .into_iter()
            .find(|choice| choice.closing_on == request.closing_on)
            .ok_or_else(|| {
                UseCaseError::validation("closing_on", "Escolha a fatura anterior ou a próxima.")
            })?;
        let change = EntryMove {
            event: moved(actor, &place.entry, &place.current, &target)?,
            billed_before: place.billed_on,
            billed_on: target.nearest_day_to(place.entry.data().date),
            card: place.card.clone(),
            entry: place.entry.clone(),
        };
        self.desk.invoice_repository.move_entry(&change).await?;
        place.current = target;
        Ok(MoveEntryResponse {
            data: place.invoice(),
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::*;
    use crate::application::usecases::invoice::scene::{Scene, closings, field, status};
    use crate::enterprise::entities::EntryData;
    use crate::test_support::card;

    const NOVEMBER: Date = date!(2025 - 11 - 25);
    const DECEMBER: Date = date!(2025 - 12 - 25);
    const JANUARY: Date = date!(2026 - 01 - 25);

    async fn total(scene: &Scene, closing_on: Date) -> i64 {
        let invoice = scene.invoice(closing_on).await.unwrap();
        invoice.summary.totals.pending
    }

    #[tokio::test]
    async fn an_entry_goes_to_the_next_invoice_or_the_one_before_and_keeps_its_date() {
        let scene = Scene::new();
        let bought = scene.buy(date!(2025 - 12 - 12), 100).await;
        let found = scene.move_entry(bought.id(), JANUARY).await.unwrap();
        assert_eq!(closings(&found), (Some(DECEMBER), JANUARY, None));
        assert_eq!(
            (total(&scene, DECEMBER).await, total(&scene, JANUARY).await),
            (0, 100)
        );
        let found = scene.move_entry(bought.id(), NOVEMBER).await.unwrap();
        assert_eq!(closings(&found), (None, NOVEMBER, Some(DECEMBER)));
        assert_eq!(total(&scene, NOVEMBER).await, 100);
        assert!(scene.stored(bought.id()) == bought);
        assert_eq!(
            scene.invoices.events()[0].payload["changes"],
            json!({ "invoice_closing_on": ["2025-12-25", "2026-01-25"] })
        );

        scene.move_entry(bought.id(), NOVEMBER).await.unwrap();
        assert_eq!(scene.invoices.events().len(), 2);
        let too_far = scene.move_entry(bought.id(), date!(2026 - 02 - 25)).await;
        assert_eq!(field(too_far).as_deref(), Some("closing_on"));
        scene.move_entry(bought.id(), DECEMBER).await.unwrap();
        assert_eq!(total(&scene, DECEMBER).await, 100);
    }

    #[tokio::test]
    async fn another_date_or_card_forgets_the_move() {
        let scene = Scene::new();
        let bought = scene.buy(date!(2025 - 12 - 12), 100).await;
        scene.move_entry(bought.id(), JANUARY).await.unwrap();
        let data = EntryData {
            date: date!(2025 - 10 - 01),
            ..bought.data().clone()
        };
        scene.change(&bought, data).await;
        let found = scene.entry_invoice(&scene.owner, bought.id()).await;
        assert_eq!(found.unwrap().current.closing_on, date!(2025 - 10 - 25));
        let changed = scene.stored(bought.id());
        scene.change(&changed, bought.data().clone()).await;
        let found = scene.entry_invoice(&scene.owner, bought.id()).await;
        assert_eq!(found.unwrap().current.closing_on, DECEMBER);
    }

    #[tokio::test]
    async fn new_days_of_the_card_keep_what_was_moved_to_a_closed_invoice() {
        let scene = Scene::new();
        let bought = scene.buy(date!(2026 - 01 - 10), 100).await;
        scene.move_entry(bought.id(), DECEMBER).await.unwrap();
        for (closing, due) in [(5, 12), (20, 27), (28, 5)] {
            let days = card("Cartão", 1_000_000, closing, due);
            scene.change_card(days, Some(date!(2026 - 01 - 14)));
            assert_eq!(total(&scene, DECEMBER).await, 100);
        }
    }

    #[tokio::test]
    async fn a_paid_one_a_removed_card_and_a_hidden_transfer_do_not_move() {
        let scene = Scene::new();
        let paired = scene.paired_purchase().await;
        let hidden = scene.move_as(&scene.member, paired.id(), JANUARY).await;
        assert_eq!(status(hidden), 403);
        let found = scene.entry_invoice(&scene.member, paired.id()).await;
        assert_eq!(closings(&found.unwrap()), (None, DECEMBER, None));
        assert_eq!(
            status(scene.move_as(&scene.outsider, paired.id(), JANUARY).await),
            404
        );
        scene
            .pay(DECEMBER, paired.data().amount.cents())
            .await
            .unwrap();
        assert_eq!(status(scene.move_entry(paired.id(), JANUARY).await), 409);

        let scene = Scene::new();
        let bought = scene.buy(date!(2025 - 12 - 12), 100).await;
        scene.remove_card();
        assert_eq!(status(scene.move_entry(bought.id(), JANUARY).await), 409);
        assert!(scene.invoices.events().is_empty());
    }
}
