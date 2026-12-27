use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{EntryToPair, TransferDesk, TransferDetails, ensure_different_books};
use crate::application::entry_batch::EntryBatch;
use crate::enterprise::entities::Transfer;

pub struct PairEntriesRequest {
    pub entries: [EntryToPair; 2],
}

pub struct PairEntriesResponse {
    pub data: TransferDetails,
}

pub struct PairEntriesUseCase {
    desk: TransferDesk,
}

impl PairEntriesUseCase {
    pub fn new(desk: TransferDesk) -> Self {
        Self { desk }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PairEntriesRequest,
    ) -> Result<PairEntriesResponse, UseCaseError> {
        actor.require_change()?;
        let [one, other] = request.entries;
        self.desk.book_access.open(actor, one.book_id).await?;
        self.desk.book_access.open(actor, other.book_id).await?;
        ensure_different_books(one.book_id, other.book_id)?;
        let one = self.desk.unpaired(actor, one).await?;
        let other = self.desk.unpaired(actor, other).await?;
        let (sender, receiver) = if Transfer::SENDER_GROUPS.contains(&one.entry.group()) {
            (one, other)
        } else {
            (other, one)
        };
        if !Transfer::SENDER_GROUPS.contains(&sender.entry.group())
            || !Transfer::RECEIVER_GROUPS.contains(&receiver.entry.group())
        {
            return Err(UseCaseError::validation(
                "category",
                "Um lado precisa ser Retirada ou Gasto, e o outro, Aporte ou Receita.",
            ));
        }
        if sender.entry.data().amount != receiver.entry.data().amount {
            return Err(UseCaseError::validation(
                "amount",
                "Os dois lançamentos precisam ter o mesmo valor.",
            ));
        }
        let id = receiver
            .transfer
            .as_ref()
            .map_or_else(Uuid::now_v7, Transfer::id);
        let mut batch = EntryBatch::new(actor);
        for entry in [sender.entry, receiver.entry] {
            let linked = self.desk.linked(actor, &entry, Some(id)).await?;
            batch = batch.update(entry, linked);
        }
        self.desk
            .write(id, receiver.transfer.as_ref(), batch, None)
            .await?;
        Ok(PairEntriesResponse {
            data: self.desk.read(actor, id).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use time::macros::date;

    use super::*;
    use crate::application::repositories::fakes::{
        InMemoryEntryRepository, InMemoryTransferRepository,
    };
    use crate::application::usecases::transfer::register_missing_side::{
        RegisterMissingSideRequest, RegisterMissingSideUseCase,
    };
    use crate::application::usecases::transfer::remove::{
        RemoveTransferRequest, RemoveTransferUseCase,
    };
    use crate::application::usecases::transfer::scene::{Scene, chosen, code, field, side, status};
    use crate::application::usecases::transfer::unpair::{
        UnpairTransferRequest, UnpairTransferUseCase,
    };
    use crate::enterprise::entities::{Entry, EntryData};
    use crate::enterprise::value_objects::{EntryGroup, EntryStatus};
    use crate::test_support::cents;

    async fn pair(
        scene: &Scene,
        one: &Entry,
        other: &Entry,
    ) -> Result<TransferDetails, UseCaseError> {
        let request = PairEntriesRequest {
            entries: [chosen(one), chosen(other)],
        };
        PairEntriesUseCase::new(scene.desk.clone())
            .handle(&scene.owner, request)
            .await
            .map(|response| response.data)
    }

    #[tokio::test]
    async fn pairing_only_links_and_accepts_exactly_the_groups_of_a_transfer() {
        let scene = Scene::new();
        for one in EntryGroup::ALL {
            for other in EntryGroup::ALL {
                let there = EntryData {
                    date: date!(2026 - 01 - 18),
                    status: EntryStatus::Settled,
                    description: "No livro pessoal".into(),
                    ..scene.personal.entry(*other)
                };
                let here = scene.store(&scene.company, scene.company.entry(*one)).await;
                let there = scene.store(&scene.personal, there).await;
                let goes = |sent, received| {
                    Transfer::SENDER_GROUPS.contains(sent)
                        && Transfer::RECEIVER_GROUPS.contains(received)
                };
                let expected = goes(one, other) || goes(other, one);
                let result = pair(&scene, &here, &there).await;
                if !expected {
                    assert_eq!(field(result).as_deref(), Some("category"));
                    assert_eq!(scene.stored(here.id()), Some(here));
                    continue;
                }
                let id = result.unwrap().id;
                for before in [here, there] {
                    let after = scene.stored(before.id()).unwrap();
                    let linked = EntryData {
                        transfer_id: Some(id),
                        ..before.data().clone()
                    };
                    assert!(*after.data() == linked, "{one:?} {other:?}");
                }
            }
        }
    }

    #[tokio::test]
    async fn refuses_another_amount_the_same_book_and_what_is_cancelled_stale_or_paired() {
        let scene = Scene::new();
        let sent = scene.company.entry(EntryGroup::Withdrawal);
        let sent = scene.store(&scene.company, sent).await;
        let income = scene.personal.entry(EntryGroup::Income);
        let dearer = EntryData {
            amount: cents(10_001),
            ..income.clone()
        };
        let dearer = scene.store(&scene.personal, dearer).await;
        let refused = pair(&scene, &sent, &dearer).await;
        assert_eq!(field(refused).as_deref(), Some("amount"));

        let here = scene.company.entry(EntryGroup::Income);
        let here = scene.store(&scene.company, here).await;
        let refused = pair(&scene, &sent, &here).await;
        assert_eq!(field(refused).as_deref(), Some("book"));

        let cancelled = EntryData {
            status: EntryStatus::Cancelled,
            ..income.clone()
        };
        let cancelled = scene.store(&scene.personal, cancelled).await;
        let refused = pair(&scene, &sent, &cancelled).await;
        assert_eq!(code(refused), Some("refused"));

        let received = scene.store(&scene.personal, income.clone()).await;
        let mut stale = chosen(&received);
        stale.version += 1;
        for entries in [[chosen(&sent), stale], [stale, chosen(&sent)]] {
            let use_case = PairEntriesUseCase::new(scene.desk.clone());
            let refused = use_case.handle(&scene.owner, PairEntriesRequest { entries });
            assert_eq!(code(refused.await), Some("conflict"));
        }
        pair(&scene, &received, &sent).await.unwrap();
        let other = scene.store(&scene.personal, income).await;
        let refused = pair(&scene, &sent, &other).await;
        assert_eq!(code(refused), Some("refused"));
        let now = scene.stored(sent.id()).unwrap();
        assert_eq!(code(pair(&scene, &now, &other).await), Some("refused"));
    }

    #[tokio::test]
    async fn a_contribution_of_personal_money_waits_for_one_pair_and_its_expense_for_none() {
        let scene = Scene::new();
        let paid = scene.personal_money(None).await;
        let of_the_amount = |group| EntryData {
            amount: cents(18_745),
            ..scene.personal.entry(group)
        };
        let received = paid.receiver.entry.entry;
        let expense = paid.expense.unwrap().entry.entry;
        let income = scene
            .store(&scene.personal, of_the_amount(EntryGroup::Income))
            .await;
        let refused = pair(&scene, &expense, &income).await;
        assert_eq!(code(refused), Some("refused"));

        for expected in [None, Some("refused")] {
            let sent = scene
                .store(&scene.personal, of_the_amount(EntryGroup::Expense))
                .await;
            let result = pair(&scene, &sent, &received).await;
            if let Ok(transfer) = &result {
                assert_eq!(transfer.id, paid.id);
                assert!(transfer.expense.is_some() && transfer.sender.is_some());
            }
            assert_eq!(code(result), expected);
        }
    }

    #[tokio::test]
    async fn a_screen_from_before_the_pair_was_swapped_removes_nothing() {
        let scene = Scene::new();
        let paid = scene.personal_money(None).await;
        let contribution = paid.receiver.entry.entry;
        let mut versions = Vec::new();
        for _ in 0..2 {
            let data = EntryData {
                amount: cents(18_745),
                ..scene.personal.entry(EntryGroup::Expense)
            };
            let sent = scene.store(&scene.personal, data).await;
            let paired = pair(&scene, &sent, &contribution).await.unwrap();
            versions.push(paired.version.clone());
            if versions.len() == 1 {
                let request = UnpairTransferRequest {
                    id: paired.id,
                    version: paired.version,
                };
                let use_case = UnpairTransferUseCase::new(scene.desk.clone());
                use_case.handle(&scene.owner, request).await.unwrap();
            }
        }
        let use_case = RemoveTransferUseCase::new(scene.desk.clone());
        for (version, expected) in versions.into_iter().zip([409, 200]) {
            let request = RemoveTransferRequest {
                id: paid.id,
                version,
            };
            assert_eq!(
                status(use_case.handle(&scene.owner, request).await),
                expected
            );
        }
    }

    #[tokio::test]
    async fn a_transfer_undone_between_the_two_readings_is_a_conflict() {
        let scene = Scene::new();
        let paid = scene.personal_money(None).await.receiver.entry.entry;
        let sent = EntryData {
            amount: paid.data().amount,
            ..scene.personal.entry(EntryGroup::Expense)
        };
        let sent = scene.store(&scene.personal, sent).await;
        let undone = Arc::new(InMemoryEntryRepository::default());
        let desk = TransferDesk {
            transfer_repository: Arc::new(InMemoryTransferRepository::new(undone)),
            ..scene.desk.clone()
        };
        let request = PairEntriesRequest {
            entries: [chosen(&sent), chosen(&paid)],
        };
        let use_case = PairEntriesUseCase::new(desk.clone());
        let refused = use_case.handle(&scene.owner, request);
        assert_eq!(code(refused.await), Some("conflict"));
        let request = RegisterMissingSideRequest {
            action_id: Uuid::now_v7(),
            entry: chosen(&paid),
            side: side(&scene.personal, EntryGroup::Expense),
            description: "O lado que faltava".into(),
        };
        let use_case = RegisterMissingSideUseCase::new(desk);
        let refused = use_case.handle(&scene.owner, request);
        assert_eq!(code(refused.await), Some("conflict"));
        assert_eq!(scene.stored(paid.id()), Some(paid));
    }

    #[tokio::test]
    async fn needs_both_books_open() {
        let scene = Scene::new();
        let sent = scene.company.entry(EntryGroup::Withdrawal);
        let sent = scene.store(&scene.company, sent).await;
        let received = scene.personal.entry(EntryGroup::Income);
        let received = scene.store(&scene.personal, received).await;
        let use_case = PairEntriesUseCase::new(scene.desk.clone());
        for entries in [
            [chosen(&sent), chosen(&received)],
            [chosen(&received), chosen(&sent)],
        ] {
            let request = PairEntriesRequest { entries };
            let refused = use_case.handle(&scene.company_member, request).await;
            assert_eq!(status(refused), 404);
        }
        let mut elsewhere = chosen(&received);
        elsewhere.id = sent.id();
        let request = PairEntriesRequest {
            entries: [chosen(&sent), elsewhere],
        };
        assert_eq!(status(use_case.handle(&scene.owner, request).await), 404);
    }
}
