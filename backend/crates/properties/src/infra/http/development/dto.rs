use serde::{Deserialize, Serialize};
use shared_kernel::PageMeta;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::infra::http::floor_plan::dto::FloorPlanDto;
use crate::infra::http::options::{PropertyAreaUnitDto, PropertyCategoryDto, sent};
use crate::infra::http::photo::dto::PropertyPhotoDto;
use crate::infra::http::price_list::dto::{PriceListDto, PriceListStateDto};
use crate::infra::http::property::dto::PropertyAuthorDto;

/// `planned`: Na planta. `under_construction`: Em obras. `ready`: Pronto.
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DevelopmentWorksDto {
    Planned,
    UnderConstruction,
    Ready,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DevelopmentMissingDto {
    FloorPlans,
    PriceList,
    Registration,
    Works,
    Delivery,
    /// The zip code or the number.
    Address,
    Photos,
    Description,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "action_id is made once per form: a repetition by the same person answers the first development. developer_name is only the name of the company, never of who works there: the same name, ignoring case and accents, is the same developer"
)]
pub struct RegisterDevelopmentBody {
    action_id: Uuid,
    #[schema(max_length = 200)]
    name: String,
    #[schema(max_length = 120)]
    developer_name: String,
    category: PropertyCategoryDto,
    #[schema(example = "GO")]
    state: String,
    city: String,
    district: String,
    /// Send true after the answer 409 with the code `same_name`, to register it anyway.
    #[serde(default)]
    accepts_same_name: bool,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Omit a field to keep the saved value. Null clears it, except in name, developer_name, category, state, city and district, where it is the same as omitting. A new developer_name chooses another developer for this development only: renameDeveloper corrects the name in all of them. private_notes must not have the name of a customer: anonymizing somebody does not look there"
)]
pub struct UpdateDevelopmentBody {
    version: i64,
    #[schema(max_length = 200)]
    name: Option<String>,
    #[schema(max_length = 120)]
    developer_name: Option<String>,
    category: Option<PropertyCategoryDto>,
    #[schema(example = "GO")]
    state: Option<String>,
    city: Option<String>,
    district: Option<String>,
    /// Send true after the answer 409 with the code `same_name`, to save it anyway.
    #[serde(default)]
    accepts_same_name: bool,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<DevelopmentWorksDto>)]
    works: Option<Option<DevelopmentWorksDto>>,
    /// Year and month.
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>, example = "2028-12")]
    delivery_month: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    registration_number: Option<Option<String>>,
    /// Up to 3, with 120 characters each.
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<Vec<String>>, max_items = 3)]
    differentials: Option<Option<Vec<String>>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    zip_code: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    street: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    number: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>)]
    complement: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<Vec<String>>, max_items = 3)]
    reference_points: Option<Option<Vec<String>>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>, max_length = 5000)]
    description: Option<Option<String>>,
    #[serde(default, deserialize_with = "sent")]
    #[schema(value_type = Option<String>, max_length = 2000)]
    private_notes: Option<Option<String>>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DevelopmentVersionQuery {
    pub version: i64,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DevelopmentSortDto {
    Updated,
    PriceAsc,
    DeliveryAsc,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListDevelopmentsQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    /// Looks in the name and in the developer.
    #[param(max_length = 200)]
    text: Option<String>,
    state: Option<String>,
    city: Option<String>,
    district: Option<String>,
    #[param(inline)]
    works: Option<DevelopmentWorksDto>,
    #[param(minimum = 1, maximum = 5)]
    bedrooms_from: Option<i16>,
    price_from: Option<i64>,
    price_to: Option<i64>,
    #[param(inline)]
    sort: Option<DevelopmentSortDto>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListDevelopersQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    #[param(max_length = 120)]
    text: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct RenameDeveloperBody {
    version: i64,
    #[schema(max_length = 120)]
    name: String,
}

#[derive(Serialize, ToSchema)]
struct DeveloperDto {
    id: Uuid,
    version: i64,
    name: String,
    /// Without the removed ones.
    developments_count: i64,
}

#[derive(Serialize, ToSchema)]
pub struct DeveloperResponse {
    data: DeveloperDto,
}

#[derive(Serialize, ToSchema)]
pub struct DeveloperListResponse {
    data: Vec<DeveloperDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Of every floor plan, the unavailable ones too: the private area of each one or, without it, the total. Decimal text with a dot. Equal ends mean one size only"
)]
struct DevelopmentAreaRangeDto {
    #[schema(example = "65")]
    from: String,
    #[schema(example = "116")]
    to: String,
    unit: PropertyAreaUnitDto,
}

#[derive(Serialize, ToSchema)]
struct DevelopmentBedroomsRangeDto {
    from: i16,
    to: i16,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "version changes with what is edited here; catalog_version with a floor plan or a price list, and is the one that the price list sends. price_list is the last one that started, in force or expired, null when none did. next_price_list is the next to start. lowest_price_cents goes on after the list expired, and leaves out the unavailable floor plans; has_only_unavailable_plans says that there are prices and none counts. area_range is null when the floor plans are measured in square meters and in hectares. private_notes comes only to who may change the development. can_manage says whether the person may remove it and its floor plans"
)]
struct DevelopmentDto {
    id: Uuid,
    version: i64,
    catalog_version: i64,
    name: String,
    developer: DeveloperDto,
    category: PropertyCategoryDto,
    works: Option<DevelopmentWorksDto>,
    /// Year and month.
    #[schema(example = "2028-12")]
    delivery_month: Option<String>,
    /// The month went by and the works are not `ready`.
    is_delivery_overdue: bool,
    registration_number: Option<String>,
    differentials: Vec<String>,
    state: String,
    city: String,
    district: String,
    zip_code: Option<String>,
    street: Option<String>,
    number: Option<String>,
    complement: Option<String>,
    reference_points: Vec<String>,
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>)]
    private_notes: Option<Option<String>>,
    missing: Vec<DevelopmentMissingDto>,
    can_manage: bool,
    lowest_price_cents: Option<i64>,
    has_only_unavailable_plans: bool,
    area_range: Option<DevelopmentAreaRangeDto>,
    bedrooms_range: Option<DevelopmentBedroomsRangeDto>,
    price_list: Option<PriceListDto>,
    next_price_list: Option<PriceListDto>,
    price_lists_count: i64,
    /// All of them, by bedrooms and then by area: at most 100.
    floor_plans: Vec<FloorPlanDto>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct DevelopmentResponse {
    data: DevelopmentDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Prices and ranges follow the rules of the record. price_list_state is null without a list that already started"
)]
struct DevelopmentSummaryDto {
    /// The first photo that is ready.
    cover: Option<PropertyPhotoDto>,
    id: Uuid,
    name: String,
    developer_name: String,
    category: PropertyCategoryDto,
    works: Option<DevelopmentWorksDto>,
    #[schema(example = "2028-12")]
    delivery_month: Option<String>,
    state: String,
    city: String,
    district: String,
    lowest_price_cents: Option<i64>,
    has_only_unavailable_plans: bool,
    price_list_state: Option<PriceListStateDto>,
    area_range: Option<DevelopmentAreaRangeDto>,
    bedrooms_range: Option<DevelopmentBedroomsRangeDto>,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct DevelopmentListResponse {
    data: Vec<DevelopmentSummaryDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "removed_by is null when the person left the account")]
