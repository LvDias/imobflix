use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{ClientIp, ErrorBody, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::listing::{
    PhotoPlace, SiteHighlightsDto, SiteImageDto, SiteListingPageResponse, SiteListingResponse,
    SitePurposeCountDto,
};
use super::look::SiteLookDto;
use super::options::{SiteAccentDto, SiteCategoryDto, SiteListingSortDto, SitePurposeDto};
use super::{found, portrait_files, webp};
use crate::application::door::{OpenSite, PublicDoor, no_site};
use crate::application::pages::{ListingsRequest, ShownHome, SitePages};
use crate::application::portraits::ImageRoom;
use crate::application::ports::{Broker, BrokerCreci, ShownForm};
use crate::application::repositories::traits::SiteRepository;
use crate::application::usecases::public::read::{PublicReading, PublicSite, SiteMap};
use crate::application::usecases::public::receive_lead::{LeadFields, ReceiveLeadUseCase};
use crate::application::usecases::public::resolve::{Resolution, ResolveRequest, ResolveUseCase};
use crate::context::SitesContext;
use crate::enterprise::entities::{Portrait, Site};
use crate::enterprise::value_objects::listing_code::slug;

const MAX_LEAD_BYTES: usize = 16 * 1024;

#[derive(OpenApi)]
#[openapi(paths(
    get_public_site,
    list_public_site_listings,
    get_public_site_listing,
    resolve_public_site_path,
    get_public_site_map,
    send_public_site_lead,
    get_public_site_photo,
    get_public_site_portrait
))]
pub struct ApiDoc;

#[derive(Clone)]
struct PublicState {
    reading: Arc<PublicReading>,
    resolve: Arc<ResolveUseCase>,
    receive: Arc<ReceiveLeadUseCase>,
}

