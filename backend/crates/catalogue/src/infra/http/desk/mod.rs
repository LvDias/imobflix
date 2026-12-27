mod shown;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, PageMeta, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::door;
use super::options::{CatalogueAudienceDto, CatalogueHoldDto};
use super::people::{CatalogueBrokerDto, CatalogueCreciBody};
use crate::application::door::not_found;
use crate::application::usecases::desk::CatalogueDesk;
use crate::context::CatalogueContext;

#[derive(OpenApi)]
#[openapi(paths(
    list_catalogue_desk,
    get_catalogue_desk,
    save_catalogue_offer,
    take_out_catalogue_offer,
    confirm_catalogue_offers,
    confirm_catalogue_offer
))]
pub struct ApiDoc;

pub fn router(context: &CatalogueContext) -> Router {
    Router::new()
        .route("/catalogue/desk", get(list_catalogue_desk))
        .route("/catalogue/desk/confirm", post(confirm_catalogue_offers))
        .route(
            "/catalogue/desk/{property_id}",
            get(get_catalogue_desk)
                .put(save_catalogue_offer)
                .delete(take_out_catalogue_offer),
        )
        .route(
            "/catalogue/desk/{property_id}/confirm",
            post(confirm_catalogue_offer),
        )
        .with_state(desk(context))
}

pub fn desk(context: &CatalogueContext) -> CatalogueDesk {
    CatalogueDesk {
        door: door(context),
        desk: context.ports.desk.clone(),
        limits: context.ports.limits.clone(),
    }
}

/// What is not an id is of no property.
fn id(property_id: Result<Path<Uuid>, PathRejection>) -> Result<Uuid, UseCaseError> {
    let Path(property_id) = property_id.map_err(|_| not_found())?;
    Ok(property_id)
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueDeskImageDto {
    width: u32,
    height: u32,
    /// It lasts 10 minutes.
    url: String,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "A property of the account. is_shown: other brokers see it now. It needs an offer and no hold. holds of one that was never offered: what it lacks"
)]
pub struct CatalogueDeskRowDto {
    property_id: Uuid,
    /// Null: it is not in the catalogue.
    offer_id: Option<Uuid>,
    #[schema(example = "IM-0042")]
    code: String,
    title: String,
    /// Empty without a photo.
    cover: Vec<CatalogueDeskImageDto>,
    price_cents: Option<i64>,
    is_shown: bool,
    is_reserved: bool,
    is_on_site: bool,
    /// Null: it is not in the catalogue.
    audience: Option<CatalogueAudienceDto>,
    /// How many were chosen. 0 with everyone.
    reader_count: u32,
    /// The first one is the one to show.
    holds: Vec<CatalogueHoldDto>,
    /// The last day of the authorization in force for sale.
    #[schema(format = Date)]
    authorization_ends_on: Option<String>,
    /// The hour of the backup that it came back from, while it waits for the captor.
    #[serde(with = "time::serde::rfc3339::option")]
    restored_from: Option<OffsetDateTime>,
    /// 0: it never had a copy.
    version: i64,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueDeskRowResponse {
    data: CatalogueDeskRowDto,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueDeskRowsResponse {
    data: Vec<CatalogueDeskRowDto>,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueDeskPageResponse {
    data: Vec<CatalogueDeskRowDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueDeskPhotoDto {
    photo_id: Uuid,
    /// Empty while it is being prepared, or when it failed.
    images: Vec<CatalogueDeskImageDto>,
    is_chosen: bool,
    caption: Option<String>,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "The one copy of the property, which serves the site and the catalogue. copy_title null: automatic_title is shown"
)]
pub struct CatalogueDeskDto {
    #[serde(flatten)]
    row: CatalogueDeskRowDto,
    copy_title: Option<String>,
    automatic_title: String,
    /// The one of the copy, or of the property while it never had one.
    copy_description: Option<String>,
    property_description: Option<String>,
    /// In the order of the property.
    photos: Vec<CatalogueDeskPhotoDto>,
    readers: Vec<CatalogueBrokerDto>,
    /// Chosen ones who do not take part now. Without a name, and saving leaves them out.
    absent_readers: u32,
    /// Somebody asked for the address: who leaves the list loses it.
    has_askers: bool,
    /// The text of the property changed after the one of the copy was checked.
    has_changed_text: bool,
    /// Not seen at the last check, and out of the copy.
    new_photos: u32,
    /// Of the texts and the place of the property that were read here. Saving sends it back.
    source_hash: String,
}

#[derive(Serialize, ToSchema)]
pub struct CatalogueDeskResponse {
    data: CatalogueDeskDto,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CatalogueDeskQuery {
    /// False: the ones that may still be offered. Left out: true.
    is_offered: Option<bool>,
    /// Only the ones that nothing but the check of the texts and of the authorization holds.
    only_ready: Option<bool>,
    /// In the title and the code.
    search: Option<String>,
    page: Option<u32>,
    per_page: Option<u32>,
}

#[derive(Deserialize, ToSchema)]
pub struct ChosenCataloguePhotoBody {
    photo_id: Uuid,
    #[schema(max_length = 120)]
    caption: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "All of it: the photos and the readers that are not here stay out. A null title shows the automatic one. At least one of is_on_site and is_in_catalogue. is_checked: the person read the texts and the photos, and there is no name, phone or address of the owner. confirms_partners: the authorization in force lets other brokers offer it, asked again when it or its file is another one"
)]
pub struct SaveCatalogueOfferBody {
    version: i64,
    /// The one that was read with the texts. The property changed after it: conflict.
    source_hash: String,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required, max_length = 200)]
    title: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required, max_length = 5000)]
    description: Option<String>,
    photos: Vec<ChosenCataloguePhotoBody>,
    is_checked: bool,
    #[serde(default)]
    accepts_findings: bool,
    /// The photos that were shown to be chosen, also the ones left out. Any other one is told as new when it is ready.
    #[serde(default)]
    seen_photo_ids: Vec<Uuid>,
    /// It only comes back as it was: the photos that came after the last check go on being new.
    #[serde(default)]
    keeps_new_photos: bool,
    is_on_site: bool,
    is_in_catalogue: bool,
    audience: CatalogueAudienceDto,
    /// Only with chosen, and at least one.
    #[schema(max_items = 30)]
    readers: Vec<CatalogueCreciBody>,
    #[serde(default)]
    confirms_partners: bool,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TakeOutCatalogueOfferQuery {
    version: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct ConfirmedCatalogueOfferBody {
    property_id: Uuid,
    version: i64,
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "All of them or none")]
pub struct ConfirmCatalogueOffersBody {
    #[schema(min_items = 1, max_items = 200)]
    offers: Vec<ConfirmedCatalogueOfferBody>,
}

