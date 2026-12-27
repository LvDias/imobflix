use std::collections::BTreeMap;
use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::audit_fields;
use crate::application::audit::{self, FinanceEntity};
use crate::application::book_access::BookAccess;
use crate::application::repositories::traits::{BudgetRepository, EntryRepository};
use crate::enterprise::entities::{Budget, BudgetData};
use crate::enterprise::value_objects::{Amount, EntryGroup, Month};

pub struct RegisterBudgetRequest {
    pub book_id: Uuid,
    pub category_id: Uuid,
    pub month: Month,
    pub amount: Amount,
    pub external_reference: Option<String>,
}

pub struct RegisterBudgetResponse {
    pub data: Budget,
}

pub struct RegisterBudgetUseCase {
    book_access: BookAccess,
    entry_repository: Arc<dyn EntryRepository>,
    budget_repository: Arc<dyn BudgetRepository>,
}

impl RegisterBudgetUseCase {
    pub fn new(
        book_access: BookAccess,
        entry_repository: Arc<dyn EntryRepository>,
        budget_repository: Arc<dyn BudgetRepository>,
    ) -> Self {
        Self {
            book_access,
            entry_repository,
            budget_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterBudgetRequest,
    ) -> Result<RegisterBudgetResponse, UseCaseError> {
        actor.require_change()?;
        let book = self.book_access.open(actor, request.book_id).await?;
        let workspace_id = actor.workspace_id();
        let catalog = self
            .entry_repository
            .catalog(workspace_id, book.id())
            .await?;
        catalog
            .category(request.category_id)
            .filter(|category| {
                !category.is_removed() && category.data().group == EntryGroup::Expense
            })
            .ok_or_else(|| {
                UseCaseError::validation("category", "Escolha uma categoria de gasto deste livro.")
            })?;
        let new = BudgetData {
            category_id: request.category_id,
            external_reference: request.external_reference,
            amounts: BTreeMap::new(),
        }
        .starting(request.month, request.amount);
        let new = Budget::new(workspace_id, book.id(), new)?;
        let budgets = self.budget_repository.list(workspace_id, book.id()).await?;
        let stored = budgets
            .into_iter()
            .find(|budget| budget.data().category_id == request.category_id);
        let entity = FinanceEntity::Budget;
        let Some(current) = stored else {
            let event = audit::created(actor, entity, new.id(), audit_fields(&new, None))?;
            self.budget_repository.create(&new, &event).await?;
            return Ok(RegisterBudgetResponse { data: new });
        };
        match current.data().in_force(request.month) {
            Some(amount) if amount == request.amount => {
                return Ok(RegisterBudgetResponse { data: current });
            }
            Some(_) => return Err(UseCaseError::Conflict("budget".into())),
            None => {}
        }
        let mut data = current
            .data()
            .clone()
            .starting(request.month, request.amount);
        if new.data().external_reference.is_some() {
            data.external_reference = new.data().external_reference.clone();
        }
        let changed = current.changed(data)?;
        let event = audit::updated(
            actor,
            entity,
            current.id(),
            audit_fields(&current, Some(&changed)),
            audit_fields(&changed, Some(&current)),
        )?;
        self.budget_repository
            .define_again(&current, &changed, &event)
            .await?;
        Ok(RegisterBudgetResponse { data: changed })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::scene::{december, scene};
    use super::*;
    use crate::test_support::{Catalog, cents};

    #[tokio::test]
    async fn creates_once_and_refuses_another_amount_for_a_month_that_has_one() {
        let scene = scene();
        let created = scene.register(december(), 1_000).await.unwrap();
        assert_eq!(created.version(), 1);
        for month in [december(), december().plus(5)] {
            assert_eq!(scene.register(month, 1_000).await.unwrap(), created);
            let refused = scene.register(month, 900).await.unwrap_err();
            assert_eq!(refused.status(), 409);
        }
        let earlier = scene.register(december().plus(-2), 900).await.unwrap();
        assert_eq!((earlier.id(), earlier.version()), (created.id(), 2));
        let changes: Vec<_> = scene
            .budgets
            .events()
            .iter()
            .map(|event| {
                assert_eq!(event.payload["entity"], "finance.budget");
                event.payload["changes"].clone()
            })
            .collect();
        let first = json!({ "2025-12": 1_000 });
        assert_eq!(
            changes,
            [
                json!({
                    "book_id": scene.catalog.book_id.to_string(),
                    "category_id": scene.expense.to_string(),
                    "amounts_cents": first,
                }),
                json!({ "amounts_cents": [{}, { "2025-10": 900 }] }),
            ]
        );
    }

    #[tokio::test]
    async fn only_an_active_expense_category_of_the_book_has_a_goal() {
        let scene = scene();
        let other_book = Catalog::new().category(EntryGroup::Expense);
        let mut wrong = vec![other_book, Uuid::now_v7(), scene.removed];
        wrong.extend(
            scene
                .catalog
                .categories
                .iter()
                .filter(|category| category.data().group != EntryGroup::Expense)
                .map(|category| category.id()),
        );
        assert_eq!(wrong.len(), 8);
        let use_case = scene.register_use_case();
        let request = |category_id, external_reference| RegisterBudgetRequest {
            book_id: scene.catalog.book_id,
            category_id,
            month: december(),
            amount: cents(1),
            external_reference,
        };
        for category_id in wrong {
            let refused = use_case
                .handle(&scene.ana, request(category_id, None))
                .await;
            let error = refused.err().unwrap();
            assert_eq!(error.status(), 422);
            assert_eq!(error.body().error.field.as_deref(), Some("category"));
        }
        let long = request(scene.expense, Some("x".repeat(101)));
        let error = use_case.handle(&scene.ana, long).await.err().unwrap();
        assert_eq!(
            error.body().error.field.as_deref(),
            Some("external_reference")
        );
        for (actor, status) in scene.refused() {
            let refused = use_case.handle(actor, request(scene.expense, None)).await;
            assert_eq!(refused.err().unwrap().status(), status);
        }
        assert_eq!(scene.budgets.events(), []);
    }
}
