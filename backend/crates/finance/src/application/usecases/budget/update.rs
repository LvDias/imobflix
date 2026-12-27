use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::audit_fields;
use crate::application::audit::{self, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::BudgetRepository;
use crate::enterprise::entities::Budget;
use crate::enterprise::value_objects::{Amount, Month};

pub struct UpdateBudgetRequest {
    pub book_id: Uuid,
    pub id: Uuid,
    pub version: i32,
    pub month: Month,
    pub amount: Amount,
}

pub struct UpdateBudgetResponse {
    pub data: Budget,
}

pub struct UpdateBudgetUseCase {
    book_access: BookAccess,
    budget_repository: Arc<dyn BudgetRepository>,
}

impl UpdateBudgetUseCase {
    pub fn new(book_access: BookAccess, budget_repository: Arc<dyn BudgetRepository>) -> Self {
        Self {
            book_access,
            budget_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateBudgetRequest,
    ) -> Result<UpdateBudgetResponse, UseCaseError> {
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
        if amount == request.amount {
            return Ok(UpdateBudgetResponse { data: current });
        }
        let data = current.data().clone();
        let changed = current.changed(data.starting(request.month, request.amount))?;
        let event = audit::updated(
            actor,
            FinanceEntity::Budget,
            current.id(),
            audit_fields(&current, Some(&changed)),
            audit_fields(&changed, Some(&current)),
        )?;
        self.budget_repository
            .update(&current, &changed, &event)
            .await?;
        Ok(UpdateBudgetResponse { data: changed })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{december, scene};
    use super::*;
    use crate::test_support::cents;

    #[tokio::test]
    async fn changes_from_the_month_on_and_only_with_the_version_on_the_screen() {
        let scene = scene();
        let budget = scene.register(december(), 1_000).await.unwrap();
        let use_case = UpdateBudgetUseCase::new(scene.access.clone(), scene.budgets.clone());
        let january = december().plus(1);
        let request = |id, version, amount| UpdateBudgetRequest {
            book_id: scene.catalog.book_id,
            id,
            version,
            month: january,
            amount: cents(amount),
        };
        for (id, version, amount, expected) in [
            (Uuid::now_v7(), 1, 5, Err(404)),
            (budget.id(), 2, 5, Err(409)),
            (budget.id(), 1, 1_000, Ok(1)),
            (budget.id(), 1, 5, Ok(2)),
            (budget.id(), 1, 5, Err(409)),
        ] {
            let saved = use_case
                .handle(&scene.ana, request(id, version, amount))
                .await
                .map(|response| response.data.version())
                .map_err(|error| error.status().as_u16());
            assert_eq!(saved, expected, "{version} {amount}");
        }
        for (actor, status) in scene.refused() {
            let refused = use_case.handle(actor, request(budget.id(), 2, 9)).await;
            assert_eq!(refused.err().unwrap().status(), status);
        }
        let stored = scene.stored().await;
        let in_force = |month| stored.data().in_force(month).unwrap().cents();
        assert_eq!([in_force(december()), in_force(january)], [1_000, 5]);
        assert_eq!(scene.budgets.events().len(), 2);

        let before_it_started = UpdateBudgetRequest {
            month: december().plus(-1),
            ..request(budget.id(), 2, 9)
        };
        let refused = use_case.handle(&scene.ana, before_it_started).await;
        assert_eq!(refused.err().unwrap().status(), 404);

        let ended = stored
            .changed(stored.data().clone().ended(january.plus(1)))
            .unwrap();
        let event = scene.budgets.events().remove(0);
        scene.budgets.update(&stored, &ended, &event).await.unwrap();
        let after_it_ended = UpdateBudgetRequest {
            month: january.plus(1),
            ..request(budget.id(), 3, 9)
        };
        let refused = use_case.handle(&scene.ana, after_it_ended).await;
        assert_eq!(refused.err().unwrap().status(), 404);
    }
}
