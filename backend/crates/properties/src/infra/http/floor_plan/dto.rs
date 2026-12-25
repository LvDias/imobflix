use serde::{Deserialize, Serialize};
use shared_kernel::UseCaseError;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::application::usecases::floor_plan::add::AddFloorPlanRequest;
use crate::application::usecases::floor_plan::set_availability::SetFloorPlanAvailabilityRequest;
use crate::application::usecases::floor_plan::update::UpdateFloorPlanRequest;
use crate::application::usecases::photo::PhotoView;
use crate::enterprise::entities::{FloorPlanData, PlanPrice, PricedPlan};
use crate::infra::http::options::{
    FloorPlanAvailabilityDto, PropertyAreaUnitDto, PropertyCategoryDto,
};
use crate::infra::http::photo::dto::PropertyPhotoDto;
use crate::infra::http::property::dto::{area, shown_area, small};

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "The whole floor plan: a field left out is saved empty. One that the category does not have is refused. name is the kind (2 quartos com suíte), never the number of a unit. There is no price here: it belongs to the price list"
)]
pub struct FloorPlanTerms {
    #[schema(max_length = 120)]
    name: String,
    category: PropertyCategoryDto,
    #[schema(example = "82.5")]
    private_area: Option<String>,
    #[schema(example = "82.5")]
    total_area: Option<String>,
    bedrooms: Option<i64>,
    suites: Option<i64>,
    bathrooms: Option<i64>,
    parking_spaces: Option<i64>,
    rooms: Option<i64>,
    floors: Option<i64>,
    private_bathroom: Option<bool>,
    availability: FloorPlanAvailabilityDto,
}

impl TryFrom<FloorPlanTerms> for FloorPlanData {
    type Error = UseCaseError;

    fn try_from(terms: FloorPlanTerms) -> Result<Self, UseCaseError> {
        let size = |field, value: Option<String>| value.map(|value| area(field, value)).transpose();
        let count = |field, value: Option<i64>| value.map(|value| small(field, value)).transpose();
        Ok(Self {
            name: terms.name,
            category: terms.category.into(),
            private_area: size("private_area", terms.private_area)?,
            total_area: size("total_area", terms.total_area)?,
            bedrooms: count("bedrooms", terms.bedrooms)?,
            suites: count("suites", terms.suites)?,
            bathrooms: count("bathrooms", terms.bathrooms)?,
            parking_spaces: count("parking_spaces", terms.parking_spaces)?,
            rooms: count("rooms", terms.rooms)?,
            floors: count("floors", terms.floors)?,
            private_bathroom: terms.private_bathroom,
            availability: terms.availability.into(),
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "action_id is made once per form: a repetition by the same person answers the first floor plan"
)]
pub struct AddFloorPlanBody {
    action_id: Uuid,
    floor_plan: FloorPlanTerms,
}

impl AddFloorPlanBody {
    pub fn request(self, development_id: Uuid) -> Result<AddFloorPlanRequest, UseCaseError> {
        Ok(AddFloorPlanRequest {
            development_id,
            action_id: self.action_id,
            data: self.floor_plan.try_into()?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateFloorPlanBody {
    version: i64,
    floor_plan: FloorPlanTerms,
}

impl UpdateFloorPlanBody {
    pub fn request(self, ids: (Uuid, Uuid)) -> Result<UpdateFloorPlanRequest, UseCaseError> {
        Ok(UpdateFloorPlanRequest {
            ids,
            version: self.version,
            data: self.floor_plan.try_into()?,
        })
    }
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Renews the day of the last check. Sending the availability that it already has only renews the day"
)]
pub struct SetFloorPlanAvailabilityBody {
    version: i64,
    availability: FloorPlanAvailabilityDto,
}

impl SetFloorPlanAvailabilityBody {
    pub fn request(self, ids: (Uuid, Uuid)) -> SetFloorPlanAvailabilityRequest {
        SetFloorPlanAvailabilityRequest {
            ids,
            version: self.version,
            availability: self.availability.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "What the developer informed, never a simulation")]
struct FloorPlanPriceDto {
    price_cents: i64,
    down_payment_cents: Option<i64>,
    /// By month.
    installment_cents: Option<i64>,
}

impl From<PlanPrice> for FloorPlanPriceDto {
    fn from(price: PlanPrice) -> Self {
        Self {
            price_cents: price.price_cents,
            down_payment_cents: price.down_payment_cents,
            installment_cents: price.installment_cents,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "price is the one of price_list of the development, also when it expired, and null when that list has none for this floor plan: never the one of an earlier list. Areas are decimal text with a dot; total_area is in total_area_unit"
)]
pub struct FloorPlanDto {
    id: Uuid,
    version: i64,
    name: String,
    category: PropertyCategoryDto,
    private_area: Option<String>,
    total_area: Option<String>,
    total_area_unit: PropertyAreaUnitDto,
    bedrooms: Option<i16>,
    suites: Option<i16>,
    bathrooms: Option<i16>,
    parking_spaces: Option<i16>,
    rooms: Option<i16>,
    floors: Option<i16>,
    private_bathroom: Option<bool>,
    availability: FloorPlanAvailabilityDto,
    /// The day of the last check.
    #[schema(format = Date)]
    checked_on: String,
    price: Option<FloorPlanPriceDto>,
    /// The first photo that is ready.
    cover: Option<PropertyPhotoDto>,
    photos_count: i64,
}

impl FloorPlanDto {
    pub fn new(plan: PricedPlan, cover: Option<PhotoView>) -> Self {
        let record = plan.floor_plan.record().clone();
        let data = record.data;
        Self {
            id: record.id,
            version: record.version,
            name: data.name,
            category: data.category.into(),
            private_area: shown_area(data.private_area),
            total_area: shown_area(data.total_area),
            total_area_unit: data.category.total_area_unit().into(),
            bedrooms: data.bedrooms,
            suites: data.suites,
            bathrooms: data.bathrooms,
            parking_spaces: data.parking_spaces,
            rooms: data.rooms,
            floors: data.floors,
            private_bathroom: data.private_bathroom,
            availability: data.availability.into(),
            checked_on: record.checked_on.to_string(),
            price: plan.price.map(Into::into),
            cover: cover.map(Into::into),
            photos_count: plan.photos_count,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct FloorPlanResponse {
    data: FloorPlanDto,
}

impl FloorPlanResponse {
    pub fn new(plan: PricedPlan, cover: Option<PhotoView>) -> Self {
        Self {
            data: FloorPlanDto::new(plan, cover),
        }
    }
}
