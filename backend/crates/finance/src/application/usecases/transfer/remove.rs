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
    use crate::application::usecases::transfer::scene::{Scene, code, side, status};
    use crate::enterprise::value_objects::EntryGroup;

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
}
