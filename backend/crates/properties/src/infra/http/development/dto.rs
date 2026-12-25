use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use shared_kernel::{PageMeta, UseCaseError};
use time::macros::format_description;
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::{
    DevelopmentEvent, DevelopmentFilter, DevelopmentSort, PriceListNotice, RemovedDevelopment,
    SameName, StoredDevelopment,
};
use crate::application::usecases::development::DevelopmentDetails;
use crate::application::usecases::development::changes::DevelopmentChanges;
use crate::application::usecases::development::register::RegisterDevelopmentRequest;
use crate::application::usecases::development::rename_developer::RenameDeveloperRequest;
use crate::application::usecases::development::update::UpdateDevelopmentRequest;
use crate::application::usecases::photo::PhotoView;
use crate::enterprise::entities::{
    AreaRange, Developer, DevelopmentData, Overview, PriceList, PriceListState, PricedPlan,
};
use crate::enterprise::value_objects::DevelopmentEventKind;
use crate::infra::http::floor_plan::dto::FloorPlanDto;
use crate::infra::http::options::{
    DevelopmentHistoryKindDto, DevelopmentMissingDto, DevelopmentSectionDto, DevelopmentSortDto,
    DevelopmentWorksDto, PriceListStateDto, PropertyAreaUnitDto, PropertyCategoryDto, sent,
};
use crate::infra::http::photo::dto::PropertyPhotoDto;
use crate::infra::http::price_list::dto::PriceListDto;
use crate::infra::http::property::dto::{PropertyAuthorDto, parsed, shown_area};

fn month(value: String) -> Result<Date, UseCaseError> {
    let first_day = format!("{value}-01");
    Date::parse(&first_day, format_description!("[year]-[month]-[day]"))
        .map_err(|_| UseCaseError::validation("delivery_month", "Informe um mês válido."))
}

fn shown_month(day: Option<Date>) -> Option<String> {
    day.map(|day| format!("{:04}-{:02}", day.year(), u8::from(day.month())))
}

