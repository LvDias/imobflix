use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{NewEntry, NewSide, Part, TransferDesk, TransferDetails, ensure_different_books};
use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::Transfer;
use crate::enterprise::value_objects::{Amount, EntryStatus, PaymentMethod};

pub struct RegisterTransferRequest {
    pub action_id: Uuid,
    pub date: Date,
    pub amount: Amount,
    pub status: EntryStatus,
    pub description: String,
    pub sender: NewSide,
    pub receiver: NewSide,
}

pub struct RegisterTransferResponse {
    pub data: TransferDetails,
}

pub struct RegisterTransferUseCase {
    desk: TransferDesk,
}

impl RegisterTransferUseCase {
    pub fn new(desk: TransferDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterTransferRequest,
    ) -> Result<RegisterTransferResponse, UseCaseError> {
        actor.require_change()?;
        let (sender, receiver) = (request.sender, request.receiver);
        self.desk.book_access.open(actor, sender.book_id).await?;
        self.desk.book_access.open(actor, receiver.book_id).await?;
        let action = Action::new(actor, "transfer.register", request.action_id);
        let registered = self.desk.transfer_repository.registered_by(&action);
        let id = match registered.await? {
            Some(id) => id,
            None => {
                ensure_different_books(sender.book_id, receiver.book_id)?;
                let id = Uuid::now_v7();
                let new = NewEntry {
                    transfer_id: id,
                    date: request.date,
                    amount: request.amount,
                    status: request.status,
                    payment_method: PaymentMethod::Transfer,
                    description: request.description,
                };
                let catalog = self.desk.catalog(actor, sender.book_id).await?;
                let sent = new.build(Part::Sender, &catalog, sender.fields, None)?;
                Part::Sender.ensure_group(&sent, &Transfer::SENDER_GROUPS)?;
                let catalog = self.desk.catalog(actor, receiver.book_id).await?;
                let received = new.build(Part::Receiver, &catalog, receiver.fields, None)?;
                Part::Receiver.ensure_group(&received, &Transfer::RECEIVER_GROUPS)?;
                let batch = EntryBatch::new(actor).create([sent, received]);
                self.desk.write(id, None, batch, Some(&action)).await?
            }
        };
        Ok(RegisterTransferResponse {
            data: self.desk.read(actor, id).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::transfer::scene::{Scene, field, side, status};
    use crate::enterprise::entities::EntryData;
    use crate::enterprise::value_objects::{EntryGroup, EntryOrigin};

    #[tokio::test]
    async fn one_action_creates_both_sides_alike() {
        let scene = Scene::new();
        let transfer = scene.transfer().await;
        let sender = transfer.sender.unwrap();
        assert_eq!(sender.book.name(), "Empresa");
        assert_eq!(transfer.receiver.book.name(), "Pessoal");
        assert_eq!(transfer.expense, None);
        let [sent, received] = [sender.entry.entry, transfer.receiver.entry.entry];
        assert_eq!(sent.group(), EntryGroup::Withdrawal);
        assert_eq!(received.group(), EntryGroup::Income);
        let same = EntryData {
            category_id: sent.data().category_id,
            ..received.data().clone()
        };
        assert!(*sent.data() == same);
        assert_eq!(sent.data().origin, EntryOrigin::Transfer);
        assert_eq!(sent.data().transfer_id, Some(transfer.id));
        assert_eq!(scene.entries.events().len(), 2);
    }

    #[tokio::test]
    async fn each_side_takes_only_its_groups() {
        let scene = Scene::new();
        for sent in EntryGroup::ALL {
            for received in EntryGroup::ALL {
                let sender = side(&scene.company, *sent);
                let receiver = side(&scene.personal, *received);
                let expected = if !Transfer::SENDER_GROUPS.contains(sent) {
                    Some("sender.category")
                } else if !Transfer::RECEIVER_GROUPS.contains(received) {
                    Some("receiver.category")
                } else {
                    None
                };
                let before = scene.entries.entries().len();
                let result = scene.register(sender, receiver).await;
                assert_eq!(field(result).as_deref(), expected, "{sent:?} {received:?}");
                let created = scene.entries.entries().len() - before;
                assert_eq!(created, if expected.is_none() { 2 } else { 0 });
            }
        }
    }

    #[tokio::test]
    async fn the_books_differ_and_each_choice_belongs_to_its_book() {
        let scene = Scene::new();
        let sender = side(&scene.company, EntryGroup::Withdrawal);
        let receiver = side(&scene.personal, EntryGroup::Income);
        let same = side(&scene.company, EntryGroup::Income);
        assert_eq!(
            field(scene.register(sender, same).await).as_deref(),
            Some("book")
        );
        let mut foreign = receiver;
        foreign.fields.account_id = Some(scene.company.account);
        assert_eq!(
            field(scene.register(sender, foreign).await).as_deref(),
            Some("receiver.account")
        );
        let mut foreign = sender;
        foreign.fields.subcategory_id = Some(scene.personal.subcategory);
        assert_eq!(
            field(scene.register(foreign, receiver).await).as_deref(),
            Some("sender.subcategory")
        );
        assert!(scene.entries.entries().is_empty());
    }

    #[tokio::test]
    async fn needs_both_books_open_in_either_direction() {
        let scene = Scene::new();
        let use_case = RegisterTransferUseCase::new(scene.desk.clone());
        for (sender, receiver) in [
            (&scene.company, &scene.personal),
            (&scene.personal, &scene.company),
        ] {
            let request = || {
                scene.request(
                    side(sender, EntryGroup::Expense),
                    side(receiver, EntryGroup::Contribution),
                )
            };
            let refused = use_case.handle(&scene.company_member, request()).await;
            assert_eq!(status(refused), 404);
            let accepted = use_case.handle(&scene.both_member, request()).await;
            assert_eq!(status(accepted), 200);
        }
        assert_eq!(scene.entries.entries().len(), 4);
    }

    #[tokio::test]
    async fn a_repeated_action_returns_the_same_transfer_even_with_other_fields() {
        let scene = Scene::new();
        let use_case = RegisterTransferUseCase::new(scene.desk.clone());
        let action_id = Uuid::now_v7();
        let request = |receiver| RegisterTransferRequest {
            action_id,
            ..scene.request(side(&scene.company, EntryGroup::Withdrawal), receiver)
        };
        let good = side(&scene.personal, EntryGroup::Income);
        let bad = side(&scene.personal, EntryGroup::Expense);
        let first = use_case.handle(&scene.owner, request(good)).await.unwrap();
        let again = use_case.handle(&scene.owner, request(bad)).await.unwrap();
        assert_eq!(first.data, again.data);
        assert_eq!(scene.entries.entries().len(), 2);
    }
}