pub fn router(context: &SitesContext, sites: Arc<dyn SiteRepository>, room: ImageRoom) -> Router {
    let ports = &context.of_public;
    let listings = ports.listings.clone();
    let door = PublicDoor::new(
        Arc::new(context.switches.clone()),
        sites,
        ports.brokers.clone(),
        ports.forms.clone(),
    );
    let state = PublicState {
        resolve: Arc::new(ResolveUseCase::new(door.clone(), listings.clone())),
        receive: Arc::new(ReceiveLeadUseCase::new(
            door.clone(),
            ports.forms.clone(),
            listings.clone(),
        )),
        reading: Arc::new(PublicReading {
            door,
            pages: SitePages::new(listings.clone()),
            listings,
            portraits: portrait_files(context, room.clone()),
            room,
        }),
    };
    Router::new()
        .route("/public/sites/{address}", get(get_public_site))
        .route(
            "/public/sites/{address}/listings",
            get(list_public_site_listings),
        )
        .route(
            "/public/sites/{address}/listings/{code}",
            get(get_public_site_listing),
        )
        .route(
            "/public/sites/{address}/resolution",
            get(resolve_public_site_path),
        )
        .route("/public/sites/{address}/sitemap", get(get_public_site_map))
        .route(
            "/public/sites/{address}/leads",
            post(send_public_site_lead).layer(DefaultBodyLimit::max(MAX_LEAD_BYTES)),
        )
        .route(
            "/public/site-photos/{public_key}/{width}",
            get(get_public_site_photo),
        )
        .route(
            "/public/site-portraits/{portrait_key}/{width}",
            get(get_public_site_portrait),
        )
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
pub struct SiteCreciDto {
    #[schema(example = "00000")]
    number: String,
    #[schema(example = "GO")]
    state: String,
    /// A company has the letter J after the number, and no title of a person.
    is_company: bool,
}

impl From<BrokerCreci> for SiteCreciDto {
    fn from(creci: BrokerCreci) -> Self {
        Self {
            number: creci.number,
            state: creci.state,
            is_company: creci.is_company,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "What the visitor reads before sending. consent_version goes back with it")]
pub struct SiteFormDto {
    consent_text: String,
    consent_version: i32,
    notice: Option<String>,
    policy_url: Option<String>,
    policy_name: Option<String>,
}

impl From<ShownForm> for SiteFormDto {
    fn from(form: ShownForm) -> Self {
        Self {
            consent_text: form.consent_text,
            consent_version: form.consent_version,
            notice: form.notice,
            policy_url: form.policy_url,
            policy_name: form.policy_name,
        }
    }
}

/// What the public page and the preview have alike.
#[derive(Serialize, ToSchema)]
pub struct SiteContentDto {
    headline: Option<String>,
    accent: SiteAccentDto,
    /// WebP copies made for the site. Empty: the initials are shown.
    portrait: Vec<SiteImageDto>,
    presentation: Option<String>,
    cities: Vec<String>,
    neighborhoods: Vec<String>,
    specialties: Vec<String>,
    languages: Vec<String>,
    /// Typed for the site, never the one of the login. With the country code and only digits.
    #[schema(example = "5562999990000")]
    whatsapp: Option<String>,
    /// Null: the form is off.
    form: Option<SiteFormDto>,
    /// The properties on the site now. One for sale and for rent counts once.
    total: u64,
    /// Only the ones that have something now. One for sale and for rent counts in both.
    purposes: Vec<SitePurposeCountDto>,
    /// As many as the look shows.
    highlights: SiteHighlightsDto,
    look: SiteLookDto,
}

impl SiteContentDto {
    pub fn new(
        site: &Site,
        broker: Broker,
        form: Option<ShownForm>,
        home: ShownHome,
        place: PhotoPlace,
    ) -> Self {
        let portrait = site.portrait.as_ref();
        Self {
            headline: site.headline.clone(),
            accent: site.accent.into(),
            portrait: portrait.map_or_else(Vec::new, |portrait| portrait_images(portrait, place)),
            presentation: broker.presentation,
            cities: broker.cities,
            neighborhoods: broker.neighborhoods,
            specialties: broker.specialties,
            languages: broker.languages,
            whatsapp: site.whatsapp.as_ref().map(|one| one.digits().to_string()),
            form: form.map(Into::into),
            total: home.counts.total,
            purposes: home.counts.purposes.into_iter().map(Into::into).collect(),
            highlights: SiteHighlightsDto::new(home.highlights, place),
            look: SiteLookDto::new(home.look, place),
        }
    }
}

pub fn portrait_images(portrait: &Portrait, place: PhotoPlace) -> Vec<SiteImageDto> {
    let images = portrait.sizes.iter().map(|size| SiteImageDto {
        width: size.width,
        height: size.height,
        url: place.portrait_url(portrait.key, size.width),
    });
    images.collect()
}

#[derive(Serialize, ToSchema)]
pub struct SiteDto {
    /// The one of now, also when an old one was asked.
    #[schema(example = "ana-exemplo")]
    address: String,
    name: String,
    creci: SiteCreciDto,
    #[serde(flatten)]
    content: SiteContentDto,
}

impl TryFrom<PublicSite> for SiteDto {
    type Error = UseCaseError;

    /// The door lets none of them be missing.
    fn try_from(found: PublicSite) -> Result<Self, Self::Error> {
        let OpenSite { site, broker, form } = found.open;
        let address = site.address.as_ref().ok_or_else(no_site)?;
        Ok(Self {
            address: address.to_string(),
            name: broker.professional_name.clone().ok_or_else(no_site)?,
            creci: broker.creci.clone().ok_or_else(no_site)?.into(),
            content: SiteContentDto::new(&site, broker, form, found.home, PhotoPlace::Public),
        })
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteResponse {
    data: SiteDto,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SiteListingsQuery {
    /// Left out: sale when the site has something for sale, and rent otherwise.
    #[param(inline)]
    pub purpose: Option<SitePurposeDto>,
    #[param(inline)]
    pub category: Option<SiteCategoryDto>,
    pub city: Option<String>,
    pub district: Option<String>,
    /// Of the sale price or of the rent of a month, by the purpose.
    #[param(minimum = 0)]
    pub min_price_cents: Option<i64>,
    #[param(minimum = 0)]
    pub max_price_cents: Option<i64>,
    #[param(minimum = 1, maximum = 4)]
    pub min_bedrooms: Option<i16>,
    #[param(minimum = 1, maximum = 4)]
    pub min_parking_spaces: Option<i16>,
    #[param(inline)]
    pub sort: Option<SiteListingSortDto>,
    #[param(minimum = 1)]
    pub page: Option<u32>,
}

impl From<SiteListingsQuery> for ListingsRequest {
    fn from(query: SiteListingsQuery) -> Self {
        Self {
            purpose: query.purpose.map(Into::into),
            category: query.category.map(Into::into),
            city: query.city,
            district: query.district,
            min_price_cents: query.min_price_cents,
            max_price_cents: query.max_price_cents,
            min_bedrooms: query.min_bedrooms,
            min_parking_spaces: query.min_parking_spaces,
            sort: query.sort.map(Into::into).unwrap_or_default(),
            page: query.page,
        }
    }
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SitePathQuery {
    /// What comes after the address of the site, as `/imoveis/casa-im-0042`. Empty: the home.
    pub path: Option<String>,
}

/// `moved`: another path is the one of now, and `path` has it.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SiteResolutionOutcomeDto {
    Found,
    Moved,
    NotFound,
}

#[derive(Serialize, ToSchema)]
pub struct SiteResolutionDto {
    outcome: SiteResolutionOutcomeDto,
    /// The whole path, with the address of the site. Null when nothing was found.
    #[schema(example = "/corretor/ana-exemplo/imoveis/casa-setor-exemplo-im-0042")]
    path: Option<String>,
    is_indexed: bool,
}

impl From<Resolution> for SiteResolutionDto {
    fn from(resolution: Resolution) -> Self {
        let (outcome, path, is_indexed) = match resolution {
            Resolution::Found { path, is_indexed } => {
                (SiteResolutionOutcomeDto::Found, Some(path), is_indexed)
            }
            Resolution::Moved { path } => (SiteResolutionOutcomeDto::Moved, Some(path), false),
            Resolution::NotFound => (SiteResolutionOutcomeDto::NotFound, None, false),
        };
        Self {
            outcome,
            path,
            is_indexed,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteResolutionResponse {
    data: SiteResolutionDto,
}

#[derive(Serialize, ToSchema)]
pub struct SiteMapEntryDto {
    #[schema(example = "casa-setor-exemplo-im-0042")]
    slug: String,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct SiteMapDto {
    purposes: Vec<SitePurposeCountDto>,
    listings: Vec<SiteMapEntryDto>,
}

impl From<SiteMap> for SiteMapDto {
    fn from(map: SiteMap) -> Self {
        let listings = map.listings.into_iter().map(|listing| SiteMapEntryDto {
            slug: slug(&listing.title, listing.code_number),
            changed_at: listing.changed_at,
        });
        Self {
            purposes: map.purposes.into_iter().map(Into::into).collect(),
            listings: listings.collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteMapResponse {
    data: SiteMapDto,
}

#[derive(Deserialize, ToSchema)]
#[schema(
    description = "submission_id is new for each filled form and the same when the page tries again. property_code says what the person was looking at, and the server finds the rest: one that left the site is not an error. property_purpose left out is the one that is open, and sale with both open. page_url is dropped of its query. website is the trap field: a person never sees it, so it must arrive empty"
)]
pub struct SendSiteLeadBody {
    pub submission_id: Uuid,
    #[schema(max_length = 120)]
    pub name: Option<String>,
    pub whatsapp: Option<String>,
    pub email: Option<String>,
    #[schema(max_length = 2000)]
    pub message: Option<String>,
    #[schema(example = "IM-0042")]
    pub property_code: Option<String>,
    pub property_purpose: Option<SitePurposeDto>,
    pub page_url: Option<String>,
    pub consent: Option<bool>,
    pub consent_version: Option<i32>,
    pub website: Option<String>,
}

impl From<SendSiteLeadBody> for LeadFields {
    fn from(body: SendSiteLeadBody) -> Self {
        Self {
            submission_id: body.submission_id,
            name: body.name,
            whatsapp: body.whatsapp,
            email: body.email,
            message: body.message,
            property_code: body.property_code,
            property_purpose: body.property_purpose.map(Into::into),
            page_url: body.page_url,
            consent: body.consent,
            consent_version: body.consent_version,
            trap: body.website,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct SiteLeadReceivedDto {
    received: bool,
}

#[derive(Serialize, ToSchema)]
pub struct SiteLeadReceivedResponse {
    data: SiteLeadReceivedDto,
}

#[utoipa::path(
    get,
    path = "/public/sites/{address}",
    tag = "public site",
    operation_id = "getPublicSite",
    params(("address" = String, Path)),
    responses(
        (status = 200, description = "What every page of the site needs, and the home", body = SiteResponse),
        (status = 404, description = "It does not exist, is off or may not be shown now: always the same answer", body = ErrorBody),
        (status = 429, description = "Too many pages from this address", body = ErrorBody),
    )
)]
async fn get_public_site(
    State(state): State<PublicState>,
    address: Result<Path<String>, PathRejection>,
) -> Result<Json<SiteResponse>, UseCaseError> {
    let site = state.reading.home(&found(address)?).await?;
    let data = site.try_into()?;
    Ok(Json(SiteResponse { data }))
}

#[utoipa::path(
    get,
    path = "/public/sites/{address}/listings",
    tag = "public site",
    operation_id = "listPublicSiteListings",
    params(("address" = String, Path), SiteListingsQuery),
    responses(
        (status = 200, description = "12 in each page, of one purpose. A page above the last one comes empty", body = SiteListingPageResponse),
        (status = 404, description = "As in getPublicSite", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
        (status = 429, description = "Too many pages from this address", body = ErrorBody),
    )
)]
async fn list_public_site_listings(
    State(state): State<PublicState>,
    address: Result<Path<String>, PathRejection>,
    query: Result<Query<SiteListingsQuery>, QueryRejection>,
) -> Result<Json<SiteListingPageResponse>, UseCaseError> {
    let request = || Ok(query?.0.into());
    let listed = state.reading.list(&found(address)?, request).await?;
    let response = SiteListingPageResponse::new(listed, PhotoPlace::Public);
    Ok(Json(response))
}

#[utoipa::path(
    get,
    path = "/public/sites/{address}/listings/{code}",
    tag = "public site",
    operation_id = "getPublicSiteListing",
    params(("address" = String, Path), ("code" = String, Path, example = "IM-0042")),
    responses(
        (status = 200, description = "OK", body = SiteListingResponse),
        (status = 404, description = "As in getPublicSite, or the property is not on this site now", body = ErrorBody),
        (status = 429, description = "Too many pages from this address", body = ErrorBody),
    )
)]
async fn get_public_site_listing(
    State(state): State<PublicState>,
    path: Result<Path<(String, String)>, PathRejection>,
) -> Result<Json<SiteListingResponse>, UseCaseError> {
    let (address, code) = found(path)?;
    let listing = state.reading.listing(&address, &code).await?;
    Ok(Json(SiteListingResponse::new(listing, PhotoPlace::Public)))
}

#[utoipa::path(
    get,
    path = "/public/sites/{address}/resolution",
    tag = "public site",
    operation_id = "resolvePublicSitePath",
    params(("address" = String, Path), SitePathQuery),
    responses(
        (status = 200, description = "What the server of the pages answers before one starts: also for a site that may not be shown, with not_found", body = SiteResolutionResponse),
        (status = 429, description = "Too many pages from this address", body = ErrorBody),
    )
)]
async fn resolve_public_site_path(
    State(state): State<PublicState>,
    address: Result<Path<String>, PathRejection>,
    query: Result<Query<SitePathQuery>, QueryRejection>,
) -> Result<Json<SiteResolutionResponse>, UseCaseError> {
    let resolution = match (address, query) {
        (Ok(Path(address)), Ok(Query(query))) => {
            let path = query.path.unwrap_or_default();
            let request = ResolveRequest { address, path };
            state.resolve.handle(request).await?
        }
        _ => Resolution::NotFound,
    };
    let data = resolution.into();
    Ok(Json(SiteResolutionResponse { data }))
}

#[utoipa::path(
    get,
    path = "/public/sites/{address}/sitemap",
    tag = "public site",
    operation_id = "getPublicSiteMap",
    params(("address" = String, Path)),
    responses(
        (status = 200, description = "Every property that is on the site now", body = SiteMapResponse),
        (status = 404, description = "As in getPublicSite, or the site is not for search engines", body = ErrorBody),
        (status = 429, description = "Too many pages from this address", body = ErrorBody),
    )
)]
async fn get_public_site_map(
    State(state): State<PublicState>,
    address: Result<Path<String>, PathRejection>,
) -> Result<Json<SiteMapResponse>, UseCaseError> {
    let data = state.reading.map(&found(address)?).await?.into();
    Ok(Json(SiteMapResponse { data }))
}

#[utoipa::path(
    post,
    path = "/public/sites/{address}/leads",
    tag = "public site",
    operation_id = "sendPublicSiteLead",
    description = "At most 16 KB",
    params(("address" = String, Path)),
    request_body = SendSiteLeadBody,
    responses(
        (status = 202, description = "The same answer for a new person, a known one and a repetition", body = SiteLeadReceivedResponse),
        (status = 403, description = "From a page of another site", body = ErrorBody),
        (status = 404, description = "As in getPublicSite, or the form is off", body = ErrorBody),
        (status = 422, description = "Invalid field, or without consent", body = ErrorBody),
        (status = 429, description = "Too many requests from this address or to this site", body = ErrorBody),
    )
)]
async fn send_public_site_lead(
    State(state): State<PublicState>,
    address: Result<Path<String>, PathRejection>,
    client: ClientIp,
    body: Result<Json<SendSiteLeadBody>, JsonRejection>,
) -> Result<(StatusCode, Json<SiteLeadReceivedResponse>), UseCaseError> {
    let fields = || Ok(body?.0.into());
    let address = found(address)?;
    state.receive.handle(&address, client, fields).await?;
    let data = SiteLeadReceivedDto { received: true };
    Ok((
        StatusCode::ACCEPTED,
        Json(SiteLeadReceivedResponse { data }),
    ))
}

#[utoipa::path(
    get,
    path = "/public/site-photos/{public_key}/{width}",
    tag = "public site",
    operation_id = "getPublicSitePhoto",
    params(("public_key" = Uuid, Path), ("width" = u32, Path)),
    responses(
        (status = 200, description = "Without metadata. It may be kept for one hour", body = Vec<u8>, content_type = "image/webp"),
        (status = 404, description = "The site or the property is not shown now, or the photo does not have this width", body = ErrorBody),
        (status = 429, description = "Too many photos from this address", body = ErrorBody),
        (status = 503, description = "Too many photos being read now", body = ErrorBody),
    )
)]
async fn get_public_site_photo(
    State(state): State<PublicState>,
    path: Result<Path<(Uuid, u32)>, PathRejection>,
) -> Result<Response, UseCaseError> {
    let (public_key, width) = found(path)?;
    state.reading.photo(public_key, width).await.map(webp)
}

#[utoipa::path(
    get,
    path = "/public/site-portraits/{portrait_key}/{width}",
    tag = "public site",
    operation_id = "getPublicSitePortrait",
    params(("portrait_key" = Uuid, Path), ("width" = u32, Path)),
    responses(
        (status = 200, description = "Without metadata. It may be kept for one hour", body = Vec<u8>, content_type = "image/webp"),
        (status = 404, description = "The site is not shown now, or there is no such width", body = ErrorBody),
        (status = 429, description = "Too many photos from this address", body = ErrorBody),
        (status = 503, description = "Too many photos being read now", body = ErrorBody),
    )
)]
async fn get_public_site_portrait(
    State(state): State<PublicState>,
    path: Result<Path<(Uuid, u32)>, PathRejection>,
) -> Result<Response, UseCaseError> {
    let (portrait_key, width) = found(path)?;
    state.reading.portrait(portrait_key, width).await.map(webp)
}
