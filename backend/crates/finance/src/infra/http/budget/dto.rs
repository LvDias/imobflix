use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::enterprise::entities::{Budget, BudgetMonth, BudgetUse, CategorySpending};
use crate::infra::http::dto::BudgetStatusDto;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListBudgetsQuery {
    pub year: i32,
    #[param(minimum = 1, maximum = 12)]
    pub month: u8,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemoveBudgetQuery {
    pub version: i32,
    pub year: i32,
    #[param(minimum = 1, maximum = 12)]
    pub month: u8,
}

#[derive(Deserialize, ToSchema)]
pub struct RegisterBudgetBody {
    pub category: Uuid,
    pub year: i32,
    #[schema(minimum = 1, maximum = 12)]
    pub month: u8,
    pub amount: i64,
    pub external_reference: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateBudgetBody {
    pub version: i32,
    pub year: i32,
    #[schema(minimum = 1, maximum = 12)]
    pub month: u8,
    pub amount: i64,
}

#[derive(Serialize, ToSchema)]
pub struct BudgetDto {
    id: Uuid,
    category_id: Uuid,
    external_reference: Option<String>,
    version: i32,
}

impl From<&Budget> for BudgetDto {
    fn from(budget: &Budget) -> Self {
        Self {
            id: budget.id(),
            category_id: budget.data().category_id,
            external_reference: budget.data().external_reference.clone(),
            version: budget.version(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct CategorySpendingDto {
    category_id: Uuid,
    name: String,
    is_category_removed: bool,
    counted: i64,
    settled: i64,
}

impl From<&CategorySpending> for CategorySpendingDto {
    fn from(spending: &CategorySpending) -> Self {
        Self {
            category_id: spending.category_id,
            name: spending.name.clone(),
            is_category_removed: spending.is_category_removed,
            counted: spending.totals.counted,
            settled: spending.totals.settled,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct BudgetUseDto {
    budget: BudgetDto,
    spending: CategorySpendingDto,
    amount: i64,
    next_change_month: Option<String>,
    remaining: i64,
    percentage: String,
    status: BudgetStatusDto,
}

impl From<&BudgetUse> for BudgetUseDto {
    fn from(line: &BudgetUse) -> Self {
        Self {
            budget: (&line.budget).into(),
            spending: (&line.spending).into(),
            amount: line.limit.cents(),
            next_change_month: line
                .next_change
                .map(|month| format!("{}-{:02}", month.year(), month.number())),
            remaining: line.remaining(),
            percentage: line.percentage().to_string(),
            status: line.status().into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct BudgetMonthDto {
    amount: i64,
    counted: i64,
    budgets: Vec<BudgetUseDto>,
    without_budget: Vec<CategorySpendingDto>,
}

impl From<BudgetMonth> for BudgetMonthDto {
    fn from(month: BudgetMonth) -> Self {
        Self {
            amount: month.limit(),
            counted: month.counted(),
            budgets: month.budgets.iter().map(Into::into).collect(),
            without_budget: month.without_budget.iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct BudgetMonthResponse {
    pub data: BudgetMonthDto,
}

#[derive(Serialize, ToSchema)]
pub struct BudgetResponse {
    pub data: BudgetDto,
}
