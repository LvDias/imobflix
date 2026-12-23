use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::ReserveRepository;
use crate::enterprise::entities::{ReserveGoal, ReserveMovements, ReserveWindow};

#[derive(Default)]
struct State {
    goal: Option<ReserveGoal>,
    movements: ReserveMovements,
    events: Vec<OutboxEvent>,
}

#[derive(Default)]
pub struct InMemoryReserveRepository {
    state: Mutex<State>,
}

impl InMemoryReserveRepository {
    pub fn set_movements(&self, movements: ReserveMovements) {
        self.state.lock().unwrap().movements = movements;
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.state.lock().unwrap().events.clone()
    }

    fn replace(
        &self,
        before: Option<&ReserveGoal>,
        after: &ReserveGoal,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        if state.goal.as_ref() != before {
            return Err(UseCaseError::Conflict("reserve goal".into()));
        }
        state.goal = Some(after.clone());
        state.events.push(event.clone());
        Ok(())
    }
}

#[async_trait]
impl ReserveRepository for InMemoryReserveRepository {
    async fn goal(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<Option<ReserveGoal>, UseCaseError> {
        let goal = self.state.lock().unwrap().goal.clone();
        Ok(goal.filter(|goal| goal.workspace_id() == workspace_id && goal.book_id() == book_id))
    }

    async fn movements(
        &self,
        _workspace_id: Uuid,
        _book_id: Uuid,
        _window: ReserveWindow,
    ) -> Result<ReserveMovements, UseCaseError> {
        Ok(self.state.lock().unwrap().movements)
    }

    async fn create_goal(
        &self,
        goal: &ReserveGoal,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.replace(None, goal, event)
    }

    async fn update_goal(
        &self,
        before: &ReserveGoal,
        after: &ReserveGoal,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.replace(Some(before), after, event)
    }
}
