use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::infra::http::options::{PropertyAreaUnitDto, PropertyCategoryDto};
use crate::infra::http::photo::dto::PropertyPhotoDto;

#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum FloorPlanAvailabilityDto {
    Available,
    FewUnits,
    Unavailable,
}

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

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "action_id is made once per form: a repetition by the same person answers the first floor plan"
)]
pub struct AddFloorPlanBody {
    action_id: Uuid,
    floor_plan: FloorPlanTerms,
}

#[derive(Deserialize, ToSchema)]
pub struct UpdateFloorPlanBody {
    version: i64,
    floor_plan: FloorPlanTerms,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "Renews the day of the last check. Sending the availability that it already has only renews the day"
)]
pub struct SetFloorPlanAvailabilityBody {
    version: i64,
    availability: FloorPlanAvailabilityDto,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "What the developer informed, never a simulation")]
struct FloorPlanPriceDto {
    price_cents: i64,
    down_payment_cents: Option<i64>,
    /// By month.
    installment_cents: Option<i64>,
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

#[derive(Serialize, ToSchema)]
pub struct FloorPlanResponse {
    data: FloorPlanDto,
}
