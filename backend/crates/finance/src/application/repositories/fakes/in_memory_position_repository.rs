use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::action::Action;
use crate::application::position_data::PositionData;
use crate::application::repositories::traits::PositionRepository;
use crate::enterprise::entities::BookRecord;

struct State<D> {
    records: Vec<BookRecord<D>>,
    actions: Vec<(Action, Uuid)>,
    events: Vec<OutboxEvent>,
}

pub struct InMemoryPositionRepository<D> {
    state: Mutex<State<D>>,
}

impl<D> Default for InMemoryPositionRepository<D> {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                records: Vec::new(),
                actions: Vec::new(),
                events: Vec::new(),
            }),
        }
    }
}

impl<D: PositionData> InMemoryPositionRepository<D> {
    pub fn insert(&self, record: BookRecord<D>) {
        self.state.lock().unwrap().records.push(record);
    }

    pub fn records(&self) -> Vec<BookRecord<D>> {
        self.state.lock().unwrap().records.clone()
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.state.lock().unwrap().events.clone()
    }

    fn replace(
        &self,
        before: &BookRecord<D>,
        after: Option<&BookRecord<D>>,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let index = state
            .records
            .iter()
            .position(|stored| stored.id() == before.id() && stored.version() == before.version())
            .ok_or_else(|| UseCaseError::Conflict(D::ENTITY.as_str().into()))?;
        match after {
            Some(after) => state.records[index] = after.clone(),
            None => {
                state.records.remove(index);
            }
        }
        state.events.push(event.clone());
        Ok(())
    }
}

#[async_trait]
impl<D: PositionData> PositionRepository<D> for InMemoryPositionRepository<D> {
    async fn list(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Vec<BookRecord<D>>, UseCaseError> {
        let mut records = self.records();
        records
            .retain(|record| record.workspace_id() == workspace_id && record.book_id() == book_id);
        Ok(records)
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
        id: Uuid,
    ) -> Result<Option<BookRecord<D>>, UseCaseError> {
        let records = self.list(workspace_id, book_id).await?;
        Ok(records.into_iter().find(|record| record.id() == id))
    }

    async fn registered_by(&self, action: &Action) -> Result<Option<Uuid>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let done = state.actions.iter().find(|(done, _)| done == action);
        Ok(done.map(|(_, id)| *id))
    }

    async fn create(
        &self,
        record: &BookRecord<D>,
        action: &Action,
        event: &OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let mut state = self.state.lock().unwrap();
        if let Some((_, id)) = state.actions.iter().find(|(done, _)| done == action) {
            return Ok(*id);
        }
        state.actions.push((action.clone(), record.id()));
        state.records.push(record.clone());
        state.events.push(event.clone());
        Ok(record.id())
    }

    async fn update(
        &self,
        before: &BookRecord<D>,
        after: &BookRecord<D>,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.replace(before, Some(after), event)
    }

    async fn remove(
        &self,
        record: &BookRecord<D>,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.replace(record, None, event)
    }
}
