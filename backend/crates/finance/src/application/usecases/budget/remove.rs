use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::audit_fields;
use crate::application::audit::{self, AuditField, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::BudgetRepository;
use crate::enterprise::entities::Budget;
use crate::enterprise::value_objects::Month;

pub struct RemoveBudgetRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub month: Month,
}

pub struct RemoveBudgetResponse {
    pub data: Budget,
}

pub struct RemoveBudgetUseCase {
    book_access: BookAccess,
    budget_repository: Arc<dyn BudgetRepository>,
}

impl RemoveBudgetUseCase {
    pub fn new(book_access: BookAccess, budget_repository: Arc<dyn BudgetRepository>) -> Self {
        Self {
            book_access,
            budget_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveBudgetRequest,
    ) -> Result<RemoveBudgetResponse, UseCaseError> {
        actor.require_change()?;
        let book = self.book_access.open(actor, request.book_id).await?;
        let budgets = self
            .budget_repository
            .list(actor.workspace_id(), book.id())
            .await?;
        let current = budgets
            .into_iter()
            .find(|budget| budget.id() == request.id)
            .ok_or(UseCaseError::NotFound("budget"))?;
        if current.version() != request.version {
            return Err(UseCaseError::Conflict("budget".into()));
        }
        let amount = current
            .data()
            .in_force(request.month)
            .ok_or(UseCaseError::NotFound("budget"))?;
        let ended = current.changed(current.data().clone().ended(request.month))?;
        let mut fields = audit_fields(&current, Some(&ended));
        let first_day = request.month.first_day().to_string();
        fields.push(AuditField::shown("ended_from", first_day));
        fields.push(AuditField::shown("amount_cents", amount.cents()));
        let event = audit::deleted(actor, FinanceEntity::Budget, current.id(), fields)?;
        self.budget_repository
            .update(&current, &ended, &event)
            .await?;
        Ok(RemoveBudgetResponse { data: ended })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{december, scene};
    use super::*;

    #[tokio::test]
    async fn stops_the_goal_from_the_chosen_month_and_lets_it_start_again() {
        let scene = scene();
        let budget = scene.register(december(), 1_000).await.unwrap();
        let use_case = RemoveBudgetUseCase::new(scene.access.clone(), scene.budgets.clone());
        let january = december().plus(1);
        let request = |id, version, month| RemoveBudgetRequest {
            book_id: scene.catalog.book_id,
            id,
            version,
            month,
        };
        for (actor, status) in scene.refused() {
            let refused = use_case
                .handle(actor, request(budget.id(), 1, january))
                .await;
            assert_eq!(refused.err().unwrap().status(), status);
        }
        for (id, version, month, expected) in [
            (Uuid::now_v7(), 1, january, Err(404)),
            (budget.id(), 2, january, Err(409)),
            (budget.id(), 1, december().plus(-1), Err(404)),
            (budget.id(), 1, january, Ok(2)),
            (budget.id(), 2, january, Err(404)),
        ] {
            let ended = use_case
                .handle(&scene.ana, request(id, version, month))
                .await
                .map(|response| response.data.version())
                .map_err(|error| error.status().as_u16());
            assert_eq!(ended, expected, "{version} {month:?}");
        }
        let stored = scene.stored().await;
        assert!(stored.data().in_force(december()).is_some());
        assert!(stored.data().in_force(january.plus(20)).is_none());
        let event = &scene.budgets.events()[1];
        assert_eq!(event.payload["action"], "deleted");
        assert_eq!(event.payload["changes"]["ended_from"], "2026-01-01");
        assert_eq!(event.payload["changes"]["amount_cents"], 1_000);

        let again = scene.register(january.plus(1), 7).await.unwrap();
        assert_eq!((again.id(), again.version()), (budget.id(), 3));
    }
}
