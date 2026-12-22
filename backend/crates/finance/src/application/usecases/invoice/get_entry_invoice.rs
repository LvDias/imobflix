use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{EntryInvoice, InvoiceDesk};

pub struct GetEntryInvoiceRequest {
    pub book_id: Uuid,
    pub entry_id: Uuid,
}

pub struct GetEntryInvoiceResponse {
    pub data: EntryInvoice,
}

pub struct GetEntryInvoiceUseCase {
    desk: InvoiceDesk,
}

impl GetEntryInvoiceUseCase {
    pub fn new(desk: InvoiceDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetEntryInvoiceRequest,
    ) -> Result<GetEntryInvoiceResponse, UseCaseError> {
        let place = self
            .desk
            .place(actor, request.book_id, request.entry_id)
            .await?;
        Ok(GetEntryInvoiceResponse {
            data: place.invoice(),
        })
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::invoice::scene::{Scene, closings, status};
    use crate::enterprise::value_objects::EntryGroup;

    #[tokio::test]
    async fn an_entry_says_its_invoice_and_where_it_can_go() {
        let scene = Scene::new();
        let bought = scene.buy(date!(2025 - 12 - 12), 100).await;
        let [november, december, january] = [
            date!(2025 - 11 - 25),
            date!(2025 - 12 - 25),
            date!(2026 - 01 - 25),
        ];
        let found = scene.entry_invoice(&scene.owner, bought.id()).await;
        assert_eq!(
            closings(&found.unwrap()),
            (Some(november), december, Some(january))
        );
        scene.pay(december, 100).await.unwrap();
        let found = scene.entry_invoice(&scene.owner, bought.id()).await;
        assert_eq!(closings(&found.unwrap()), (None, december, None));
    }

    #[tokio::test]
    async fn only_a_card_entry_of_a_book_the_person_opens_has_an_invoice() {
        let scene = Scene::new();
        let plain = scene.store(scene.catalog.entry(EntryGroup::Expense)).await;
        let bought = scene.buy(date!(2025 - 12 - 12), 100).await;
        for (actor, id) in [
            (&scene.owner, plain.id()),
            (&scene.owner, Uuid::now_v7()),
            (&scene.outsider, bought.id()),
        ] {
            assert_eq!(status(scene.entry_invoice(actor, id).await), 404);
        }
    }
}