struct RemovedDevelopmentDto {
    id: Uuid,
    name: String,
    developer_name: String,
    district: String,
    city: String,
    #[serde(with = "time::serde::rfc3339")]
    removed_at: OffsetDateTime,
    removed_by: Option<PropertyAuthorDto>,
}

#[derive(Serialize, ToSchema)]
pub struct RemovedDevelopmentListResponse {
    data: Vec<RemovedDevelopmentDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
struct PriceListNoticeDto {
    development_id: Uuid,
    development_name: String,
    #[schema(format = Date)]
    ends_on: String,
    state: PriceListStateDto,
}

#[derive(Serialize, ToSchema)]
pub struct PriceListNoticeListResponse {
    data: Vec<PriceListNoticeDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DevelopmentHistoryKindDto {
    Registered,
    Updated,
    Removed,
    Restored,
    FloorPlanAdded,
    FloorPlanChanged,
    FloorPlanRemoved,
    PriceListAdded,
    PriceListCorrected,
    PriceListRemoved,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum DevelopmentSectionDto {
    Data,
    Location,
    Description,
    PrivateNotes,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "sections comes only with updated, floor_plan_name with the floor plan kinds and price_list_starts_on with the price list kinds, null once the list was removed. changed_by is null when the person left the account"
)]
struct DevelopmentHistoryDto {
    kind: DevelopmentHistoryKindDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    sections: Option<Vec<DevelopmentSectionDto>>,
    /// The name of today, also of a removed one.
    #[serde(skip_serializing_if = "Option::is_none")]
    floor_plan_name: Option<String>,
    #[schema(format = Date)]
    price_list_starts_on: Option<String>,
    changed_by: Option<PropertyAuthorDto>,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct DevelopmentHistoryListResponse {
    data: Vec<DevelopmentHistoryDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
struct SameNameDevelopmentDto {
    id: Uuid,
    name: String,
    developer_name: String,
    district: String,
}

#[derive(Serialize, ToSchema)]
struct DevelopmentErrorDetail {
    #[schema(example = "same_name")]
    code: &'static str,
    message: String,
    field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    development: Option<SameNameDevelopmentDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "development comes only with the code same_name: the one of this account with the same name in the same city. Every other 409 has the usual shape"
)]
pub struct DevelopmentErrorBody {
    error: DevelopmentErrorDetail,
}
