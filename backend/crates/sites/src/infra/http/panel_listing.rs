use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, PageMeta, UseCaseError};
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::listing::SiteImageDto;
use super::options::{SitePropertyHoldDto, SitePurposeDto, SitePurposeHoldDto};
use super::{found, panel_door};
use crate::application::ports::{
    ChosenPhoto, DraftPhoto, ListingDraft, ListingRow, ListingRowFilter, PurposeState, SaveListing,
    TemporaryImage,
};
use crate::application::repositories::traits::SiteRepository;
use crate::application::usecases::listing::MyListingsUseCase;
use crate::context::SitesContext;
use crate::enterprise::value_objects::listing_code::code;

#[derive(OpenApi)]
#[openapi(paths(
    list_my_site_listings,
    get_my_site_listing,
    save_my_site_listing,
    take_off_my_site_listing,
    set_site_highlights
))]
pub struct ApiDoc;

type ListingState = State<Arc<MyListingsUseCase>>;

pub fn router(context: &SitesContext, sites: Arc<dyn SiteRepository>) -> Router {
    let door = panel_door(context, sites);
    let listings = MyListingsUseCase::new(door, context.desk.clone());
    Router::new()
        .route("/site/listings", get(list_my_site_listings))
        .route(
            "/site/listings/{property_id}",
            get(get_my_site_listing)
                .put(save_my_site_listing)
                .delete(take_off_my_site_listing),
        )
        .route("/site/highlights", put(set_site_highlights))
        .with_state(Arc::new(listings))
}

fn images(images: Vec<TemporaryImage>) -> Vec<SiteImageDto> {
    let images = images.into_iter().map(|image| SiteImageDto {
        width: image.size.width,
        height: image.size.height,
        url: image.url,
    });
    images.collect()
}

#[derive(Serialize, ToSchema)]
pub struct MySiteListingPurposeDto {
    purpose: SitePurposeDto,
    /// The sale price, or the rent of a month.
    price_cents: Option<i64>,
    /// Empty: open. The first one is the one to show.
    holds: Vec<SitePurposeHoldDto>,
    /// The last day of the authorization that counts for it. With authorization_over, the day it was over.
    #[schema(format = Date)]
    authorization_ends_on: Option<String>,
}

