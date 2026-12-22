use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::report::get_cash_flow::CashFlow;
use crate::application::usecases::report::get_summary::Summary;
use crate::enterprise::entities::{CategoryTotal, OpeningInUse, Statement, Totals};
use crate::enterprise::value_objects::{EntryGroup, Month};
use crate::infra::http::dto::{EntryGroupDto, OpeningSourceDto};

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GetSummaryQuery {
    pub year: i32,
    #[param(minimum = 1, maximum = 12)]
    pub month: u8,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct GetCashFlowQuery {
    pub year: i32,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RemoveOpeningBalanceQuery {
    pub version: i32,
}

#[derive(Deserialize, ToSchema)]
pub struct SetOpeningBalanceBody {
    pub amount: i64,
    pub version: Option<i32>,
}

#[derive(Serialize, ToSchema)]
pub struct TotalsDto {
    counted: i64,
    settled: i64,
}

impl From<Totals> for TotalsDto {
    fn from(totals: Totals) -> Self {
        Self {
            counted: totals.counted,
            settled: totals.settled,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct StatementDto {
    income: TotalsDto,
    expense: TotalsDto,
    result: TotalsDto,
    investment: TotalsDto,
    redemption: TotalsDto,
    contribution: TotalsDto,
    withdrawal: TotalsDto,
    balance: TotalsDto,
    accumulated: TotalsDto,
}

impl From<&Statement> for StatementDto {
    fn from(statement: &Statement) -> Self {
        let group = |group| statement.group(group).into();
        Self {
            income: group(EntryGroup::Income),
            expense: group(EntryGroup::Expense),
            result: statement.result().into(),
            investment: group(EntryGroup::Investment),
            redemption: group(EntryGroup::Redemption),
            contribution: group(EntryGroup::Contribution),
            withdrawal: group(EntryGroup::Withdrawal),
            balance: statement.balance().into(),
            accumulated: statement.accumulated().into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct CategoryTotalDto {
    category_id: Uuid,
    name: String,
    group: EntryGroupDto,
    totals: TotalsDto,
}

impl From<&CategoryTotal> for CategoryTotalDto {
    fn from(category: &CategoryTotal) -> Self {
        Self {
            category_id: category.category_id,
            name: category.name.clone(),
            group: category.group.into(),
            totals: category.totals.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct OpeningBalanceDto {
    year: i32,
    source: OpeningSourceDto,
    amount: TotalsDto,
    version: Option<i32>,
}

impl From<OpeningInUse> for OpeningBalanceDto {
    fn from(opening: OpeningInUse) -> Self {
        Self {
            year: opening.year,
            source: opening.source.into(),
            amount: opening.amount.into(),
            version: opening.version,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PeriodDto {
    statement: StatementDto,
    categories: Vec<CategoryTotalDto>,
}

impl From<&Statement> for PeriodDto {
    fn from(statement: &Statement) -> Self {
        Self {
            statement: statement.into(),
            categories: statement.categories().iter().map(Into::into).collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SummaryDto {
    has_entries: bool,
    opening_balance: OpeningBalanceDto,
    month: PeriodDto,
    year: PeriodDto,
}

impl From<Summary> for SummaryDto {
    fn from(summary: Summary) -> Self {
        Self {
            has_entries: summary.has_entries,
            opening_balance: summary.opening.into(),
            month: (&summary.month).into(),
            year: (&summary.year).into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct CashFlowMonthDto {
    month: u8,
    statement: StatementDto,
}

impl From<&(Month, Statement)> for CashFlowMonthDto {
    fn from((month, statement): &(Month, Statement)) -> Self {
        Self {
            month: month.number(),
            statement: statement.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct CashFlowDto {
    opening_balance: OpeningBalanceDto,
    months: Vec<CashFlowMonthDto>,
    year: StatementDto,
}

impl From<CashFlow> for CashFlowDto {
    fn from(flow: CashFlow) -> Self {
        Self {
            opening_balance: flow.opening.into(),
            months: flow.months.iter().map(Into::into).collect(),
            year: (&flow.year).into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SummaryResponse {
    pub data: SummaryDto,
}

#[derive(Serialize, ToSchema)]
pub struct CashFlowResponse {
    pub data: CashFlowDto,
}

#[derive(Serialize, ToSchema)]
pub struct OpeningBalanceResponse {
    pub data: OpeningBalanceDto,
}

#[derive(Serialize, ToSchema)]
pub struct OpeningBalanceListResponse {
    pub data: Vec<OpeningBalanceDto>,
}
