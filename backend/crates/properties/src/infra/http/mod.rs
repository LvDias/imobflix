#[cfg(test)]
mod seen_tests;

mod authorization;
mod development;
mod development_photo;
mod document;
mod floor_plan;
mod options;
mod owner;
mod photo;
mod price_list;
mod property;
mod registry_number;
mod rental;
mod rental_file;
mod rental_month;

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::middleware::{self, Next};
use axum::response::Response;
use shared_kernel::{Actor, UseCaseError};
use utoipa::OpenApi;

use crate::application::usecases::photo::PhotoDesk;
use crate::application::usecases::photo::list_covers::ListCoversUseCase;
use crate::context::PropertiesContext;
use crate::infra::database::PostgresPhotoRepository;

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        let mut doc = property::ApiDoc::openapi();
        doc.merge(photo::ApiDoc::openapi());
        doc.merge(document::ApiDoc::openapi());
        doc.merge(authorization::ApiDoc::openapi());
        doc.merge(owner::ApiDoc::openapi());
        doc.merge(registry_number::ApiDoc::openapi());
        doc.merge(rental::ApiDoc::openapi());
        doc.merge(rental_file::ApiDoc::openapi());
        doc.merge(development::ApiDoc::openapi());
        doc.merge(floor_plan::ApiDoc::openapi());
        doc.merge(price_list::ApiDoc::openapi());
        doc.merge(development_photo::ApiDoc::openapi());
        doc.merge(rental_month::ApiDoc::openapi());
        doc
    }
}

fn photo_desk(context: &PropertiesContext) -> PhotoDesk {
    PhotoDesk {
        property_desk: property::desk(context),
        photo_repository: Arc::new(PostgresPhotoRepository::new(
            context.pool.clone(),
            context.photo_space.clone(),
        )),
        storage: context.storage.clone(),
    }
}

pub fn router(context: &PropertiesContext) -> Router {
    routes(context).layer(middleware::from_fn(hide_from_agencies))
}

fn routes(context: &PropertiesContext) -> Router {
    let photos = photo_desk(context);
    let covers = Arc::new(ListCoversUseCase::new(photos.clone()));
    property::router(context, covers.clone())
        .merge(photo::router(photos))
        .merge(document::router(context))
        .merge(authorization::router(context))
        .merge(owner::router(context, covers))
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
        .layer(middleware::from_fn(hide_from_agencies))
}

/// Apart from the other routes, because `RENTAL_MONTHS_ENABLED` turns it on alone.
pub fn rental_months_router(context: &PropertiesContext) -> Router {
    rental_month::router(context).layer(middleware::from_fn(hide_from_agencies))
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