#[derive(Deserialize, ToSchema)]
pub struct ConfirmCatalogueOfferBody {
    version: i64,
    /// All the ones that the captor saw and left.
    #[schema(min_items = 1, max_items = 30)]
    readers: Vec<CatalogueCreciBody>,
}

#[utoipa::path(
    get,
    path = "/catalogue/desk",
    tag = "catalogue desk",
    operation_id = "listCatalogueDesk",
    params(CatalogueDeskQuery),
    responses(
        (status = 200, description = "The ones in the catalogue first, then the ones that are out", body = CatalogueDeskPageResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_catalogue_desk(
    State(desk): State<CatalogueDesk>,
    actor: Actor,
    query: Result<Query<CatalogueDeskQuery>, QueryRejection>,
) -> Result<Json<CatalogueDeskPageResponse>, UseCaseError> {
    let (rows, total, page) = desk.list(&actor, || query?.0.asked()).await?;
    Ok(Json(CatalogueDeskPageResponse {
        data: rows.into_iter().map(Into::into).collect(),
        meta: page.meta(total),
    }))
}

#[utoipa::path(
    get,
    path = "/catalogue/desk/{property_id}",
    tag = "catalogue desk",
    operation_id = "getCatalogueDesk",
    params(("property_id" = Uuid, Path)),
    responses(
        (status = 200, description = "What to check before other brokers see it, also for one that was never offered", body = CatalogueDeskResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part, or the property is not of it", body = ErrorBody),
    )
)]
async fn get_catalogue_desk(
    State(desk): State<CatalogueDesk>,
    actor: Actor,
    property_id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<CatalogueDeskResponse>, UseCaseError> {
    let data = desk.draft(&actor, id(property_id)?).await?.into();
    Ok(Json(CatalogueDeskResponse { data }))
}

#[utoipa::path(
    put,
    path = "/catalogue/desk/{property_id}",
    tag = "catalogue desk",
    operation_id = "saveCatalogueOffer",
    params(("property_id" = Uuid, Path)),
    request_body = SaveCatalogueOfferBody,
    responses(
        (status = 200, description = "Offered, or changed", body = CatalogueDeskRowResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part, or the property is not of it", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused, with the message to show: 200 offers already, or our team holds the offer", body = ErrorBody),
        (status = 422, description = "Invalid field; on readers, a CRECI that is not of one broker of the catalogue, or more than 20 new ones; on is_checked, confirms_partners and accepts_findings, what the person did not confirm", body = ErrorBody),
        (status = 429, description = "daily_limit_reached: 20 new CRECIs in the day of the account", body = ErrorBody),
    )
)]
async fn save_catalogue_offer(
    State(desk): State<CatalogueDesk>,
    actor: Actor,
    property_id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SaveCatalogueOfferBody>, JsonRejection>,
) -> Result<Json<CatalogueDeskRowResponse>, UseCaseError> {
    let saved = desk.save(&actor, || Ok(body?.0.asked(id(property_id)?)));
    let data = saved.await?.into();
    Ok(Json(CatalogueDeskRowResponse { data }))
}

