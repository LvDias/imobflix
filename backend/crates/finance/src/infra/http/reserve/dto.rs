use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::enterprise::entities::{Reserve, ReserveTarget};
use crate::infra::http::dto::MissingTargetDto;

#[derive(Deserialize, ToSchema)]
pub struct SetReserveGoalBody {
    #[schema(minimum = 1, maximum = 60)]
    pub months: i32,
    pub version: Option<i32>,
}

#[derive(Serialize, ToSchema)]
pub struct ReserveTargetDto {
    amount: i64,
    missing: i64,
    percentage: String,
    average_expense: i64,
    complete_months: i64,
    covered_months: String,
}

impl From<ReserveTarget> for ReserveTargetDto {
    fn from(target: ReserveTarget) -> Self {
        Self {
            amount: target.amount,
            missing: target.missing,
            percentage: target.percentage.to_string(),
            average_expense: target.average_expense,
            complete_months: target.complete_months,
            covered_months: target.covered_months.to_string(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ReserveDto {
    months: i32,
    version: Option<i32>,
    saved: i64,
    target: Option<ReserveTargetDto>,
    missing_target: Option<MissingTargetDto>,
}

impl From<Reserve> for ReserveDto {
    fn from(reserve: Reserve) -> Self {
        let (target, missing_target) = match reserve.target {
            Ok(target) => (Some(target.into()), None),
            Err(reason) => (None, Some(reason.into())),
        };
        Self {
            months: reserve.months,
            version: reserve.version,
            saved: reserve.saved,
            target,
            missing_target,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ReserveResponse {
    pub data: ReserveDto,
}
