use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::usecases::card_debt::list::ListCardDebtsResponse;
use crate::application::usecases::card_debt::simulate_payoff::PayoffSimulation;
use crate::application::usecases::position::PositionDetails;
use crate::enterprise::entities::{CardDebtData, Payoff, PayoffPlan, Saving};
use crate::enterprise::value_objects::{Amount, Month, MonthlyRate};

#[derive(Serialize, ToSchema)]
pub struct CardDebtCardDto {
    id: Uuid,
    name: String,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "Amounts in cents. monthly_rate is in percentage points, as text")]
pub struct CardDebtDto {
    id: Uuid,
    version: i32,
    name: String,
    balance: i64,
    #[schema(example = "12.5")]
    monthly_rate: String,
    monthly_payment: i64,
    card: Option<CardDebtCardDto>,
    external_reference: Option<String>,
}

impl From<PositionDetails<CardDebtData>> for CardDebtDto {
    fn from(details: PositionDetails<CardDebtData>) -> Self {
        let data = details.record.data().clone();
        Self {
            id: details.record.id(),
            version: details.record.version(),
            name: data.name,
            balance: data.balance.cents(),
            monthly_rate: data.monthly_rate.to_string(),
            monthly_payment: data.monthly_payment.cents(),
            card: data
                .card_id
                .zip(details.card)
                .map(|(id, name)| CardDebtCardDto { id, name }),
            external_reference: data.external_reference,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct CardDebtResponse {
    data: CardDebtDto,
}

impl From<PositionDetails<CardDebtData>> for CardDebtResponse {
    fn from(details: PositionDetails<CardDebtData>) -> Self {
        Self {
            data: details.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "months from now, the year and month in which it ends, and the interest until then, in cents"
)]
pub struct PayoffDto {
    months: u16,
    year: i32,
    month: u8,
    interest: i64,
}

impl PayoffDto {
    fn new(payoff: Payoff, now: Month) -> Self {
        let end = now.plus(payoff.months.into());
        Self {
            months: payoff.months,
            year: end.year(),
            month: end.number(),
            interest: payoff.interest,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct DebtPayoffDto {
    id: Uuid,
    payoff: Option<PayoffDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "debts come in payment order. A null payoff is a debt that the payments do not settle in 600 months; total is then null too. With no debt, total has 0 months"
)]
pub struct PayoffPlanDto {
    debts: Vec<DebtPayoffDto>,
    total: Option<PayoffDto>,
}

impl PayoffPlanDto {
    fn new(plan: &PayoffPlan, now: Month) -> Self {
        let shown = |payoff: Option<Payoff>| payoff.map(|payoff| PayoffDto::new(payoff, now));
        Self {
            debts: plan
                .debts()
                .iter()
                .map(|(id, payoff)| DebtPayoffDto {
                    id: *id,
                    payoff: shown(*payoff),
                })
                .collect(),
            total: shown(plan.total()),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct CardDebtListResponse {
    data: Vec<CardDebtDto>,
    plan: PayoffPlanDto,
    total: i64,
}

impl CardDebtListResponse {
    pub fn new(response: ListCardDebtsResponse, now: Month) -> Self {
        Self {
            data: response.data.into_iter().map(Into::into).collect(),
            plan: PayoffPlanDto::new(&response.plan, now),
            total: response.total,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PayoffSavingDto {
    months: u16,
    interest: i64,
}

impl From<Saving> for PayoffSavingDto {
    fn from(saving: Saving) -> Self {
        Self {
            months: saving.months,
            interest: saving.interest,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "saving is null when one of the two plans never ends")]
pub struct PayoffSimulationDto {
    without_extra: PayoffPlanDto,
    with_extra: PayoffPlanDto,
    saving: Option<PayoffSavingDto>,
}

#[derive(Serialize, ToSchema)]
pub struct PayoffSimulationResponse {
    data: PayoffSimulationDto,
}

impl PayoffSimulationResponse {
    pub fn new(simulation: &PayoffSimulation, now: Month) -> Self {
        Self {
            data: PayoffSimulationDto {
                without_extra: PayoffPlanDto::new(&simulation.without_extra, now),
                with_extra: PayoffPlanDto::new(&simulation.with_extra, now),
                saving: simulation.saving.map(Into::into),
            },
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SimulatePayoffQuery {
    #[serde(default)]
    #[param(minimum = 0, maximum = 99_999_999_999_i64)]
    pub extra: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct CardDebtFields {
    #[schema(max_length = 60)]
    name: String,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    balance: i64,
    #[schema(example = "12.5")]
    monthly_rate: String,
    #[schema(minimum = 1, maximum = 99_999_999_999_i64)]
    monthly_payment: i64,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required = true)]
    card: Option<Uuid>,
}

impl CardDebtFields {
    fn data(self, external_reference: Option<String>) -> Result<CardDebtData, UseCaseError> {
        Ok(CardDebtData {
            name: self.name,
            balance: Amount::new("balance", self.balance)?,
            monthly_rate: MonthlyRate::parse("monthly_rate", &self.monthly_rate)?,
            monthly_payment: Amount::new("monthly_payment", self.monthly_payment)?,
            card_id: self.card,
            external_reference,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct RegisterCardDebtBody {
    pub action_id: Uuid,
    #[serde(flatten)]
    fields: CardDebtFields,
    #[schema(max_length = 100)]
    external_reference: Option<String>,
}

impl RegisterCardDebtBody {
    pub fn data(self) -> Result<CardDebtData, UseCaseError> {
        self.fields.data(self.external_reference)
    }
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateCardDebtBody {
    pub version: i32,
    #[serde(flatten)]
    fields: CardDebtFields,
}

impl UpdateCardDebtBody {
    pub fn data(self) -> Result<CardDebtData, UseCaseError> {
        self.fields.data(None)
    }
}
