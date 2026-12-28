#[cfg(test)]
mod seen_tests;

mod ad_text;
mod authorization;
mod development;
mod development_file;
mod development_photo;
mod document;
mod floor_plan;
mod followed_deal;
mod options;
mod owner;
pub(crate) mod photo;
mod photo_logo;
mod price_list;
mod property;
mod referral;
mod registry_number;
mod rental;
mod rental_file;
mod rental_month;
mod side_request;
mod unit;

use std::sync::Arc;

use axum::Router;
use axum::extract::{MatchedPath, Request, State};
use axum::middleware::{self, Next};
use axum::response::Response;
use shared_kernel::{Actor, UseCaseError};
use utoipa::OpenApi;

use crate::application::usecases::photo::PhotoDesk;
use crate::application::usecases::photo::list_covers::ListCoversUseCase;
use crate::application::usecases::photo_logo::PhotoLogoDesk;
use crate::application::usecases::site_listing::SiteListingDesk;
use crate::context::PropertiesContext;
use crate::infra::database::PostgresPhotoRepository;
use crate::infra::database::PostgresSiteListingRepository;
use crate::infra::images::WebpPreparer;

/// What an agency reaches with `AGENCY_PROPERTIES_ENABLED` on. A new route stays closed until somebody writes it
/// here, and one that writes only after it goes through `WriteDoor`.
const OPEN_TO_AGENCIES: &[(&str, &str)] = &[
    ("GET", "/followed-deals"),
    ("GET", "/photo-logo"),
    ("GET", "/properties"),
    ("GET", "/properties/authorization-notices"),
    ("GET", "/properties/captors"),
    ("GET", "/properties/of-owner/{contact_id}"),
    ("GET", "/properties/places"),
    ("GET", "/properties/removed"),
    ("GET", "/properties/referred-by/{contact_id}"),
    ("GET", "/properties/rental-notices"),
    ("GET", "/properties/rentals-of/{contact_id}"),
    ("GET", "/properties/side-requests"),
    ("GET", "/properties/{id}"),
    ("GET", "/properties/{id}/ad-texts"),
    ("GET", "/properties/{id}/authorizations"),
    ("GET", "/properties/{id}/authorizations/situation"),
    (
        "GET",
        "/properties/{id}/authorizations/{authorization_id}/changes",
    ),
    ("GET", "/properties/{id}/documents"),
    ("GET", "/properties/{id}/followed-deals"),
    ("GET", "/properties/{id}/history"),
    ("GET", "/properties/{id}/overview"),
    ("GET", "/properties/{id}/owners"),
    ("GET", "/properties/{id}/photos"),
    ("GET", "/properties/{id}/price-changes"),
    ("GET", "/properties/{id}/referral"),
    ("GET", "/properties/{id}/registry-number"),
    ("GET", "/properties/{id}/rentals"),
    ("GET", "/properties/{id}/rentals/situation"),
    ("GET", "/properties/{id}/rentals/{rental_id}/changes"),
    ("GET", "/properties/{id}/rentals/{rental_id}/files"),
    ("POST", "/properties/matches"),
    ("POST", "/properties/matches/registry-number"),
    ("POST", "/properties/searches"),
    (
        "POST",
        "/properties/{id}/rentals/{rental_id}/penalty-previews",
    ),
    (
        "POST",
        "/properties/{id}/authorizations/{authorization_id}/file/reveals",
    ),
    ("POST", "/properties/{id}/documents/{document_id}/reveals"),
    ("POST", "/properties/{id}/documents/{document_id}/previews"),
    ("POST", "/properties/{id}/registry-number/reveals"),
    (
        "POST",
        "/properties/{id}/rentals/{rental_id}/files/{file_id}/reveals",
    ),
    (
        "POST",
        "/properties/{id}/rentals/{rental_id}/files/{file_id}/previews",
    ),
    // These write, each one by `WriteDoor`.
    ("PUT", "/photo-logo"),
    ("DELETE", "/photo-logo"),
    ("POST", "/properties"),
    ("PUT", "/properties/{id}/captor"),
    ("POST", "/properties/{id}/side-requests"),
    ("POST", "/properties/{id}/side-requests/{request_id}/accept"),
    ("POST", "/properties/{id}/side-requests/{request_id}/refuse"),
    ("POST", "/properties/{id}/side-requests/{request_id}/cancel"),
    ("PATCH", "/properties/{id}"),
    ("PUT", "/properties/{id}/status"),
    ("PUT", "/properties/{id}/registry-number"),
    ("PUT", "/properties/{id}/ad-texts/{channel}"),
    ("DELETE", "/properties/{id}/ad-texts/{channel}"),
    ("POST", "/properties/{id}/photos"),
    ("PUT", "/properties/{id}/photos/order"),
    ("PATCH", "/properties/{id}/photos/{photo_id}"),
    ("POST", "/properties/{id}/photos/{photo_id}/preparation"),
    ("DELETE", "/properties/{id}/photos/{photo_id}"),
    ("POST", "/properties/{id}/documents"),
    ("DELETE", "/properties/{id}/documents/{document_id}"),
    (
        "POST",
        "/properties/{id}/authorizations/{authorization_id}/file",
    ),
    (
        "POST",
        "/properties/{id}/authorizations/{authorization_id}/ending",
    ),
    ("POST", "/properties/{id}/rentals/{rental_id}/files"),
    (
        "DELETE",
        "/properties/{id}/rentals/{rental_id}/files/{file_id}",
    ),
    ("DELETE", "/properties/{id}"),
    ("POST", "/properties/{id}/restoration"),
    ("PUT", "/properties/{id}/owners"),
    ("PUT", "/properties/{id}/referral"),
    ("POST", "/properties/{id}/referral/remove"),
    ("PUT", "/properties/{id}/referral/validity"),
    ("POST", "/properties/{id}/authorizations"),
    ("PUT", "/properties/{id}/authorizations/{authorization_id}"),
    ("POST", "/properties/{id}/rentals"),
    ("PUT", "/properties/{id}/rentals/{rental_id}"),
    ("POST", "/properties/{id}/rentals/{rental_id}/adjustments"),
    (
        "DELETE",
        "/properties/{id}/rentals/{rental_id}/adjustments/{adjustment_id}",
    ),
    ("PUT", "/properties/{id}/rentals/{rental_id}/end"),
    ("POST", "/properties/{id}/rentals/{rental_id}/ending"),
    ("DELETE", "/properties/{id}/rentals/{rental_id}/ending"),
    (
        "POST",
        "/properties/{id}/rentals/{rental_id}/renewal-dismissal",
    ),
    ("DELETE", "/properties/{id}/rentals/{rental_id}"),
];

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        let mut doc = property::ApiDoc::openapi();
        doc.merge(side_request::ApiDoc::openapi());
        doc.merge(followed_deal::ApiDoc::openapi());
        doc.merge(photo::ApiDoc::openapi());
        doc.merge(photo_logo::ApiDoc::openapi());
        doc.merge(document::ApiDoc::openapi());
        doc.merge(authorization::ApiDoc::openapi());
        doc.merge(owner::ApiDoc::openapi());
        doc.merge(referral::ApiDoc::openapi());
        doc.merge(registry_number::ApiDoc::openapi());
        doc.merge(rental::ApiDoc::openapi());
        doc.merge(rental_file::ApiDoc::openapi());
        doc.merge(development::ApiDoc::openapi());
        doc.merge(floor_plan::ApiDoc::openapi());
        doc.merge(price_list::ApiDoc::openapi());
        doc.merge(development_photo::ApiDoc::openapi());
        doc.merge(development_file::ApiDoc::openapi());
        doc.merge(unit::ApiDoc::openapi());
        doc.merge(rental_month::ApiDoc::openapi());
        doc.merge(ad_text::ApiDoc::openapi());
        doc
    }
}

