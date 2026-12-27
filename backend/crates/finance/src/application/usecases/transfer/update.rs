use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{Part, SideFields, TransferDesk, TransferDetails, ensure_controlled_here};
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{Entry, EntryData, Transfer};
use crate::enterprise::value_objects::{Amount, EntryGroup, EntryStatus};

pub struct ChangedSide {
    pub fields: SideFields,
    pub description: String,
    pub note: Option<String>,
}

pub struct UpdateTransferRequest {
    pub id: Uuid,
    pub version: String,
    pub date: Date,
    pub amount: Amount,
    pub status: EntryStatus,
    pub sender: Option<ChangedSide>,
    pub receiver: ChangedSide,
    pub expense: Option<ChangedSide>,
}

pub struct UpdateTransferResponse {
    pub data: TransferDetails,
}

pub struct UpdateTransferUseCase {
    desk: TransferDesk,
}

impl UpdateTransferUseCase {
    pub fn new(desk: TransferDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateTransferRequest,
    ) -> Result<UpdateTransferResponse, UseCaseError> {
        actor.require_change()?;
        let (transfer, _) = self
            .desk
            .find_to_change(actor, request.id, &request.version)
            .await?;
        ensure_controlled_here(&transfer)?;
        let receiver_groups: &[EntryGroup] = if transfer.expense().is_some() {
            &[EntryGroup::Contribution]
        } else {
            &Transfer::RECEIVER_GROUPS
        };
        let mut batch = EntryBatch::new(actor);
        for (part, entry, side, groups) in [
            (
                Part::Sender,
                transfer.sender(),
                request.sender,
                &Transfer::SENDER_GROUPS[..],
            ),
            (
                Part::Receiver,
                Some(transfer.receiver()),
                Some(request.receiver),
                receiver_groups,
            ),
            (
                Part::Expense,
                transfer.expense(),
                request.expense,
                &[EntryGroup::Expense],
            ),
        ] {
            let (entry, side) = match (entry, side) {
                (Some(entry), Some(side)) => (entry, side),
                (None, None) => continue,
                _ => {
                    return Err(UseCaseError::validation(
                        &part.field("category"),
                        "Informe os mesmos lados que a transferência tem.",
                    ));
                }
            };
            let waits_for_its_invoice =
                entry.data().card_id.is_some() && request.status == EntryStatus::Settled;
            let status = if waits_for_its_invoice {
                EntryStatus::Pending
            } else {
                request.status
            };
            let data = EntryData {
                date: request.date,
                amount: request.amount,
                status,
                description: side.description,
                category_id: side.fields.category_id,
                subcategory_id: side.fields.subcategory_id,
                account_id: side.fields.account_id,
                note: side.note,
                ..entry.data().clone()
            };
            let after = self.changed(actor, part, entry, data).await?;
            part.ensure_group(&after, groups)?;
            batch = batch.update(entry.clone(), after);
        }
        let id = self
            .desk
            .write(transfer.id(), Some(&transfer), batch, None)
            .await?;
        Ok(UpdateTransferResponse {
            data: self.desk.read(actor, id).await?,
        })
    }

