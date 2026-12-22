use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::BudgetRepository;
use crate::enterprise::entities::BudgetMonth;
use crate::enterprise::value_objects::Month;

pub struct ListBudgetsRequest {
    pub book_id: Uuid,
    pub month: Month,
}

pub struct ListBudgetsResponse {
    pub data: BudgetMonth,
}

pub struct ListBudgetsUseCase {
    book_access: BookAccess,
    budget_repository: Arc<dyn BudgetRepository>,
}

impl ListBudgetsUseCase {
    pub fn new(book_access: BookAccess, budget_repository: Arc<dyn BudgetRepository>) -> Self {
        Self {
            book_access,
            budget_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ListBudgetsRequest,
    ) -> Result<ListBudgetsResponse, UseCaseError> {
        let book = self.book_access.open(actor, request.book_id).await?;
        let workspace_id = actor.workspace_id();
        let budgets = self.budget_repository.list(workspace_id, book.id()).await?;
        let spending = self
            .budget_repository
            .spending(workspace_id, book.id(), request.month)
            .await?;
        Ok(ListBudgetsResponse {
            data: BudgetMonth::new(request.month, &budgets, spending),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{december, scene};
    use super::*;
    use crate::enterprise::entities::{CategorySpending, Totals};
    use crate::enterprise::value_objects::BudgetStatus;

    #[tokio::test]
    async fn compares_the_month_with_the_goal_in_force_in_it() {
        let scene = scene();
        scene.register(december(), 1_000).await.unwrap();
        for (month, counted) in [(december(), 1_001), (december().plus(-1), 7)] {
            let spending = CategorySpending {
                category_id: scene.expense,
                name: "Marketing".into(),
                is_category_removed: false,
                totals: Totals {
                    counted,
                    settled: 5,
                },
            };
            scene
                .budgets
                .add_spending(scene.catalog.book_id, month, spending);
        }
        let use_case = ListBudgetsUseCase::new(scene.access.clone(), scene.budgets.clone());
        let request = |month| ListBudgetsRequest {
            book_id: scene.catalog.book_id,
            month,
        };
        let shown = use_case.handle(&scene.ana, request(december())).await;
        let shown = shown.unwrap().data;
        assert_eq!(shown.budgets[0].status(), BudgetStatus::Exceeded);
        assert_eq!(shown.budgets[0].remaining(), -1);
        assert!(shown.without_budget.is_empty());

        let before = request(december().plus(-1));
        let before = use_case.handle(&scene.ana, before).await.unwrap().data;
        assert!(before.budgets.is_empty());
        assert_eq!(before.without_budget[0].totals.counted, 7);

        for (actor, status) in scene.refused() {
            let refused = use_case.handle(actor, request(december())).await;
            assert_eq!(refused.err().unwrap().status(), status);
        }
    }
}
