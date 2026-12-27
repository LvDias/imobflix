mod shown;

use std::sync::Arc;

use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::door;
use super::options::{
    CatalogueAreaUnitDto, CatalogueCategoryDto, CatalogueHoldDto, CatalogueSortDto,
    CatalogueTaxPeriodDto,
};
use super::people::CatalogueBrokerDto;
use super::request::{SentAddressRequestDto, requests};
use crate::application::door::not_found;
use crate::application::usecases::finding::{Finding, PhotoRoom};
use crate::context::CatalogueContext;
use crate::infra::database::PostgresCountingRepository;

#[derive(OpenApi)]
#[openapi(paths(
    list_catalogue_places,
    list_catalogue_offers,
    get_catalogue_offer,
    get_catalogue_photo
))]
pub struct ApiDoc;

pub fn router(context: &CatalogueContext) -> Router {
    let finding = Finding {
        door: door(context),
        brokers: context.ports.brokers.clone(),
        offers: context.ports.offers.clone(),
        limits: context.ports.limits.clone(),
        counting: Arc::new(PostgresCountingRepository::new(context.pool.clone())),
        requests: requests(context),
        numbers: context.switches.limits,
        room: PhotoRoom::default(),
    };
    Router::new()
        .route("/catalogue/places", get(list_catalogue_places))
        .route("/catalogue/offers", get(list_catalogue_offers))
        .route("/catalogue/offers/{offer_id}", get(get_catalogue_offer))
        .route(
            "/catalogue/offers/{offer_id}/photos/{catalogue_key}/{width}",
            get(get_catalogue_photo),
        )
        .with_state(finding)
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueCityDto {
    #[schema(example = "GO")]
    state: String,
    #[schema(example = "Goiânia")]
    name: String,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Only what the reader may see. Without a city asked for, categories and districts are empty"
)]
pub struct CataloguePlacesDto {
    cities: Vec<CatalogueCityDto>,
    /// The first city of the profile that has something, or the first of the list. Null when the catalogue is empty.
    first_city: Option<CatalogueCityDto>,
    categories: Vec<CatalogueCategoryDto>,
    districts: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct CataloguePlacesResponse {
    data: CataloguePlacesDto,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueImageDto {
    width: u32,
    height: u32,
    /// WebP, in the same host, only for who may see the offer.
    url: String,
}

#[derive(Serialize, ToSchema)]
pub struct CataloguePhotoDto {
    caption: Option<String>,
    /// From the smallest to the largest, never empty.
    images: Vec<CatalogueImageDto>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "Only the sale. A null field was not informed. Never the address nor the owner"
)]
pub struct CatalogueOfferCardDto {
    id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    title: String,
    category: CatalogueCategoryDto,
    state: String,
    city: String,
    district: String,
    is_reserved: bool,
    price_cents: i64,
    #[schema(example = "82.5")]
    private_area: Option<String>,
    #[schema(example = "82.5")]
    total_area: Option<String>,
    area_unit: CatalogueAreaUnitDto,
    bedrooms: Option<i16>,
    suites: Option<i16>,
    bathrooms: Option<i16>,
    parking_spaces: Option<i16>,
    captor: CatalogueBrokerDto,
    cover: CataloguePhotoDto,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueOfferPageMeta {
    page: u32,
    per_page: u32,
    /// Up to 120.
    total: u32,
    /// There are more than 120, and only a filter reaches them.
    has_more: bool,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueOfferPageResponse {
    data: Vec<CatalogueOfferCardDto>,
    meta: CatalogueOfferPageMeta,
}

#[derive(Serialize, ToSchema)]
pub struct CataloguePropertyTaxDto {
    amount_cents: i64,
    period: CatalogueTaxPeriodDto,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueOfferDto {
    #[serde(flatten)]
    card: CatalogueOfferCardDto,
    description: Option<String>,
    accepts_financing: bool,
    accepts_exchange: bool,
    condominium_fee_cents: Option<i64>,
    property_tax: Option<CataloguePropertyTaxDto>,
    rooms: Option<i16>,
    floors: Option<i16>,
    built_in: Option<i16>,
    furnished: Option<bool>,
    private_bathroom: Option<bool>,
    /// The cover is the first.
    photos: Vec<CataloguePhotoDto>,
    /// Where the captor works.
    captor_cities: Vec<String>,
    /// The day that it came to the catalogue.
    #[schema(format = Date)]
    offered_on: String,
    is_mine: bool,
    /// Only in an own one, which opens also while it is out.
    holds: Vec<CatalogueHoldDto>,
    /// The last one of the account about this offer. Null: it never asked.
    request: Option<SentAddressRequestDto>,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueOfferResponse {
    data: CatalogueOfferDto,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CataloguePlacesQuery {
    /// With city, or neither.
    state: Option<String>,
    city: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CatalogueOffersQuery {
    state: String,
    city: String,
    #[param(inline)]
    category: Option<CatalogueCategoryDto>,
    district: Option<String>,
    #[param(minimum = 0)]
    min_price_cents: Option<i64>,
    #[param(minimum = 0)]
    max_price_cents: Option<i64>,
    #[param(minimum = 1, maximum = 4)]
    min_bedrooms: Option<i16>,
    #[param(minimum = 1, maximum = 4)]
    min_parking_spaces: Option<i16>,
    #[param(inline)]
    sort: Option<CatalogueSortDto>,
    #[param(minimum = 1, maximum = 10)]
    page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/catalogue/places",
    tag = "catalogue",
    operation_id = "listCataloguePlaces",
    params(CataloguePlacesQuery),
    responses(
        (status = 200, description = "The options of the filters", body = CataloguePlacesResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
        (status = 429, description = "rate_limited: too many readings in a minute", body = ErrorBody),
    )
)]
async fn list_catalogue_places(
    State(finding): State<Finding>,
    actor: Actor,
    query: Result<Query<CataloguePlacesQuery>, QueryRejection>,
) -> Result<Json<CataloguePlacesResponse>, UseCaseError> {
    let data = finding.places(&actor, || query?.0.asked()).await?.into();
    Ok(Json(CataloguePlacesResponse { data }))
}

#[utoipa::path(
    get,
    path = "/catalogue/offers",
    tag = "catalogue",
    operation_id = "listCatalogueOffers",
    params(CatalogueOffersQuery),
    responses(
        (status = 200, description = "12 for each page, without the own ones", body = CatalogueOfferPageResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part", body = ErrorBody),
        (status = 422, description = "Without state or city, or an invalid query", body = ErrorBody),
        (status = 429, description = "rate_limited: too many pages in a minute. daily_limit_reached: the pages or the properties of the day or of the 30 days of the account. Nothing of this page was counted", body = ErrorBody),
    )
)]
async fn list_catalogue_offers(
    State(finding): State<Finding>,
    actor: Actor,
    query: Result<Query<CatalogueOffersQuery>, QueryRejection>,
) -> Result<Json<CatalogueOfferPageResponse>, UseCaseError> {
    let shown = finding.list(&actor, || query?.0.asked()).await?;
    Ok(Json(CatalogueOfferPageResponse::try_from(shown)?))
}

#[utoipa::path(
    get,
    path = "/catalogue/offers/{offer_id}",
    tag = "catalogue",
    operation_id = "getCatalogueOffer",
    params(("offer_id" = Uuid, Path)),
    responses(
        (status = 200, description = "What another broker sees", body = CatalogueOfferResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "Closed, out, not for this account, or it never existed. It does not say which", body = ErrorBody),
        (status = 429, description = "daily_limit_reached: the properties opened in the day or in the 30 days of the account", body = ErrorBody),
    )
)]
async fn get_catalogue_offer(
    State(finding): State<Finding>,
    actor: Actor,
    offer_id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<CatalogueOfferResponse>, UseCaseError> {
    let Path(offer_id) = offer_id.map_err(|_| not_found())?;
    let data = finding.open(&actor, offer_id).await?.into();
    Ok(Json(CatalogueOfferResponse { data }))
}

#[utoipa::path(
    get,
    path = "/catalogue/offers/{offer_id}/photos/{catalogue_key}/{width}",
    tag = "catalogue",
    operation_id = "getCataloguePhoto",
    params(("offer_id" = Uuid, Path), ("catalogue_key" = Uuid, Path), ("width" = u32, Path)),
    responses(
        (status = 200, description = "Without metadata, up to 1,024 px. The cover of one shown or opened today, the others of one opened today", body = Vec<u8>, content_type = "image/webp"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The offer is not for this account now, was not opened today, or does not have this photo in this width", body = ErrorBody),
        (status = 503, description = "Too many photos being read now", body = ErrorBody),
    )
)]
async fn get_catalogue_photo(
    State(finding): State<Finding>,
    actor: Actor,
    asked: Result<Path<(Uuid, Uuid, u32)>, PathRejection>,
) -> Result<Response, UseCaseError> {
    let Path(asked) = asked.map_err(|_| not_found())?;
    let photo = finding.photo(&actor, asked).await?;
    Ok(([(header::CONTENT_TYPE, "image/webp")], photo).into_response())
}
