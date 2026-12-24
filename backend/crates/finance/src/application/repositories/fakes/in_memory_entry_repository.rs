use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use time::Date;
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::entry_batch::EntryBatch;
use crate::application::repositories::traits::EntryRepository;
use crate::enterprise::entities::{BookCatalog, Entry, EntryRecord};

#[derive(Default)]
struct State {
    catalogs: Vec<BookCatalog>,
    entries: Vec<Entry>,
    actions: Vec<(Action, Vec<Uuid>)>,
    events: Vec<OutboxEvent>,
    moves: Vec<(Uuid, Date)>,
}

#[derive(Default)]
pub struct InMemoryEntryRepository {
    state: Mutex<State>,
}

impl InMemoryEntryRepository {
    pub fn with(catalogs: impl IntoIterator<Item = BookCatalog>) -> Self {
        Self {
            state: Mutex::new(State {
                catalogs: catalogs.into_iter().collect(),
                ..State::default()
            }),
        }
    }

    pub fn set_catalog(&self, catalog: BookCatalog) {
        let mut state = self.state.lock().unwrap();
        state
            .catalogs
            .retain(|known| known.book_id != catalog.book_id);
        state.catalogs.push(catalog);
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.state.lock().unwrap().entries.clone()
    }

    pub fn ids_of(&self, action: &Action) -> Option<Vec<Uuid>> {
        let state = self.state.lock().unwrap();
        let mut actions = state.actions.iter();
        actions
            .find(|(done, _)| done == action)
            .map(|(_, ids)| ids.clone())
    }

    pub fn record_action(&self, action: &Action, ids: Vec<Uuid>) {
        let mut state = self.state.lock().unwrap();
        state.actions.push((action.clone(), ids));
    }

    pub fn record_move(&self, entry: &Entry, billed_on: Date) {
        let mut state = self.state.lock().unwrap();
        state.moves.retain(|(id, _)| *id != entry.id());
        state.moves.push((entry.id(), billed_on));
    }

    pub fn billed_on(&self, entry: &Entry) -> Date {
        let state = self.state.lock().unwrap();
        let mut moves = state.moves.iter();
        moves
            .find(|(id, _)| *id == entry.id())
            .map_or(entry.data().date, |(_, billed_on)| *billed_on)
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.state.lock().unwrap().events.clone()
    }
}

fn write(state: &mut State, batch: &EntryBatch) -> Result<(), UseCaseError> {
    let mut entries = state.entries.clone();
    let stored = |entries: &[Entry], entry: &Entry| {
        entries
            .iter()
            .position(|stored| {
                stored.id() == entry.id()
                    && stored.version() == entry.version()
                    && stored.workspace_id() == batch.workspace_id()
            })
            .ok_or_else(|| UseCaseError::Conflict("entry".into()))
    };
    let catalog_of = |entry: &Entry| {
        state
            .catalogs
            .iter()
            .find(|known| {
                known.workspace_id == batch.workspace_id() && known.book_id == entry.book_id()
            })
            .ok_or_else(|| UseCaseError::Conflict("entry reference".into()))
    };
    let removed_reference = |_| UseCaseError::Conflict("entry reference".into());
    for entry in batch.created() {
        Entry::new(catalog_of(entry)?, entry.data().clone()).map_err(removed_reference)?;
        entries.push(entry.clone());
    }
    for (before, after) in batch.updated() {
        let index = stored(&entries, before)?;
        before
            .changed(catalog_of(after)?, before.version(), after.data().clone())
            .map_err(removed_reference)?;
        if before == after {
            continue;
        }
        entries[index] = Entry::restore(EntryRecord {
            id: before.id(),
            workspace_id: before.workspace_id(),
            book_id: before.book_id(),
            group: after.group(),
            installment: before.installment(),
            version: before.version() + 1,
            data: after.data().clone(),
        });
    }
    for entry in batch.removed() {
        let index = stored(&entries, entry)?;
        entries.remove(index);
    }
    if let Some(installments) = batch.card_installments() {
        let card = &installments.card;
        let is_current = state.catalogs.iter().any(|catalog| {
            let known = catalog.card(card.id());
            known.is_some_and(|known| known.version() == card.version())
        });
        if !is_current {
            return Err(UseCaseError::Conflict("card".into()));
        }
    }
    state.events.extend(batch.events()?);
    if let Some(installments) = batch.card_installments() {
        state.moves.extend(&installments.billed_on);
    }
    for (before, after) in batch.updated() {
        if before.leaves_its_invoice(after) {
            state.moves.retain(|(id, _)| *id != before.id());
        }
    }
    state.entries = entries;
    Ok(())
}