pub fn site_listing_desk(context: &PropertiesContext) -> SiteListingDesk {
    SiteListingDesk {
        property_desk: property::desk(context),
        site_listing_repository: Arc::new(PostgresSiteListingRepository::new(context.write_door())),
        storage: context.storage.clone(),
    }
}

fn photo_desk(context: &PropertiesContext) -> PhotoDesk {
    PhotoDesk {
        property_desk: property::desk(context),
        photo_repository: Arc::new(PostgresPhotoRepository::new(
            context.write_door(),
            context.photo_space.clone(),
        )),
        storage: context.storage.clone(),
        photo_limits: Arc::new(WebpPreparer),
        is_delivery_paused: context.is_delivery_paused,
    }
}

pub fn router(context: &PropertiesContext) -> Router {
    let is_open = context.agency_properties_enabled;
    routes(context).layer(middleware::from_fn_with_state(is_open, open_to_agencies))
}

fn routes(context: &PropertiesContext) -> Router {
    let photos = photo_desk(context);
    let covers = Arc::new(ListCoversUseCase::new(photos.clone()));
    let logo = PhotoLogoDesk {
        photo_repository: photos.photo_repository.clone(),
        storage: context.storage.clone(),
        logo_preparer: Arc::new(WebpPreparer),
    };
    property::router(context, covers.clone())
        .merge(side_request::router(context))
        .merge(followed_deal::router(context))
        .merge(photo::router(photos))
        .merge(photo_logo::router(logo))
        .merge(document::router(context))
        .merge(authorization::router(context))
        .merge(owner::router(context, covers))
        .merge(referral::router(context))
        .merge(registry_number::router(context))
        .merge(rental::router(context))
        .merge(rental_file::router(context))
}

