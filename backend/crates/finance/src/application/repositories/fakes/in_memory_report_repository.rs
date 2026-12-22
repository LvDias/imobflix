use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::ReportRepository;
use crate::enterprise::entities::{BookResults, MonthTotal, OpeningBalance};

#[derive(Default)]
struct State {
    openings: Vec<OpeningBalance>,
    removed: Vec<OpeningBalance>,
    totals: Vec<(Uuid, MonthTotal)>,
    events: Vec<OutboxEvent>,
}

#[derive(Default)]
pub struct InMemoryReportRepository {
    state: Mutex<State>,
}

impl InMemoryReportRepository {
    pub fn add_total(&self, book_id: Uuid, total: MonthTotal) {
        self.state.lock().unwrap().totals.push((book_id, total));
    }

    pub fn events(&self) -> Vec<OutboxEvent> {
        self.state.lock().unwrap().events.clone()
    }
}

fn position(state: &State, opening: &OpeningBalance) -> Result<usize, UseCaseError> {
    state
        .openings
        .iter()
        .position(|stored| stored == opening)
        .ok_or_else(|| UseCaseError::Conflict("opening balance".into()))
}

#[async_trait]
impl ReportRepository for InMemoryReportRepository {
    async fn results(
        &self,
        workspace_id: Uuid,
        book_id: Uuid,
    ) -> Result<BookResults, UseCaseError> {
        let state = self.state.lock().unwrap();
        let totals: Vec<MonthTotal> = state
            .totals
            .iter()
            .filter(|(book, _)| *book == book_id)
            .map(|(_, total)| total.clone())
            .collect();
        Ok(BookResults {
            has_entries: !totals.is_empty(),
            opening_balances: state
                .openings
                .iter()
                .filter(|opening| {
                    opening.workspace_id() == workspace_id && opening.book_id() == book_id
                })
                .cloned()
                .collect(),
            totals,
        })
    }

    async fn create_opening(
        &self,
        opening: &OpeningBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let taken = state.openings.iter().any(|stored| {
            stored.book_id() == opening.book_id() && stored.data().year == opening.data().year
        });
        if taken {
            return Err(UseCaseError::Conflict("opening balance".into()));
        }
        let last_version = state
            .removed
            .iter()
            .filter(|removed| {
                removed.book_id() == opening.book_id() && removed.data().year == opening.data().year
            })
            .map(OpeningBalance::version)
            .max();
        state.openings.push(OpeningBalance::restore(
            opening.id(),
            opening.workspace_id(),
            opening.book_id(),
            opening.data().clone(),
            last_version.unwrap_or(0) + 1,
            false,
        ));
        state.events.push(event.clone());
        Ok(())
    }

    async fn update_opening(
        &self,
        before: &OpeningBalance,
        after: &OpeningBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let index = position(&state, before)?;
        state.openings[index] = after.clone();
        state.events.push(event.clone());
        Ok(())
    }

    async fn remove_opening(
        &self,
        opening: &OpeningBalance,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut state = self.state.lock().unwrap();
        let index = position(&state, opening)?;
        let removed = state.openings.remove(index);
        state.removed.push(removed);
        state.events.push(event.clone());
        Ok(())
    }
}