#[async_trait]
impl EntryRepository for InMemoryEntryRepository {
    async fn catalog(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<BookCatalog, UseCaseError> {
        let state = self.state.lock().unwrap();
        let known = state
            .catalogs
            .iter()
            .find(|known| known.workspace_id == workspace_id && known.book_id == book_id);
        Ok(known.cloned().unwrap_or(BookCatalog {
            workspace_id,
            book_id,
            categories: Vec::new(),
            subcategories: Vec::new(),
            accounts: Vec::new(),
            cards: Vec::new(),
        }))
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Entry>, UseCaseError> {
        let mut found: Vec<Entry> = self
            .entries()
            .into_iter()
            .filter(|entry| {
                entry.workspace_id() == workspace_id
                    && entry.book_id() == book_id
                    && ids.contains(&entry.id())
            })
            .collect();
        found.sort_by_key(|entry| (entry.data().date, entry.id()));
        Ok(found)
    }

    async fn create(&self, batch: &EntryBatch, action: &Action) -> Result<Vec<Uuid>, UseCaseError> {
        let mut state = self.state.lock().unwrap();
        if let Some((_, ids)) = state.actions.iter().find(|(done, _)| done == action) {
            return Ok(ids.clone());
        }
        write(&mut state, batch)?;
        state.actions.push((action.clone(), batch.created_ids()));
        Ok(batch.created_ids())
    }

    async fn save(&self, batch: &EntryBatch) -> Result<(), UseCaseError> {
        write(&mut self.state.lock().unwrap(), batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enterprise::entities::EntryData;
    use crate::enterprise::value_objects::EntryGroup;
    use crate::test_support::{Catalog, cents, owner};

    #[tokio::test]
    async fn repeats_nothing_and_refuses_a_stale_version_like_postgres() {
        let catalog = Catalog::new();
        let actor = owner(catalog.book.workspace_id);
        let repository = InMemoryEntryRepository::with([catalog.book.clone()]);
        let entry = Entry::new(&catalog.book, catalog.entry(EntryGroup::Income)).unwrap();
        let action = Action::new(&actor, "entry.create", Uuid::now_v7());
        for _ in 0..2 {
            let batch = EntryBatch::new(&actor).create([entry.clone()]);
            let ids = repository.create(&batch, &action).await.unwrap();
            assert_eq!(ids, [entry.id()]);
        }
        assert_eq!(repository.entries(), std::slice::from_ref(&entry));

        let data = EntryData {
            amount: cents(77),
            ..entry.data().clone()
        };
        let after = entry.changed(&catalog.book, 1, data).unwrap();
        let batch = EntryBatch::new(&actor).update(entry, after);
        repository.save(&batch).await.unwrap();
        let stale = repository.save(&batch).await;
        assert!(matches!(stale, Err(UseCaseError::Conflict(_))));
        assert_eq!(repository.entries()[0].version(), 2);
        assert_eq!(repository.events().len(), 2);
    }

    #[tokio::test]
    async fn refuses_another_workspace_and_a_removed_reference_like_postgres() {
        let catalog = Catalog::new();
        let repository = InMemoryEntryRepository::with([catalog.book.clone()]);
        let entry = Entry::new(&catalog.book, catalog.entry(EntryGroup::Income)).unwrap();
        let stranger = EntryBatch::new(&owner(Uuid::now_v7())).create([entry.clone()]);
        let refused = repository.save(&stranger).await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));

        let mut emptied = catalog.book.clone();
        emptied.categories.clear();
        repository.set_catalog(emptied);
        let batch = EntryBatch::new(&owner(catalog.book.workspace_id)).create([entry]);
        let refused = repository.save(&batch).await;
        assert!(matches!(refused, Err(UseCaseError::Conflict(_))));
        assert!(repository.entries().is_empty() && repository.events().is_empty());
    }
}