/// Apart from the properties, because `DEVELOPMENTS_ENABLED` also has to be on.
pub fn developments_router(context: &PropertiesContext) -> Router {
    let desk = development::desk(context);
    let photos = photo_desk(context);
    let covers = Arc::new(ListCoversUseCase::new(photos.clone()));
    development::router(desk.clone(), covers.clone())
        .merge(floor_plan::router(desk.clone(), covers))
        .merge(price_list::router(desk))
        .merge(development_photo::router(photos))
        .merge(development_file::router(context))
        .layer(middleware::from_fn(hide_from_agencies))
}

/// Apart from the developments, because `DEVELOPMENT_UNITS_ENABLED` also has to be on.
pub fn units_router(context: &PropertiesContext) -> Router {
    unit::router(context).layer(middleware::from_fn(hide_from_agencies))
}

/// Apart from the other routes, because `RENTAL_MONTHS_ENABLED` turns it on alone.
pub fn rental_months_router(context: &PropertiesContext) -> Router {
    rental_month::router(context).layer(middleware::from_fn(hide_from_agencies))
}

/// Apart from the other routes, because `AD_TEXTS_ENABLED` turns it on alone.
pub fn ad_texts_router(context: &PropertiesContext) -> Router {
    let is_open = context.agency_properties_enabled;
    ad_text::router(context).layer(middleware::from_fn_with_state(is_open, open_to_agencies))
}

async fn open_to_agencies(
    State(is_open): State<bool>,
    actor: Actor,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    let is_written = |path: &MatchedPath| {
        let path = path.as_str();
        let path = path.strip_prefix("/api").unwrap_or(path);
        OPEN_TO_AGENCIES.contains(&(request.method().as_str(), path))
    };
    let path = request.extensions().get::<MatchedPath>();
    if is_open && path.is_some_and(is_written) {
        return Ok(next.run(request).await);
    }
    hide_from_agencies(actor, request, next).await
}

async fn hide_from_agencies(
    actor: Actor,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    if actor.agency_member_id().is_some() {
        return Err(UseCaseError::NotFound("property"));
    }
    Ok(next.run(request).await)
}
