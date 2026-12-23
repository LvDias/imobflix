use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::BudgetRepository;
use crate::enterprise::entities::{Budget, CategorySpending};
use crate::enterprise::value_objects::Month;

#[derive(Default)]
struct State {
    budgets: Vec<Budget>,
    spending: Vec<(Uuid, Month, CategorySpending)>,
    events: Vec<OutboxEvent>,
}

#[derive(Default)]
pub struct InMemoryBudgetRepository {
    state: Mutex<State>,
}

impl InMemoryBudgetRepository {
    pub fn add_spending(&self, book_id: Uuid, month: Month, spending: CategorySpending) {
        let mut state = self.state.lock().unwrap();
        state.spending.push((book_id, month, spending));
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.state.lock().unwrap().events.clone()
    }
}

#[async_trait]
impl BudgetRepository for InMemoryBudgetRepository {
    async fn list(&self, workspace_id: Uuid, book_id: Uuid) -> Result<Vec<Budget>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let budgets = state.budgets.iter();
        Ok(budgets
            .filter(|budget| budget.workspace_id() == workspace_id && budget.book_id() == book_id)
            .cloned()
            .collect())
    }

    async fn spending(
        &self,
        _workspace_id: Uuid,
        book_id: Uuid,
        month: Month,
    ) -> Result<Vec<CategorySpending>, UseCaseError> {
        let state = self.state.lock().unwrap();
        let spending = state.spending.iter();
        Ok(spending
            .filter(|(book, spent_in, _)| *book == book_id && *spent_in == month)
            .map(|(_, _, spending)| spending.clone())
            .collect())
    }

    async fn create(&self, budget: &Budget, event: &OutboxEvent) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let category_id = budget.data().category_id;
        if state
            .budgets
            .iter()
            .any(|stored| stored.data().category_id == category_id)
        {
            return Err(UseCaseError::Conflict("budget".into()));
        }
        state.budgets.push(budget.clone());
        state.events.push(event.clone());
        Ok(())
    }

    async fn define_again(
        &self,
        before: &Budget,
        after: &Budget,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        self.update(before, after, event).await
    }

    async fn update(
        &self,
        before: &Budget,
        after: &Budget,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let stored = state
            .budgets
            .iter_mut()
            .find(|stored| *stored == before)
            .ok_or_else(|| UseCaseError::Conflict("budget".into()))?;
        *stored = after.clone();
        state.events.push(event.clone());
        Ok(())
    }
}
