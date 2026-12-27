use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::Entry;
use crate::enterprise::value_objects::{EntryGroup, EntryOrigin};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transfer {
    id: Uuid,
    sender: Option<Entry>,
    receiver: Entry,
    expense: Option<Entry>,
}

impl Transfer {
    pub const SENDER_GROUPS: [EntryGroup; 2] = [EntryGroup::Withdrawal, EntryGroup::Expense];
    pub const RECEIVER_GROUPS: [EntryGroup; 2] = [EntryGroup::Contribution, EntryGroup::Income];

    pub fn restore(id: Uuid, entries: Vec<Entry>) -> Result<Self, UseCaseError> {
        let incomplete = || UseCaseError::Internal("incomplete transfer".into());
        let (received, sent): (Vec<Entry>, Vec<Entry>) = entries
            .into_iter()
            .partition(|entry| Self::RECEIVER_GROUPS.contains(&entry.group()));
        let [receiver] = <[Entry; 1]>::try_from(received).map_err(|_| incomplete())?;
        let (mut expenses, mut senders): (Vec<Entry>, Vec<Entry>) = sent
            .into_iter()
            .partition(|entry| entry.book_id() == receiver.book_id());
        let transfer = Self {
            id,
            sender: senders.pop(),
            expense: expenses.pop(),
            receiver,
        };
        let is_empty = transfer.sender.is_none() && transfer.expense.is_none();
        if is_empty || !senders.is_empty() || !expenses.is_empty() {
            return Err(incomplete());
        }
        Ok(transfer)
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn sender(&self) -> Option<&Entry> {
        self.sender.as_ref()
    }

    pub fn receiver(&self) -> &Entry {
        &self.receiver
    }

    pub fn expense(&self) -> Option<&Entry> {
        self.expense.as_ref()
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        [self.expense(), Some(self.receiver()), self.sender()]
            .into_iter()
            .flatten()
    }

    pub fn version(&self) -> String {
        self.entries()
            .map(|entry| format!("{}.{}", entry.id().simple(), entry.version()))
            .collect::<Vec<_>>()
            .join("-")
    }

    pub fn is_controlled_elsewhere(&self) -> bool {
        self.entries().any(|entry| {
            entry.data().invoice_payment_id.is_some()
                || matches!(
                    entry.data().origin,
                    EntryOrigin::Charge(_) | EntryOrigin::Loan(_) | EntryOrigin::CommissionShare(_)
                )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::EntryData;
    use crate::enterprise::value_objects::EntryStatus;
    use crate::test_support::Catalog;

    fn entry(catalog: &Catalog, group: EntryGroup) -> Entry {
        Entry::new(&catalog.book, catalog.entry(group)).unwrap()
    }

    #[test]
    fn each_entry_takes_its_part_by_group_and_book() {
        let [company, personal] = [Catalog::new(), Catalog::new()];
        let id = Uuid::now_v7();
        let expense = entry(&company, EntryGroup::Expense);
        let receiver = entry(&company, EntryGroup::Contribution);
        let sender = entry(&personal, EntryGroup::Expense);

        let both = vec![sender.clone(), receiver.clone()];
        let transfer = Transfer::restore(id, both).unwrap();
        assert_eq!(transfer.sender(), Some(&sender));
        assert_eq!(transfer.receiver(), &receiver);
        assert_eq!(transfer.expense(), None);
        let version = transfer.version();

        let all = vec![sender.clone(), receiver.clone(), expense.clone()];
        let transfer = Transfer::restore(id, all).unwrap();
        assert_eq!(transfer.expense(), Some(&expense));
        assert_eq!(transfer.sender(), Some(&sender));
        assert_ne!(transfer.version(), version);
        let other = entry(&personal, EntryGroup::Expense);
        assert_eq!(other.version(), sender.version());
        let swapped = vec![other, receiver.clone(), expense.clone()];
        let swapped = Transfer::restore(id, swapped).unwrap();
        assert_ne!(swapped.version(), transfer.version());

        for broken in [
            vec![],
            vec![receiver.clone()],
            vec![sender.clone()],
            vec![receiver.clone(), receiver.clone(), sender.clone()],
            vec![receiver.clone(), sender.clone(), sender],
            vec![receiver, expense.clone(), expense],
        ] {
            assert!(Transfer::restore(id, broken).is_err());
        }
    }

    #[test]
    fn a_charge_a_loan_or_a_paid_invoice_keeps_control_of_its_entry() {
        let [company, personal] = [Catalog::new(), Catalog::new()];
        let expense = personal.entry(EntryGroup::Expense);
        for (data, expected) in [
            (expense.clone(), false),
            (personal.card_entry(), false),
            (
                EntryData {
                    origin: EntryOrigin::Commission(Uuid::now_v7()),
                    ..expense.clone()
                },
                false,
            ),
            (
                EntryData {
                    origin: EntryOrigin::Charge(Uuid::now_v7()),
                    ..expense.clone()
                },
                true,
            ),
            (
                EntryData {
                    origin: EntryOrigin::Loan(Uuid::now_v7()),
                    ..expense.clone()
                },
                true,
            ),
            (
                EntryData {
                    origin: EntryOrigin::CommissionShare(Uuid::now_v7()),
                    ..expense
                },
                true,
            ),
            (
                EntryData {
                    status: EntryStatus::Settled,
                    invoice_payment_id: Some(Uuid::now_v7()),
                    ..personal.card_entry()
                },
                true,
            ),
        ] {
            let sender = Entry::new(&personal.book, data).unwrap();
            let receiver = entry(&company, EntryGroup::Contribution);
            let transfer = Transfer::restore(Uuid::now_v7(), vec![sender, receiver]).unwrap();
            assert_eq!(transfer.is_controlled_elsewhere(), expected);
        }
    }
}
