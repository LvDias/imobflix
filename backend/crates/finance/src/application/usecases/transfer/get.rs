use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{TransferDesk, TransferDetails};

pub struct GetTransferRequest {
    pub id: Uuid,
}

pub struct GetTransferResponse {
    pub data: TransferDetails,
}

pub struct GetTransferUseCase {
    desk: TransferDesk,
}

impl GetTransferUseCase {
    pub fn new(desk: TransferDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetTransferRequest,
    ) -> Result<GetTransferResponse, UseCaseError> {
        Ok(GetTransferResponse {
            data: self.desk.read(actor, request.id).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::transfer::scene::{Scene, side, status};
    use crate::enterprise::value_objects::EntryGroup;
    use crate::test_support::owner;

    #[tokio::test]
    async fn only_who_opens_every_book_reads_the_transfer() {
        let scene = Scene::new();
        let use_case = GetTransferUseCase::new(scene.desk.clone());
        let across = scene.transfer().await.id;
        let inside = scene.personal_money(None).await.id;
        let sender = side(&scene.personal, EntryGroup::Expense);
        let three = scene.personal_money(Some(sender)).await.id;
        for (person, expected) in [
            (&scene.owner, [200, 200, 200]),
            (&scene.both_member, [200, 200, 200]),
            (&scene.company_member, [403, 200, 403]),
            (&scene.outsider, [404, 404, 404]),
            (&owner(Uuid::now_v7()), [404, 404, 404]),
        ] {
            let mut answers = Vec::new();
            for id in [across, inside, three] {
                let read = use_case.handle(person, GetTransferRequest { id });
                answers.push(status(read.await));
            }
            assert_eq!(answers, expected);
        }
    }
}
