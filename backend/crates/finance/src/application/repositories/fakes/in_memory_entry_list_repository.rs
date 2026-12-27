use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError};
use uuid::Uuid;

use super::InMemoryEntryRepository;
use crate::application::action::Action;
use crate::application::repositories::traits::{EntryFilter, EntryListRepository, EntryPage};
use crate::enterprise::entities::{Entry, Installment};
use crate::enterprise::value_objects::{EntryGroup, EntryOrigin, EntryStatus};

fn has_hidden_side(entries: &[Entry], visible_books: &[Uuid], transfer_id: Uuid) -> bool {
    entries.iter().any(|entry| {
        entry.data().transfer_id == Some(transfer_id) && !visible_books.contains(&entry.book_id())
    })
}

fn matches(entries: &[Entry], entry: &Entry, filter: &EntryFilter) -> bool {
    let data = entry.data();
    let commission = |id| {
        [
            EntryOrigin::Commission(id),
            EntryOrigin::CommissionShare(id),
        ]
        .contains(&data.origin)
    };
    let found = filter.search.as_ref().is_none_or(|search| {
        let text = search.text.to_lowercase();
        let contains = |value: &str| value.to_lowercase().contains(&text);
        let hidden = data
            .transfer_id
            .is_some_and(|id| has_hidden_side(entries, &search.visible_books, id));
        !hidden && (contains(&data.description) || data.note.as_deref().is_some_and(contains))
    });
    (filter.first_day..=filter.last_day).contains(&data.date)
        && (filter.groups.is_empty() || filter.groups.contains(&entry.group()))
        && (filter.statuses.is_empty() || filter.statuses.contains(&data.status))
        && filter.category_id.is_none_or(|id| data.category_id == id)
        && (filter.subcategory_id.is_none() || data.subcategory_id == filter.subcategory_id)
        && filter
            .payment_method
            .is_none_or(|method| data.payment_method == method)
        && (filter.account_id.is_none() || data.account_id == filter.account_id)
        && (filter.card_id.is_none() || data.card_id == filter.card_id)
        && filter.commission_id.is_none_or(commission)
        && filter.awaited_in.is_none_or(|id| entry.is_awaited_in(id))
        && found
}

#[async_trait]
impl EntryListRepository for InMemoryEntryRepository {
    async fn registered_by(&self, action: &Action) -> Result<Option<Vec<Uuid>>, UseCaseError> {
        Ok(self.ids_of(action))
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        filter: &EntryFilter,
        page: PageRequest,
    ) -> Result<EntryPage, UseCaseError> {
        let entries = self.entries();
        let mut found: Vec<Entry> = entries
            .iter()
            .filter(|entry| entry.workspace_id() == workspace_id && entry.book_id() == book_id)
            .filter(|entry| matches(&entries, entry, filter))
            .cloned()
            .collect();
        found.sort_by_key(|entry| std::cmp::Reverse((entry.data().date, entry.id())));
        let counted_totals = EntryGroup::ALL
            .iter()
            .map(|group| {
                let counted = found.iter().filter(|entry| {
                    entry.group() == *group && entry.data().status != EntryStatus::Cancelled
                });
                (
                    *group,
                    counted.map(|entry| entry.data().amount.cents()).sum(),
                )
            })
            .collect();
        Ok(EntryPage {
            total: found.len() as u64,
            counted_totals,
            entries: found
                .into_iter()
                .skip(usize::try_from(page.offset()).unwrap())
                .take(page.per_page as usize)
                .collect(),
        })
    }

    async fn installments_from(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        first: Installment,
    ) -> Result<Vec<Entry>, UseCaseError> {
        let mut entries = self.entries();
        entries.retain(|entry| {
            entry.workspace_id() == workspace_id
                && entry.book_id() == book_id
                && entry.installment().is_some_and(|part| {
                    part.series_id == first.series_id && part.number >= first.number
                })
        });
        entries.sort_by_key(|entry| entry.installment().map(|part| part.number));
        Ok(entries)
    }

    async fn transfers_with_hidden_side(
        &self,
        workspace_id: Uuid,
        visible_books: &[Uuid],
        transfer_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, UseCaseError> {
        let mut entries = self.entries();
        entries.retain(|entry| entry.workspace_id() == workspace_id);
        let mut hidden = transfer_ids.to_vec();
        hidden.retain(|id| has_hidden_side(&entries, visible_books, *id));
        Ok(hidden)
    }
}