    async fn changed(
        &self,
        actor: &Actor,
        part: Part,
        entry: &Entry,
        data: EntryData,
    ) -> Result<Entry, UseCaseError> {
        let catalog = self.desk.catalog(actor, entry.book_id()).await?;
        entry
            .changed(&catalog, entry.version(), data)
            .map_err(|error| part.name(error))
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::application::usecases::transfer::pair::{PairEntriesRequest, PairEntriesUseCase};
    use crate::application::usecases::transfer::scene::{Scene, chosen, code, field, side, status};
    use crate::application::usecases::transfer::{TransferDetails, TransferSide};
    use crate::enterprise::value_objects::{EntryOrigin, PaymentMethod};
    use crate::test_support::cents;

    fn same(side: &TransferSide) -> ChangedSide {
        let data = side.entry.entry.data();
        ChangedSide {
            fields: SideFields {
                category_id: data.category_id,
                subcategory_id: data.subcategory_id,
                account_id: data.account_id,
            },
            description: data.description.clone(),
            note: data.note.clone(),
        }
    }

    fn request(transfer: &TransferDetails) -> UpdateTransferRequest {
        UpdateTransferRequest {
            id: transfer.id,
            version: transfer.version.clone(),
            date: date!(2026 - 02 - 01),
            amount: cents(777),
            status: EntryStatus::Pending,
            sender: transfer.sender.as_ref().map(same),
            receiver: same(&transfer.receiver),
            expense: transfer.expense.as_ref().map(same),
        }
    }

    #[tokio::test]
    async fn date_amount_and_status_change_in_every_entry() {
        let scene = Scene::new();
        let use_case = UpdateTransferUseCase::new(scene.desk.clone());
        let sender = side(&scene.personal, EntryGroup::Expense);
        for (transfer, count) in [
            (scene.transfer().await, 2),
            (scene.personal_money(None).await, 2),
            (scene.personal_money(Some(sender)).await, 3),
        ] {
            let request = UpdateTransferRequest {
                receiver: ChangedSide {
                    description: "Outra descrição".into(),
                    ..same(&transfer.receiver)
                },
                ..request(&transfer)
            };
            let saved = use_case.handle(&scene.owner, request).await.unwrap().data;
            assert_ne!(saved.version, transfer.version);
            let mut entries = scene.entries.entries();
            entries.retain(|entry| entry.data().transfer_id == Some(transfer.id));
            assert_eq!(entries.len(), usize::try_from(count).unwrap());
            for entry in entries {
                let data = entry.data();
                assert_eq!(data.date, date!(2026 - 02 - 01));
                assert_eq!(data.amount.cents(), 777);
                assert_eq!(data.status, EntryStatus::Pending);
                let is_receiver = entry.id() == transfer.receiver.entry.entry.id();
                assert_eq!(data.description == "Outra descrição", is_receiver);
            }
        }
    }

    #[tokio::test]
    async fn who_opens_only_one_book_changes_nothing() {
        let scene = Scene::new();
        let use_case = UpdateTransferUseCase::new(scene.desk.clone());
        let transfer = scene.transfer().await;
        let before = scene.entries.entries();
        for (person, expected) in [(&scene.company_member, 403), (&scene.outsider, 404)] {
            let refused = use_case.handle(person, request(&transfer)).await;
            assert_eq!(status(refused), expected);
        }
        assert!(scene.entries.entries() == before);
        let saved = use_case.handle(&scene.both_member, request(&transfer));
        assert_eq!(status(saved.await), 200);
    }

    #[tokio::test]
    async fn a_stale_version_an_accepted_group_or_a_missing_side_is_refused() {
        let scene = Scene::new();
        let use_case = UpdateTransferUseCase::new(scene.desk.clone());
        let transfer = scene.transfer().await;
        let stale = UpdateTransferRequest {
            version: "1".into(),
            ..request(&transfer)
        };
        let refused = use_case.handle(&scene.owner, stale).await;
        assert_eq!(code(refused), Some("conflict"));

        let mut wrong = request(&transfer);
        wrong.receiver.fields.category_id = scene.personal.category(EntryGroup::Redemption);
        let refused = use_case.handle(&scene.owner, wrong).await;
        assert_eq!(field(refused).as_deref(), Some("receiver.category"));

        let without = UpdateTransferRequest {
            sender: None,
            ..request(&transfer)
        };
        let refused = use_case.handle(&scene.owner, without).await;
        assert_eq!(field(refused).as_deref(), Some("sender.category"));

        let paid = scene.personal_money(None).await;
        let mut income = request(&paid);
        income.receiver.fields.category_id = scene.company.category(EntryGroup::Income);
        let refused = use_case.handle(&scene.owner, income).await;
        assert_eq!(field(refused).as_deref(), Some("receiver.category"));
    }

    #[tokio::test]
    async fn a_paired_entry_keeps_its_card_and_one_controlled_elsewhere_blocks_the_change() {
        let scene = Scene::new();
        let use_case = UpdateTransferUseCase::new(scene.desk.clone());
        let pair = PairEntriesUseCase::new(scene.desk.clone());
        let charge = EntryData {
            origin: EntryOrigin::Charge(Uuid::now_v7()),
            ..scene.personal.entry(EntryGroup::Expense)
        };
        for (data, expected) in [
            (scene.personal.card_entry(), None),
            (charge, Some("refused")),
        ] {
            let sent = scene.store(&scene.personal, data).await;
            let data = EntryData {
                status: EntryStatus::Settled,
                ..scene.company.entry(EntryGroup::Contribution)
            };
            let received = scene.store(&scene.company, data).await;
            let entries = [chosen(&sent), chosen(&received)];
            let paired = pair.handle(&scene.owner, PairEntriesRequest { entries });
            let transfer = paired.await.unwrap().data;
            let settled = UpdateTransferRequest {
                status: EntryStatus::Settled,
                ..request(&transfer)
            };
            let result = use_case.handle(&scene.owner, settled).await;
            assert_eq!(code(result), expected);
            let received = scene.stored(received.id()).unwrap();
            assert_eq!(received.data().status, EntryStatus::Settled);
        }
        let entries = scene.entries.entries();
        let card = entries
            .iter()
            .find(|entry| entry.data().card_id.is_some())
            .unwrap();
        assert_eq!(card.data().payment_method, PaymentMethod::CreditCard);
        assert_eq!(card.data().amount.cents(), 777);
        assert_eq!(card.data().status, EntryStatus::Pending);
    }
}