impl From<PurposeState> for MySiteListingPurposeDto {
    fn from(state: PurposeState) -> Self {
        Self {
            purpose: state.purpose.into(),
            price_cents: state.price_cents,
            holds: state.holds.into_iter().map(Into::into).collect(),
            authorization_ends_on: state.authorization_ends_on.map(|day| day.to_string()),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "is_shown: the public sees it when the site is on. It needs no hold of the property and at least one purpose without any. purposes has only the ones of the property"
)]
pub struct MySiteListingRowDto {
    property_id: Uuid,
    #[schema(example = "IM-0042")]
    code: String,
    title: String,
    /// Empty without a photo. The addresses last 10 minutes.
    cover: Vec<SiteImageDto>,
    is_chosen: bool,
    is_shown: bool,
    is_reserved: bool,
    holds: Vec<SitePropertyHoldDto>,
    purposes: Vec<MySiteListingPurposeDto>,
    #[schema(minimum = 1, maximum = 6)]
    highlight_position: Option<i16>,
    /// The text of the property changed after the one of the site was checked.
    has_changed_text: bool,
    /// Photos of the property that nobody chose nor left out.
    new_photos: u32,
    /// 0: it was never chosen.
    version: i64,
}

impl From<ListingRow> for MySiteListingRowDto {
    fn from(row: ListingRow) -> Self {
        Self {
            is_shown: row.is_shown(),
            property_id: row.property_id,
            code: code(row.code_number),
            title: row.title,
            cover: images(row.cover),
            is_chosen: row.is_chosen,
            is_reserved: row.is_reserved,
            holds: row.holds.into_iter().map(Into::into).collect(),
            purposes: row.purposes.into_iter().map(Into::into).collect(),
            highlight_position: row.highlight_position,
            has_changed_text: row.has_changed_text,
            new_photos: row.new_photos,
            version: row.version,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct MySiteListingRowResponse {
    pub data: MySiteListingRowDto,
}

#[derive(Serialize, ToSchema)]
pub struct MySiteListingPageResponse {
    pub data: Vec<MySiteListingRowDto>,
    pub meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
pub struct MySiteListingPhotoDto {
    photo_id: Uuid,
    /// The addresses last 10 minutes. Empty while it is being prepared, or when it failed.
    images: Vec<SiteImageDto>,
    is_chosen: bool,
    /// The one of the site, or of the property while it was never chosen.
    caption: Option<String>,
}

impl From<DraftPhoto> for MySiteListingPhotoDto {
    fn from(photo: DraftPhoto) -> Self {
        Self {
            photo_id: photo.photo_id,
            images: images(photo.images),
            is_chosen: photo.is_chosen,
            caption: photo.caption,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct MySiteListingDto {
    #[serde(flatten)]
    row: MySiteListingRowDto,
    /// Null: automatic_title is shown.
    site_title: Option<String>,
    automatic_title: String,
    /// The one of the site, or of the property while it was never chosen.
    site_description: Option<String>,
    property_description: Option<String>,
    /// In the order of the property.
    photos: Vec<MySiteListingPhotoDto>,
    /// Of the texts and the place of the property that were read here. Saving sends it back.
    source_hash: String,
}

impl From<ListingDraft> for MySiteListingDto {
    fn from(draft: ListingDraft) -> Self {
        Self {
            row: draft.row.into(),
            site_title: draft.title,
            automatic_title: draft.automatic_title,
            site_description: draft.description,
            property_description: draft.property_description,
            photos: draft.photos.into_iter().map(Into::into).collect(),
            source_hash: draft.source_hash,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct MySiteListingResponse {
    pub data: MySiteListingDto,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MySiteListingsQuery {
    /// False: the ones that may still be chosen. Left out: true.
    pub is_chosen: Option<bool>,
    /// Only the ones that nothing but the check of the texts holds.
    pub only_ready: Option<bool>,
    /// Only the ones with something out: the property, or one of its purposes while the other one goes on. Each has the
    /// reason in its holds. Only among the chosen ones.
    pub has_hold: Option<bool>,
    /// In the title and the code.
    pub search: Option<String>,
    pub page: Option<u32>,
    pub per_page: Option<u32>,
}

impl From<MySiteListingsQuery> for ListingRowFilter {
    fn from(query: MySiteListingsQuery) -> Self {
        let search = query.search.map(|search| search.trim().to_string());
        Self {
            is_chosen: query.is_chosen.unwrap_or(true),
            only_ready: query.only_ready.unwrap_or_default(),
            has_hold: query.has_hold.unwrap_or_default(),
            search: search.filter(|search| !search.is_empty()),
        }
    }
}

#[derive(Deserialize, ToSchema)]
pub struct ChosenSitePhotoBody {
    photo_id: Uuid,
    #[schema(max_length = 120)]
    caption: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "All of it: the photos that are not here stay out. A null title shows the automatic one. is_checked: the person read the texts and the photos, and there is no name, phone or address of the owner"
)]
pub struct SaveMySiteListingBody {
    version: i64,
    /// The one that was read with the texts. The property changed after it: conflict.
    source_hash: String,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required, max_length = 200)]
    title: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required, max_length = 5000)]
    description: Option<String>,
    photos: Vec<ChosenSitePhotoBody>,
    is_checked: bool,
    #[serde(default)]
    accepts_findings: bool,
    /// The photos that were shown to be chosen, also the ones left out. Any other one is told as new when it is ready.
    #[serde(default)]
    seen_photo_ids: Vec<Uuid>,
    /// It only comes back as it was: the photos that came after the last check go on being new.
    #[serde(default)]
    keeps_new_photos: bool,
}

impl SaveMySiteListingBody {
    pub fn request(self, property_id: Uuid) -> SaveListing {
        let photos = self.photos.into_iter().map(|photo| ChosenPhoto {
            photo_id: photo.photo_id,
            caption: photo.caption,
        });
        SaveListing {
            property_id,
            version: self.version,
            source_hash: self.source_hash,
            title: self.title,
            description: self.description,
            photos: photos.collect(),
            is_checked: self.is_checked,
            accepts_findings: self.accepts_findings,
            seen_photo_ids: self.seen_photo_ids,
            keeps_new_photos: self.keeps_new_photos,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TakeOffMySiteListingQuery {
    pub version: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct SetSiteHighlightsBody {
    /// All of them, in order.
    #[schema(max_items = 6)]
    pub property_ids: Vec<Uuid>,
}

#[utoipa::path(
    get,
    path = "/site/listings",
    tag = "site listing",
    operation_id = "listMySiteListings",
    params(MySiteListingsQuery),
    responses(
        (status = 200, description = "The ones that wait for a check first, then the ones on the site and the ones that are out", body = MySiteListingPageResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_my_site_listings(
    State(listings): ListingState,
    actor: Actor,
    query: Result<Query<MySiteListingsQuery>, QueryRejection>,
) -> Result<Json<MySiteListingPageResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = (query.page, query.per_page);
    let listed = listings.list(&actor, query.into(), page).await?;
    Ok(Json(MySiteListingPageResponse {
        data: listed.data.into_iter().map(Into::into).collect(),
        meta: listed.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/site/listings/{property_id}",
    tag = "site listing",
    operation_id = "getMySiteListing",
    params(("property_id" = Uuid, Path)),
    responses(
        (status = 200, description = "What to check before it goes to the site, also for one that was never chosen", body = MySiteListingResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site, or the property is not of it", body = ErrorBody),
    )
)]
async fn get_my_site_listing(
    State(listings): ListingState,
    actor: Actor,
    property_id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<MySiteListingResponse>, UseCaseError> {
    let draft = listings.draft(&actor, found(property_id)?).await?;
    let data = draft.into();
    Ok(Json(MySiteListingResponse { data }))
}

#[utoipa::path(
    put,
    path = "/site/listings/{property_id}",
    tag = "site listing",
    operation_id = "saveMySiteListing",
    params(("property_id" = Uuid, Path)),
    request_body = SaveMySiteListingBody,
    responses(
        (status = 200, description = "Chosen, or changed", body = MySiteListingRowResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site, or the property is not of it", body = ErrorBody),
        (status = 409, description = "conflict: someone else saved it first, or the property changed after it was read. refused, with the message to show: the site already has 200 properties", body = ErrorBody),
        (status = 422, description = "Invalid field; on is_checked, nobody said that the texts were checked; on accepts_findings, a text looks like it has a phone, a document, an e-mail, the address or a price, with what was found in the message", body = ErrorBody),
    )
)]
async fn save_my_site_listing(
    State(listings): ListingState,
    actor: Actor,
    property_id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<SaveMySiteListingBody>, JsonRejection>,
) -> Result<Json<MySiteListingRowResponse>, UseCaseError> {
    let listing = body?.0.request(found(property_id)?);
    let data = listings.save(&actor, listing).await?.into();
    Ok(Json(MySiteListingRowResponse { data }))
}

#[utoipa::path(
    delete,
    path = "/site/listings/{property_id}",
    tag = "site listing",
    operation_id = "takeOffMySiteListing",
    params(("property_id" = Uuid, Path), TakeOffMySiteListingQuery),
    responses(
        (status = 200, description = "Out of the site. The texts stay", body = MySiteListingRowResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site, or the property is not of it", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn take_off_my_site_listing(
    State(listings): ListingState,
    actor: Actor,
    property_id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<TakeOffMySiteListingQuery>, QueryRejection>,
) -> Result<Json<MySiteListingRowResponse>, UseCaseError> {
    let property_id = found(property_id)?;
    let version = query?.0.version;
    let row = listings.take_off(&actor, property_id, version).await?;
    let data = row.into();
    Ok(Json(MySiteListingRowResponse { data }))
}

#[utoipa::path(
    put,
    path = "/site/highlights",
    tag = "site listing",
    operation_id = "setSiteHighlights",
    request_body = SetSiteHighlightsBody,
    responses(
        (status = 204, description = "Saved. The last one wins"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 422, description = "More than 6, a repeated one, or one that was not chosen", body = ErrorBody),
    )
)]
async fn set_site_highlights(
    State(listings): ListingState,
    actor: Actor,
    body: Result<Json<SetSiteHighlightsBody>, JsonRejection>,
) -> Result<StatusCode, UseCaseError> {
    let property_ids = body?.0.property_ids;
    listings.highlight(&actor, &property_ids).await?;
    Ok(StatusCode::NO_CONTENT)
}