#[utoipa::path(
    delete,
    path = "/catalogue/desk/{property_id}",
    tag = "catalogue desk",
    operation_id = "takeOutCatalogueOffer",
    params(("property_id" = Uuid, Path), TakeOutCatalogueOfferQuery),
    responses(
        (status = 200, description = "Out of the catalogue. The texts and the site stay", body = CatalogueDeskRowResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part, or the property is not of it", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first. refused, with the message to show: our team holds the offer", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn take_out_catalogue_offer(
    State(desk): State<CatalogueDesk>,
    actor: Actor,
    property_id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<TakeOutCatalogueOfferQuery>, QueryRejection>,
) -> Result<Json<CatalogueDeskRowResponse>, UseCaseError> {
    let taken = desk.take_out(&actor, || Ok((id(property_id)?, query?.0.version)));
    let data = taken.await?.into();
    Ok(Json(CatalogueDeskRowResponse { data }))
}

#[utoipa::path(
    post,
    path = "/catalogue/desk/confirm",
    tag = "catalogue desk",
    operation_id = "confirmCatalogueOffers",
    request_body = ConfirmCatalogueOffersBody,
    responses(
        (status = 200, description = "After a restore, the offers to everyone appear again", body = CatalogueDeskRowsResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part, or a property is not of it", body = ErrorBody),
        (status = 409, description = "One of them changed, and none was confirmed", body = ErrorBody),
        (status = 422, description = "One of them is to chosen brokers, and none was confirmed", body = ErrorBody),
    )
)]
async fn confirm_catalogue_offers(
    State(desk): State<CatalogueDesk>,
    actor: Actor,
    body: Result<Json<ConfirmCatalogueOffersBody>, JsonRejection>,
) -> Result<Json<CatalogueDeskRowsResponse>, UseCaseError> {
    let confirmed = desk.confirm_everyone(&actor, || {
        let offers = body?.0.offers.into_iter();
        Ok(offers
            .map(|offer| (offer.property_id, offer.version))
            .collect())
    });
    let data = confirmed.await?.into_iter().map(Into::into).collect();
    Ok(Json(CatalogueDeskRowsResponse { data }))
}

#[utoipa::path(
    post,
    path = "/catalogue/desk/{property_id}/confirm",
    tag = "catalogue desk",
    operation_id = "confirmCatalogueOffer",
    params(("property_id" = Uuid, Path)),
    request_body = ConfirmCatalogueOfferBody,
    responses(
        (status = 200, description = "After a restore, one offer to chosen brokers appears again, only to the ones sent", body = CatalogueDeskRowResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account does not take part, or the property is not of it", body = ErrorBody),
        (status = 409, description = "Someone else changed it first", body = ErrorBody),
        (status = 422, description = "Without readers, a CRECI that is not of one broker of the catalogue, or more than 20 new ones", body = ErrorBody),
        (status = 429, description = "daily_limit_reached: 20 new CRECIs in the day of the account", body = ErrorBody),
    )
)]
async fn confirm_catalogue_offer(
    State(desk): State<CatalogueDesk>,
    actor: Actor,
    property_id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<ConfirmCatalogueOfferBody>, JsonRejection>,
) -> Result<Json<CatalogueDeskRowResponse>, UseCaseError> {
    let confirmed = desk.confirm_chosen(&actor, || {
        let property_id = id(property_id)?;
        let Json(body) = body?;
        let readers = body.readers.into_iter().map(Into::into).collect();
        Ok((property_id, body.version, readers))
    });
    let data = confirmed.await?.into();
    Ok(Json(CatalogueDeskRowResponse { data }))
}
