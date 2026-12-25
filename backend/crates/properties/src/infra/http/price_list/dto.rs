use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::enterprise::entities::{PriceList, PriceListState};
use crate::infra::http::options::PriceListStateDto;
use crate::infra::http::property::dto::PropertyAuthorDto;

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "price_cents null leaves the floor plan without a price in this list, and then the other two are null too. The down payment is never above the price"
)]
struct PriceListPriceBody {
    floor_plan_id: Uuid,
    #[schema(minimum = 1)]
    price_cents: Option<i64>,
    #[schema(minimum = 0)]
    down_payment_cents: Option<i64>,
    /// By month.
    #[schema(minimum = 0)]
    installment_cents: Option<i64>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Saved whole or not at all. action_id is made once per form: a repetition by the same person answers the first list. catalog_version is the one of the development on the screen. A floor plan left out has no price. At least one price is required"
)]
pub struct SavePriceListBody {
    action_id: Uuid,
    catalog_version: i64,
    #[schema(value_type = String, format = Date)]
    starts_on: String,
    /// The last day still counts. Null: without a day to end.
    #[schema(value_type = Option<String>, format = Date)]
    ends_on: Option<String>,
    #[schema(max_items = 100)]
    prices: Vec<PriceListPriceBody>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The whole list, as in savePriceList. The prices of removed floor plans stay as they are, and are not sent"
)]
pub struct CorrectPriceListBody {
    catalog_version: i64,
    #[schema(value_type = String, format = Date)]
    starts_on: String,
    #[schema(value_type = Option<String>, format = Date)]
    ends_on: Option<String>,
    #[schema(max_items = 100)]
    prices: Vec<PriceListPriceBody>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PriceListVersionQuery {
    pub catalog_version: i64,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "saved_by is null when the person left the account")]
pub struct PriceListDto {
    id: Uuid,
    state: PriceListStateDto,
    #[schema(format = Date)]
    starts_on: String,
    #[schema(format = Date)]
    ends_on: Option<String>,
    saved_by: Option<PropertyAuthorDto>,
    #[serde(with = "time::serde::rfc3339")]
    saved_at: OffsetDateTime,
}

impl PriceListDto {
    pub fn new(list: PriceList, state: PriceListState, saved_by: Option<String>) -> Self {
        Self {
            id: list.id,
            state: state.into(),
            starts_on: list.starts_on.to_string(),
            ends_on: list.ends_on.map(|day| day.to_string()),
            saved_by: saved_by.map(|name| PropertyAuthorDto { name }),
            saved_at: list.saved_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PriceListListResponse {
    data: Vec<PriceListDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
struct PriceListPriceDto {
    floor_plan_id: Uuid,
    floor_plan_name: String,
    /// Only in an earlier list: this price is shown and not changed.
    is_floor_plan_removed: bool,
    price_cents: i64,
    down_payment_cents: Option<i64>,
    installment_cents: Option<i64>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "Only the floor plans that have a price in this list")]
struct PriceListDetailDto {
    #[serde(flatten)]
    price_list: PriceListDto,
    /// The one of the development, to send back.
    catalog_version: i64,
    prices: Vec<PriceListPriceDto>,
}

#[derive(Serialize, ToSchema)]
pub struct PriceListResponse {
    data: PriceListDetailDto,
}

#[derive(Serialize, ToSchema)]
struct PriceListValuesDto {
    price_cents: i64,
    down_payment_cents: Option<i64>,
    installment_cents: Option<i64>,
}

#[derive(Serialize, ToSchema)]
struct PriceListDaysDto {
    #[schema(format = Date)]
    starts_on: String,
    #[schema(format = Date)]
    ends_on: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "What a correction changed: the price of a floor plan, or the days of the list. With floor_plan_name, from is null when the price was informed and to when it was taken out. With from_days and to_days, the other three are null. changed_by is null when the person left the account"
)]
struct PriceListChangeDto {
    floor_plan_name: Option<String>,
    from: Option<PriceListValuesDto>,
    to: Option<PriceListValuesDto>,
    from_days: Option<PriceListDaysDto>,
    to_days: Option<PriceListDaysDto>,
    changed_by: Option<PropertyAuthorDto>,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct PriceListChangeListResponse {
    data: Vec<PriceListChangeDto>,
    meta: PageMeta,
}
