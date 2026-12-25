use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{ListedPrice, PriceListChange};
use crate::application::usecases::price_list::PriceListDetails;
use crate::application::usecases::price_list::correct::CorrectPriceListRequest;
use crate::application::usecases::price_list::save::SavePriceListRequest;
use crate::enterprise::entities::{
    PlanPrice, PriceList, PriceListDays, PriceListState, TypedPrice,
};
use crate::infra::http::authorization::dto::date;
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

impl From<PriceListPriceBody> for TypedPrice {
    fn from(body: PriceListPriceBody) -> Self {
        Self {
            floor_plan_id: body.floor_plan_id,
            price_cents: body.price_cents,
            down_payment_cents: body.down_payment_cents,
            installment_cents: body.installment_cents,
        }
    }
}

fn days(starts_on: &str, ends_on: Option<&str>) -> Result<PriceListDays, UseCaseError> {
    let ends_on = ends_on.map(|day| date("ends_on", day)).transpose()?;
    Ok(PriceListDays {
        starts_on: date("starts_on", starts_on)?,
        ends_on,
    })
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

impl SavePriceListBody {
    pub fn request(self, development_id: Uuid) -> Result<SavePriceListRequest, UseCaseError> {
        Ok(SavePriceListRequest {
            development_id,
            action_id: self.action_id,
            catalog_version: self.catalog_version,
            days: days(&self.starts_on, self.ends_on.as_deref())?,
            prices: self.prices.into_iter().map(Into::into).collect(),
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The whole list, as in savePriceList. The prices of removed floor plans stay as they are, and are not sent. When one of them stays, the list needs no other price"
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

impl CorrectPriceListBody {
    pub fn request(self, ids: (Uuid, Uuid)) -> Result<CorrectPriceListRequest, UseCaseError> {
        Ok(CorrectPriceListRequest {
            ids,
            catalog_version: self.catalog_version,
            days: days(&self.starts_on, self.ends_on.as_deref())?,
            prices: self.prices.into_iter().map(Into::into).collect(),
        })
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PriceListVersionQuery {
    pub catalog_version: i64,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "saved_by is null when the person left the account. can_remove: it never started, not even before a correction of its first day"
)]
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
    can_remove: bool,
}

impl PriceListDto {
    pub fn new(list: PriceList, state: PriceListState, saved_by: Option<String>) -> Self {
        Self {
            can_remove: state == PriceListState::Waiting && !list.started_before_a_correction,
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

impl PriceListListResponse {
    pub fn new(lists: Vec<(PriceList, PriceListState, Option<String>)>, meta: PageMeta) -> Self {
        let lists = lists.into_iter();
        Self {
            data: lists
                .map(|(list, state, saved_by)| PriceListDto::new(list, state, saved_by))
                .collect(),
            meta,
        }
    }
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

impl From<ListedPrice> for PriceListPriceDto {
    fn from(listed: ListedPrice) -> Self {
        Self {
            floor_plan_id: listed.floor_plan_id,
            floor_plan_name: listed.floor_plan_name,
            is_floor_plan_removed: listed.is_floor_plan_removed,
            price_cents: listed.price.price_cents,
            down_payment_cents: listed.price.down_payment_cents,
            installment_cents: listed.price.installment_cents,
        }
    }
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

impl From<PriceListDetails> for PriceListResponse {
    fn from(details: PriceListDetails) -> Self {
        let stored = details.stored;
        Self {
            data: PriceListDetailDto {
                price_list: PriceListDto::new(stored.price_list, stored.state, details.saved_by),
                catalog_version: stored.catalog_version,
                prices: stored.prices.into_iter().map(Into::into).collect(),
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
struct PriceListValuesDto {
    price_cents: i64,
    down_payment_cents: Option<i64>,
    installment_cents: Option<i64>,
}

impl From<PlanPrice> for PriceListValuesDto {
    fn from(price: PlanPrice) -> Self {
        Self {
            price_cents: price.price_cents,
            down_payment_cents: price.down_payment_cents,
            installment_cents: price.installment_cents,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct PriceListDaysDto {
    #[schema(format = Date)]
    starts_on: String,
    #[schema(format = Date)]
    ends_on: Option<String>,
}

impl From<PriceListDays> for PriceListDaysDto {
    fn from(days: PriceListDays) -> Self {
        Self {
            starts_on: days.starts_on.to_string(),
            ends_on: days.ends_on.map(|day| day.to_string()),
        }
    }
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

impl From<(PriceListChange, Option<String>)> for PriceListChangeDto {
    fn from((change, changed_by): (PriceListChange, Option<String>)) -> Self {
        let (from_days, to_days) = change.days.unzip();
        Self {
            floor_plan_name: change.floor_plan_name,
            from: change.from.map(Into::into),
            to: change.to.map(Into::into),
            from_days: from_days.map(Into::into),
            to_days: to_days.map(Into::into),
            changed_by: changed_by.map(|name| PropertyAuthorDto { name }),
            changed_at: change.changed_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct PriceListChangeListResponse {
    data: Vec<PriceListChangeDto>,
    meta: PageMeta,
}

impl PriceListChangeListResponse {
    pub fn new(changes: Vec<(PriceListChange, Option<String>)>, meta: PageMeta) -> Self {
        Self {
            data: changes.into_iter().map(Into::into).collect(),
            meta,
        }
    }
}
