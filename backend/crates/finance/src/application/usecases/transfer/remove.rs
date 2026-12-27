use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TransferDesk, TransferDetails, ensure_controlled_here};
use crate::application::entry_batch::EntryBatch;

pub struct RemoveTransferRequest {
    pub id: Uuid,
    pub version: String,
}

pub struct RemoveTransferResponse {
    pub data: TransferDetails,
}

pub struct RemoveTransferUseCase {
    desk: TransferDesk,
}

impl RemoveTransferUseCase {
    pub fn new(desk: TransferDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveTransferRequest,
    ) -> Result<RemoveTransferResponse, UseCaseError> {
        actor.require_change()?;
        let (transfer, books) = self
            .desk
            .find_to_change(actor, request.id, &request.version)
            .await?;
        ensure_controlled_here(&transfer)?;
        let data = self.desk.details(actor, &transfer, &books).await?;
        let batch = transfer
            .entries()
            .cloned()
            .fold(EntryBatch::new(actor), EntryBatch::remove);
        self.desk
            .write(transfer.id(), Some(&transfer), batch, None)
            .await?;
        Ok(RemoveTransferResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::transfer::pair::{PairEntriesRequest, PairEntriesUseCase};
    use crate::application::usecases::transfer::scene::{Scene, chosen, code, side, status};
    use crate::enterprise::entities::EntryData;
    use crate::enterprise::value_objects::{EntryGroup, EntryOrigin, EntryStatus};

    #[tokio::test]
    async fn every_entry_goes_together_and_only_with_the_version_on_the_screen() {
        let scene = Scene::new();
        let use_case = RemoveTransferUseCase::new(scene.desk.clone());
        let sender = side(&scene.personal, EntryGroup::Expense);
        for transfer in [
            scene.transfer().await,
            scene.personal_money(None).await,
            scene.personal_money(Some(sender)).await,
        ] {
            let request = |version: &str| RemoveTransferRequest {
                id: transfer.id,
                version: version.into(),
            };
            let stale = use_case.handle(&scene.owner, request("1")).await;
            assert_eq!(code(stale), Some("conflict"));
            let outsider = use_case.handle(&scene.outsider, request(&transfer.version));
            assert_eq!(status(outsider.await), 404);
            if transfer.sender.is_some() {
                let one_book = use_case.handle(&scene.company_member, request(&transfer.version));
                assert_eq!(status(one_book.await), 403);
            }
            let removed = use_case.handle(&scene.owner, request(&transfer.version));
            assert_eq!(removed.await.unwrap().data, transfer);
            let again = use_case.handle(&scene.owner, request(&transfer.version));
            assert_eq!(status(again.await), 404);
        }
        assert!(scene.entries.entries().is_empty());
    }

    #[tokio::test]
    async fn a_side_from_a_charge_or_a_paid_invoice_keeps_the_transfer() {
        let scene = Scene::new();
        let charge = EntryData {
            origin: EntryOrigin::Charge(Uuid::now_v7()),
            ..scene.personal.entry(EntryGroup::Expense)
        };
        let paid_in_the_invoice = EntryData {
            status: EntryStatus::Settled,
            invoice_payment_id: Some(Uuid::now_v7()),
            ..scene.personal.card_entry()
        };
        for data in [charge, paid_in_the_invoice] {
            let sent = scene.store(&scene.personal, data).await;
            let received = scene.company.entry(EntryGroup::Contribution);
            let received = scene.store(&scene.company, received).await;
            let entries = [chosen(&sent), chosen(&received)];
            let paired = PairEntriesUseCase::new(scene.desk.clone())
                .handle(&scene.owner, PairEntriesRequest { entries })
                .await
                .unwrap()
                .data;
            let before = scene.entries.entries();
            let request = RemoveTransferRequest {
                id: paired.id,
                version: paired.version,
            };
            let use_case = RemoveTransferUseCase::new(scene.desk.clone());
            let refused = use_case.handle(&scene.owner, request).await;
            assert_eq!(code(refused), Some("refused"));
            assert!(scene.entries.entries() == before);
        }
    }
}
