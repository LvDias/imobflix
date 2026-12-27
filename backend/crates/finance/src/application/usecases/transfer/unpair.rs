use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TransferDesk, TransferDetails};
use crate::application::entry_batch::EntryBatch;

pub struct UnpairTransferRequest {
    pub id: Uuid,
    pub version: String,
}

pub struct UnpairTransferResponse {
    pub data: TransferDetails,
}

pub struct UnpairTransferUseCase {
    desk: TransferDesk,
}

impl UnpairTransferUseCase {
    pub fn new(desk: TransferDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UnpairTransferRequest,
    ) -> Result<UnpairTransferResponse, UseCaseError> {
        actor.require_change()?;
        let (transfer, books) = self
            .desk
            .find_to_change(actor, request.id, &request.version)
            .await?;
        let sender = transfer.sender().ok_or_else(|| {
            UseCaseError::Refused("Este aporte não tem par no livro pessoal.".into())
        })?;
        let data = self.desk.details(actor, &transfer, &books).await?;
        let mut batch = EntryBatch::new(actor)
            .update(sender.clone(), self.desk.linked(actor, sender, None).await?);
        if transfer.expense().is_none() {
            let receiver = transfer.receiver();
            let alone = self.desk.linked(actor, receiver, None).await?;
            batch = batch.update(receiver.clone(), alone);
        }
        self.desk
            .write(transfer.id(), Some(&transfer), batch, None)
            .await?;
        Ok(UnpairTransferResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::transfer::scene::{Scene, code, side, status};
    use crate::enterprise::value_objects::EntryGroup;

    #[tokio::test]
    async fn the_entries_stay_and_only_the_link_between_the_books_goes() {
        let scene = Scene::new();
        let use_case = UnpairTransferUseCase::new(scene.desk.clone());
        let sender = side(&scene.personal, EntryGroup::Expense);
        for (transfer, still_linked) in [
            (scene.transfer().await, 0),
            (scene.personal_money(Some(sender)).await, 2),
        ] {
            let request = |version: &str| UnpairTransferRequest {
                id: transfer.id,
                version: version.into(),
            };
            for (person, version, expected) in [
                (&scene.company_member, transfer.version.as_str(), 403),
                (&scene.owner, "1", 409),
                (&scene.owner, transfer.version.as_str(), 200),
            ] {
                let result = use_case.handle(person, request(version)).await;
                assert_eq!(status(result), expected);
            }
            let sides = [&transfer.expense, &transfer.sender];
            let sides = sides.into_iter().flatten().chain([&transfer.receiver]);
            let mut linked = 0;
            for side in sides {
                let before = &side.entry.entry;
                let after = scene.stored(before.id()).unwrap();
                assert_eq!(after.data().amount, before.data().amount);
                assert_eq!(after.data().description, before.data().description);
                linked += usize::from(after.data().transfer_id == Some(transfer.id));
            }
            assert_eq!(linked, still_linked);
        }
    }

    #[tokio::test]
    async fn what_has_no_pair_in_another_book_is_refused() {
        let scene = Scene::new();
        let transfer = scene.personal_money(None).await;
        let request = UnpairTransferRequest {
            id: transfer.id,
            version: transfer.version,
        };
        let use_case = UnpairTransferUseCase::new(scene.desk.clone());
        let refused = use_case.handle(&scene.owner, request).await;
        assert_eq!(code(refused), Some("refused"));
    }
}
