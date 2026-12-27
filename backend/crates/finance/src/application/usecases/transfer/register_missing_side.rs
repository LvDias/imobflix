use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{
    EntryToPair, NewEntry, NewSide, Part, TransferDesk, TransferDetails, ensure_different_books,
};
use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::Transfer;
use crate::enterprise::value_objects::PaymentMethod;

pub struct RegisterMissingSideRequest {
    pub action_id: Uuid,
    pub entry: EntryToPair,
    pub side: NewSide,
    pub description: String,
}

pub struct RegisterMissingSideResponse {
    pub data: TransferDetails,
}

pub struct RegisterMissingSideUseCase {
    desk: TransferDesk,
}

impl RegisterMissingSideUseCase {
    pub fn new(desk: TransferDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterMissingSideRequest,
    ) -> Result<RegisterMissingSideResponse, UseCaseError> {
        actor.require_change()?;
        let access = &self.desk.book_access;
        access.open(actor, request.entry.book_id).await?;
        access.open(actor, request.side.book_id).await?;
        let action = Action::new(actor, "transfer.missing_side", request.action_id);
        let registered = self.desk.transfer_repository.registered_by(&action);
        let id = match registered.await? {
            Some(id) => id,
            None => self.create(actor, request, &action).await?,
        };
        Ok(RegisterMissingSideResponse {
            data: self.desk.read(actor, id).await?,
        })
    }

    async fn create(
        &self,
        actor: &Actor,
        request: RegisterMissingSideRequest,
        action: &Action,
    ) -> Result<Uuid, UseCaseError> {
        ensure_different_books(request.entry.book_id, request.side.book_id)?;
        let found = self.desk.unpaired(actor, request.entry).await?;
        let entry = found.entry;
        let (part, groups) = if Transfer::SENDER_GROUPS.contains(&entry.group()) {
            (Part::Receiver, Transfer::RECEIVER_GROUPS)
        } else if Transfer::RECEIVER_GROUPS.contains(&entry.group()) {
            (Part::Sender, Transfer::SENDER_GROUPS)
        } else {
            return Err(UseCaseError::validation(
                "entry",
                "Investimento e Resgate não têm outro lado.",
            ));
        };
        let id = found
            .transfer
            .as_ref()
            .map_or_else(Uuid::now_v7, Transfer::id);
        let new = NewEntry {
            transfer_id: id,
            date: entry.data().date,
            amount: entry.data().amount,
            status: entry.data().status,
            payment_method: PaymentMethod::Transfer,
            description: request.description,
        };
        let catalog = self.desk.catalog(actor, request.side.book_id).await?;
        let created = new.build(part, &catalog, request.side.fields, None)?;
        part.ensure_group(&created, &groups)?;
        let linked = self.desk.linked(actor, &entry, Some(id)).await?;
        let batch = EntryBatch::new(actor)
            .create([created])
            .update(entry, linked);
        self.desk
            .write(id, found.transfer.as_ref(), batch, Some(action))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::transfer::scene::{Scene, chosen, code, field, side, status};
    use crate::enterprise::entities::{Entry, EntryData};
    use crate::enterprise::value_objects::{EntryGroup, EntryStatus};

    fn request(entry: &Entry, side: NewSide) -> RegisterMissingSideRequest {
        RegisterMissingSideRequest {
            action_id: Uuid::now_v7(),
            entry: chosen(entry),
            side,
            description: "O lado que faltava".into(),
        }
    }

    #[tokio::test]
    async fn the_new_side_takes_date_amount_and_status_and_only_a_group_that_fits() {
        let scene = Scene::new();
        let use_case = RegisterMissingSideUseCase::new(scene.desk.clone());
        for group in EntryGroup::ALL {
            for other in EntryGroup::ALL {
                let data = EntryData {
                    status: EntryStatus::Settled,
                    ..scene.company.entry(*group)
                };
                let entry = scene.store(&scene.company, data).await;
                let new = side(&scene.personal, *other);
                let result = use_case.handle(&scene.owner, request(&entry, new)).await;
                let expected = if Transfer::SENDER_GROUPS.contains(group) {
                    (!Transfer::RECEIVER_GROUPS.contains(other)).then_some("receiver.category")
                } else if Transfer::RECEIVER_GROUPS.contains(group) {
                    (!Transfer::SENDER_GROUPS.contains(other)).then_some("sender.category")
                } else {
                    Some("entry")
                };
                let Ok(response) = result else {
                    assert_eq!(field(result).as_deref(), expected, "{group:?} {other:?}");
                    continue;
                };
                assert_eq!(expected, None);
                let transfer = response.data;
                let sender = transfer.sender.unwrap().entry.entry;
                let receiver = transfer.receiver.entry.entry;
                assert_eq!(sender.data().date, receiver.data().date);
                assert_eq!(sender.data().amount, receiver.data().amount);
                assert_eq!(sender.data().status, receiver.data().status);
                assert!([sender.id(), receiver.id()].contains(&entry.id()));
            }
        }
    }

    #[tokio::test]
    async fn completes_a_contribution_of_personal_money_once() {
        let scene = Scene::new();
        let use_case = RegisterMissingSideUseCase::new(scene.desk.clone());
        let paid = scene.personal_money(None).await;
        let received = paid.receiver.entry.entry;
        let new = side(&scene.personal, EntryGroup::Expense);
        let action_id = Uuid::now_v7();
        let again = || RegisterMissingSideRequest {
            action_id,
            ..request(&received, new)
        };
        let first = use_case.handle(&scene.owner, again()).await.unwrap().data;
        let second = use_case.handle(&scene.owner, again()).await.unwrap().data;
        assert_eq!(first, second);
        assert_eq!(first.id, paid.id);
        assert_eq!(scene.entries.entries().len(), 3);
        let another = use_case.handle(&scene.owner, request(&received, new)).await;
        assert_eq!(code(another), Some("refused"));
    }

    #[tokio::test]
    async fn needs_both_books_open_and_two_different_ones() {
        let scene = Scene::new();
        let use_case = RegisterMissingSideUseCase::new(scene.desk.clone());
        let entry = scene.company.entry(EntryGroup::Withdrawal);
        let entry = scene.store(&scene.company, entry).await;
        let new = side(&scene.personal, EntryGroup::Income);
        let refused = use_case.handle(&scene.company_member, request(&entry, new));
        assert_eq!(status(refused.await), 404);
        let same = side(&scene.company, EntryGroup::Income);
        let refused = use_case.handle(&scene.owner, request(&entry, same)).await;
        assert_eq!(field(refused).as_deref(), Some("book"));
        assert_eq!(scene.entries.entries().len(), 1);
    }
}
