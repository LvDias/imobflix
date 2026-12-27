use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{InvoiceDesk, PaymentDetails, card_of, ensure_active};

pub struct UndoPaymentRequest {
    pub book_id: Uuid,
    pub card_id: Uuid,
    pub payment_id: Uuid,
}

pub struct UndoPaymentResponse {
    pub data: PaymentDetails,
}

pub struct UndoPaymentUseCase {
    desk: InvoiceDesk,
}

impl UndoPaymentUseCase {
    pub fn new(desk: InvoiceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UndoPaymentRequest,
    ) -> Result<UndoPaymentResponse, UseCaseError> {
        actor.require_change()?;
        let catalog = self.desk.catalog(actor, request.book_id).await?;
        let card = card_of(&catalog, request.card_id)?;
        let data = self
            .desk
            .payment(&catalog, card, request.payment_id)
            .await?;
        ensure_active(
            card,
            "Este cartão foi excluído. O pagamento da fatura não pode ser desfeito.",
        )?;
        self.desk
            .invoice_repository
            .undo(actor, card, &data.payment)
            .await?;
        Ok(UndoPaymentResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::invoice::scene::{Scene, status};
    use crate::test_support::owner;

    #[tokio::test]
    async fn undoing_returns_exactly_those_entries_once() {
        let scene = Scene::new();
        let closing = date!(2025 - 12 - 25);
        let bought = scene.buy(closing, 100).await;
        let id = scene.pay(closing, 100).await.unwrap().payment.id;
        for actor in [&owner(Uuid::now_v7()), &scene.outsider] {
            assert_eq!(status(scene.undo_as(actor, id).await), 404);
        }
        let undone = scene.undo(id).await.unwrap();
        assert_eq!(undone.payment.entry_count, 1);
        assert!(scene.stored(bought.id()).data() == bought.data());
        assert!(scene.invoice(closing).await.unwrap().payments.is_empty());
        assert_eq!(scene.invoices.events()[1].payload["action"], "deleted");
        assert_eq!(status(scene.undo(id).await), 404);
        assert_eq!(scene.pay(closing, 100).await.unwrap().payment.total, 100);
    }

    #[tokio::test]
    async fn a_payment_on_a_removed_card_stays() {
        let scene = Scene::new();
        let closing = date!(2025 - 12 - 25);
        scene.buy(closing, 100).await;
        let id = scene.pay(closing, 100).await.unwrap().payment.id;
        scene.remove_card();
        assert_eq!(status(scene.undo(id).await), 409);
        assert_eq!(scene.invoice(closing).await.unwrap().payments.len(), 1);
    }
}