fn author(name: Option<String>) -> Option<PropertyAuthorDto> {
    name.map(|name| PropertyAuthorDto { name })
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

impl From<RegisterDevelopmentBody> for RegisterDevelopmentRequest {
    fn from(body: RegisterDevelopmentBody) -> Self {
        let place = [body.state, body.city, body.district];
        let category = body.category.into();
        Self {
            action_id: body.action_id,
            data: DevelopmentData::new(body.name, body.developer_name, category, place),
            accepts_same_name: body.accepts_same_name,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Omit a field to keep the saved value. Null clears it, except in name, developer_name, category, state, city and district, where it is the same as omitting. Send developer_name only when the person changed it: it chooses another developer, or a new one, for this development only, and renameDeveloper corrects the name in all of them. private_notes must not have the name of a customer: anonymizing somebody does not look there"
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

impl UpdateDevelopmentBody {
    pub fn request(self, id: Uuid) -> Result<UpdateDevelopmentRequest, UseCaseError> {
        Ok(UpdateDevelopmentRequest {
            id,
            version: self.version,
            accepts_same_name: self.accepts_same_name,
            changes: DevelopmentChanges {
                name: self.name,
                developer_name: self.developer_name,
                category: self.category.map(Into::into),
                works: self.works.map(|works| works.map(Into::into)),
                delivery_month: parsed(self.delivery_month, month)?,
                registration_number: self.registration_number,
                differentials: self.differentials.map(Option::unwrap_or_default),
                state: self.state,
                city: self.city,
                district: self.district,
                zip_code: self.zip_code,
                street: self.street,
                number: self.number,
                complement: self.complement,
                reference_points: self.reference_points.map(Option::unwrap_or_default),
                description: self.description,
                private_notes: self.private_notes,
            },
        })
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DevelopmentVersionQuery {
    pub version: i64,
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

impl From<ListDevelopmentsQuery> for DevelopmentFilter {
    fn from(query: ListDevelopmentsQuery) -> Self {
        Self {
            text: query.text,
            state: query.state,
            city: query.city,
            district: query.district,
            works: query.works.map(Into::into),
            bedrooms_from: query.bedrooms_from,
            price_from: query.price_from,
            price_to: query.price_to,
            sort: query.sort.map_or(DevelopmentSort::Updated, Into::into),
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListDevelopersQuery {
    pub page: Option<u32>,
    pub per_page: Option<u32>,
    #[param(max_length = 120)]
    pub text: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct RenameDeveloperBody {
    version: i64,
    #[schema(max_length = 120)]
    name: String,
}

impl RenameDeveloperBody {
    pub fn request(self, id: Uuid) -> RenameDeveloperRequest {
        RenameDeveloperRequest {
            id,
            version: self.version,
            name: self.name,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct DeveloperDto {
    id: Uuid,
    version: i64,
    name: String,
    /// Without the removed ones.
    developments_count: i64,
}

impl From<Developer> for DeveloperDto {
    fn from(developer: Developer) -> Self {
        Self {
            id: developer.id,
            version: developer.version,
            name: developer.name,
            developments_count: developer.developments_count,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct DeveloperResponse {
    data: DeveloperDto,
}

impl From<Developer> for DeveloperResponse {
    fn from(developer: Developer) -> Self {
        Self {
            data: developer.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct DeveloperListResponse {
    data: Vec<DeveloperDto>,
    meta: PageMeta,
}

impl DeveloperListResponse {
    pub fn new(items: Vec<Developer>, meta: PageMeta) -> Self {
        Self {
            data: items.into_iter().map(Into::into).collect(),
            meta,
        }
    }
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

impl From<AreaRange> for DevelopmentAreaRangeDto {
    fn from(range: AreaRange) -> Self {
        let text = |area| shown_area(Some(area)).unwrap_or_default();
        Self {
            from: text(range.from),
            to: text(range.to),
            unit: range.unit.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct DevelopmentBedroomsRangeDto {
    from: i16,
    to: i16,
}

impl From<(i16, i16)> for DevelopmentBedroomsRangeDto {
    fn from((from, to): (i16, i16)) -> Self {
        Self { from, to }
    }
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

impl DevelopmentDto {
    /// `covers` by floor plan.
    fn new(details: DevelopmentDetails, mut covers: HashMap<Uuid, PhotoView>) -> Self {
        let stored = details.stored;
        let current_id = stored.price_list.as_ref().map(|list| list.id);
        let shown = |list: PriceList| {
            let state = list.state(current_id, details.today);
            let saved_by = details.names.get(&list.saved_by_member_id).cloned();
            PriceListDto::new(list, state, saved_by)
        };
        let overview = Overview::of(&stored.floor_plans);
        let record = stored.development.record().clone();
        let data = record.data;
        let missing = data.missing(
            !stored.floor_plans.is_empty(),
            current_id.is_some(),
            stored.photos_count > 0,
        );
        let with_cover = |plan: PricedPlan| {
            let cover = covers.remove(&plan.floor_plan.record().id);
            FloorPlanDto::new(plan, cover)
        };
        Self {
            id: record.id,
            version: record.version,
            catalog_version: record.catalog_version,
            is_delivery_overdue: data.is_delivery_overdue(details.today),
            name: data.name,
            developer: stored.developer.into(),
            category: data.category.into(),
            works: data.works.map(Into::into),
            delivery_month: shown_month(data.delivery_month),
            registration_number: data.registration_number,
            differentials: data.differentials,
            state: data.state,
            city: data.city,
            district: data.district,
            zip_code: data.zip_code,
            street: data.street,
            number: data.number,
            complement: data.complement,
            reference_points: data.reference_points,
            description: data.description,
            private_notes: details.shows_private_notes.then_some(data.private_notes),
            missing: missing.into_iter().map(Into::into).collect(),
            can_manage: details.can_manage,
            lowest_price_cents: overview.lowest_price_cents,
            has_only_unavailable_plans: overview.has_only_unavailable_plans,
            area_range: overview.area_range.map(Into::into),
            bedrooms_range: overview.bedrooms_range.map(Into::into),
            price_list: stored.price_list.map(&shown),
            next_price_list: stored.next_price_list.map(&shown),
            price_lists_count: stored.price_lists_count,
            floor_plans: stored.floor_plans.into_iter().map(with_cover).collect(),
            created_at: stored.created_at,
            updated_at: stored.updated_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct DevelopmentResponse {
    data: DevelopmentDto,
}

impl DevelopmentResponse {
    pub fn new(details: DevelopmentDetails, covers: HashMap<Uuid, PhotoView>) -> Self {
        Self {
            data: DevelopmentDto::new(details, covers),
        }
    }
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

impl DevelopmentSummaryDto {
    fn new(stored: StoredDevelopment, cover: Option<PhotoView>, today: Date) -> Self {
        let overview = Overview::of(&stored.floor_plans);
        let record = stored.development.record().clone();
        let data = record.data;
        let state = |list: PriceList| list.state(Some(list.id), today).into();
        Self {
            cover: cover.map(Into::into),
            id: record.id,
            name: data.name,
            developer_name: data.developer_name,
            category: data.category.into(),
            works: data.works.map(Into::into),
            delivery_month: shown_month(data.delivery_month),
            state: data.state,
            city: data.city,
            district: data.district,
            lowest_price_cents: overview.lowest_price_cents,
            has_only_unavailable_plans: overview.has_only_unavailable_plans,
            price_list_state: stored.price_list.map(state),
            area_range: overview.area_range.map(Into::into),
            bedrooms_range: overview.bedrooms_range.map(Into::into),
            updated_at: stored.updated_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct DevelopmentListResponse {
    data: Vec<DevelopmentSummaryDto>,
    meta: PageMeta,
}

impl DevelopmentListResponse {
    pub fn new(
        items: Vec<StoredDevelopment>,
        mut covers: HashMap<Uuid, PhotoView>,
        today: Date,
        meta: PageMeta,
    ) -> Self {
        let shown = |stored: StoredDevelopment| {
            let cover = covers.remove(&stored.development.record().id);
            DevelopmentSummaryDto::new(stored, cover, today)
        };
        Self {
            data: items.into_iter().map(shown).collect(),
            meta,
        }
    }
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

impl From<(RemovedDevelopment, Option<String>)> for RemovedDevelopmentDto {
    fn from((removed, removed_by): (RemovedDevelopment, Option<String>)) -> Self {
        Self {
            id: removed.id,
            name: removed.name,
            developer_name: removed.developer_name,
            district: removed.district,
            city: removed.city,
            removed_at: removed.removed_at,
            removed_by: author(removed_by),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct RemovedDevelopmentListResponse {
    data: Vec<RemovedDevelopmentDto>,
    meta: PageMeta,
}

impl RemovedDevelopmentListResponse {
    pub fn new(items: Vec<(RemovedDevelopment, Option<String>)>, meta: PageMeta) -> Self {
        Self {
            data: items.into_iter().map(Into::into).collect(),
            meta,
        }
    }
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

impl PriceListNoticeListResponse {
    pub fn new(notices: Vec<PriceListNotice>, today: Date, meta: PageMeta) -> Self {
        let shown = |notice: PriceListNotice| PriceListNoticeDto {
            development_id: notice.development_id,
            development_name: notice.development_name,
            // Only one that started and has no newer one is noticed.
            state: match notice.ends_on < today {
                true => PriceListState::Expired.into(),
                false => PriceListState::InForce.into(),
            },
            ends_on: notice.ends_on.to_string(),
        };
        Self {
            data: notices.into_iter().map(shown).collect(),
            meta,
        }
    }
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

impl From<(DevelopmentEvent, Option<String>)> for DevelopmentHistoryDto {
    fn from((event, changed_by): (DevelopmentEvent, Option<String>)) -> Self {
        let sections = event.sections.into_iter().map(Into::into).collect();
        let starts_on = event.price_list_starts_on;
        Self {
            kind: event.kind.into(),
            sections: (event.kind == DevelopmentEventKind::Updated).then_some(sections),
            floor_plan_name: event.floor_plan_name,
            price_list_starts_on: starts_on.map(|day| day.to_string()),
            changed_by: author(changed_by),
            changed_at: event.changed_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct DevelopmentHistoryListResponse {
    data: Vec<DevelopmentHistoryDto>,
    meta: PageMeta,
}

impl DevelopmentHistoryListResponse {
    pub fn new(items: Vec<(DevelopmentEvent, Option<String>)>, meta: PageMeta) -> Self {
        Self {
            data: items.into_iter().map(Into::into).collect(),
            meta,
        }
    }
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

impl From<SameName> for DevelopmentErrorBody {
    fn from(same: SameName) -> Self {
        Self {
            error: DevelopmentErrorDetail {
                code: "same_name",
                message: "Já existe um empreendimento com este nome nesta cidade.".into(),
                field: Some("name".into()),
                development: Some(SameNameDevelopmentDto {
                    id: same.id,
                    name: same.name,
                    developer_name: same.developer_name,
                    district: same.district,
                }),
            },
        }
    }
}
