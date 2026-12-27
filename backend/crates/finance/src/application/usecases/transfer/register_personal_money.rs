use shared_kernel::{Actor, UseCaseError};
use time::Date;
use uuid::Uuid;

use super::{NewEntry, NewSide, Part, SideFields, TransferDesk, TransferDetails};
use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::{Book, Transfer};
use crate::enterprise::value_objects::{Amount, BookKind, EntryGroup, EntryStatus, PaymentMethod};

pub struct RegisterPersonalMoneyRequest {
    pub action_id: Uuid,
    pub book_id: Uuid,
    pub date: Date,
    pub amount: Amount,
    pub status: EntryStatus,
    pub description: String,
    pub note: Option<String>,
    pub expense: SideFields,
    pub receiver: SideFields,
    pub sender: Option<NewSide>,
}

pub struct RegisterPersonalMoneyResponse {
    pub data: TransferDetails,
}

pub struct RegisterPersonalMoneyUseCase {
    desk: TransferDesk,
}

impl RegisterPersonalMoneyUseCase {
    pub fn new(desk: TransferDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterPersonalMoneyRequest,
    ) -> Result<RegisterPersonalMoneyResponse, UseCaseError> {
        actor.require_change()?;
        let access = &self.desk.book_access;
        let company = access.open(actor, request.book_id).await?;
        let personal = match request.sender {
            Some(side) => Some((access.open(actor, side.book_id).await?, side.fields)),
            None => None,
        };
        let action = Action::new(actor, "transfer.personal_money", request.action_id);
        let registered = self.desk.transfer_repository.registered_by(&action);
        let id = match registered.await? {
            Some(id) => id,
            None => {
                self.create(actor, request, &company, personal, &action)
                    .await?
            }
        };
        Ok(RegisterPersonalMoneyResponse {
            data: self.desk.read(actor, id).await?,
        })
    }

    async fn create(
        &self,
        actor: &Actor,
        request: RegisterPersonalMoneyRequest,
        company: &Book,
        personal: Option<(Book, SideFields)>,
        action: &Action,
    ) -> Result<Uuid, UseCaseError> {
        if company.kind() != BookKind::Business {
            return Err(UseCaseError::validation(
                "book",
                "Escolha um livro da empresa.",
            ));
        }
        let id = Uuid::now_v7();
        let new = NewEntry {
            transfer_id: id,
            date: request.date,
            amount: request.amount,
            status: request.status,
            payment_method: PaymentMethod::Other,
            description: request.description,
        };
        let catalog = self.desk.catalog(actor, company.id()).await?;
        let expense = new.build(Part::Expense, &catalog, request.expense, request.note)?;
        Part::Expense.ensure_group(&expense, &[EntryGroup::Expense])?;
        let received = new.build(Part::Receiver, &catalog, request.receiver, None)?;
        if received.group() != EntryGroup::Contribution {
            return Err(UseCaseError::validation(
                &Part::Receiver.field("category"),
                "Escolha uma categoria de Aporte.",
            ));
        }
        let mut entries = vec![expense, received];
        if let Some((book, fields)) = personal {
            if book.kind() != BookKind::Personal {
                return Err(UseCaseError::validation(
                    &Part::Sender.field("book"),
                    "Escolha um livro pessoal.",
                ));
            }
            let catalog = self.desk.catalog(actor, book.id()).await?;
            let sent = new.build(Part::Sender, &catalog, fields, None)?;
            Part::Sender.ensure_group(&sent, &Transfer::SENDER_GROUPS)?;
            entries.push(sent);
        }
        let batch = EntryBatch::new(actor).create(entries);
        self.desk.write(id, None, batch, Some(action)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::transfer::scene::{Scene, field, side, status};

    #[tokio::test]
    async fn creates_the_expense_and_the_contribution_and_optionally_the_personal_side() {
        let scene = Scene::new();
        let sender = side(&scene.personal, EntryGroup::Expense);
        for (sender, count) in [(None, 2), (Some(sender), 3)] {
            let before = scene.entries.entries().len();
            let transfer = scene.personal_money(sender).await;
            let expense = transfer.expense.unwrap();
            assert_eq!(expense.book, transfer.receiver.book);
            assert_eq!(transfer.sender.is_some(), sender.is_some());
            let sides = [Some(expense), Some(transfer.receiver), transfer.sender];
            let sides: Vec<_> = sides.into_iter().flatten().collect();
            assert_eq!(sides.len(), count);
            assert_eq!(scene.entries.entries().len(), before + count);
            for (index, side) in sides.iter().enumerate() {
                let data = side.entry.entry.data();
                assert_eq!(data.amount.cents(), 18_745);
                assert_eq!(data.date, sides[0].entry.entry.data().date);
                assert_eq!(data.status, EntryStatus::Settled);
                assert_eq!(data.transfer_id, Some(transfer.id));
                assert_eq!(data.note.is_some(), index == 0);
            }
        }
    }

    #[tokio::test]
    async fn who_opens_only_the_company_registers_it_without_the_personal_book() {
        let scene = Scene::new();
        let use_case = RegisterPersonalMoneyUseCase::new(scene.desk.clone());
        let sender = side(&scene.personal, EntryGroup::Expense);
        for (sender, expected) in [(None, 200), (Some(sender), 404)] {
            let request = scene.personal_money_request(sender);
            let result = use_case.handle(&scene.company_member, request).await;
            assert_eq!(status(result), expected);
        }
        assert_eq!(scene.entries.entries().len(), 2);
    }

    #[tokio::test]
    async fn each_part_has_its_group_and_its_kind_of_book() {
        let scene = Scene::new();
        let use_case = RegisterPersonalMoneyUseCase::new(scene.desk.clone());
        let base = || scene.personal_money_request(None);
        let fields = |group| side(&scene.company, group).fields;
        let personal = |group| Some(side(&scene.personal, group));
        for (expected, request) in [
            (
                "expense.category",
                RegisterPersonalMoneyRequest {
                    expense: fields(EntryGroup::Withdrawal),
                    ..base()
                },
            ),
            (
                "receiver.category",
                RegisterPersonalMoneyRequest {
                    receiver: fields(EntryGroup::Income),
                    ..base()
                },
            ),
            (
                "sender.category",
                RegisterPersonalMoneyRequest {
                    sender: personal(EntryGroup::Investment),
                    ..base()
                },
            ),
            (
                "sender.book",
                RegisterPersonalMoneyRequest {
                    sender: Some(side(&scene.company, EntryGroup::Expense)),
                    ..base()
                },
            ),
            (
                "book",
                RegisterPersonalMoneyRequest {
                    book_id: scene.personal.book.book_id,
                    ..base()
                },
            ),
        ] {
            let refused = use_case.handle(&scene.owner, request).await;
            assert_eq!(field(refused).as_deref(), Some(expected));
        }
        assert!(scene.entries.entries().is_empty());
    }

    #[tokio::test]
    async fn a_repeated_action_creates_nothing() {
        let scene = Scene::new();
        let use_case = RegisterPersonalMoneyUseCase::new(scene.desk.clone());
        let action_id = Uuid::now_v7();
        let mut found = Vec::new();
        for _ in 0..2 {
            let request = RegisterPersonalMoneyRequest {
                action_id,
                ..scene.personal_money_request(None)
            };
            found.push(use_case.handle(&scene.owner, request).await.unwrap().data);
        }
        assert_eq!(found[0], found[1]);
        assert_eq!(scene.entries.entries().len(), 2);
    }
}
