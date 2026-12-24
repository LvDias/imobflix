mod options;
mod photo;
mod property;

use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::middleware::{self, Next};
use axum::response::Response;
use shared_kernel::{Actor, UseCaseError};
use utoipa::OpenApi;

use crate::application::usecases::photo::PhotoDesk;
use crate::application::usecases::photo::list_covers::ListCoversUseCase;
use crate::application::usecases::property::PropertyDesk;
use crate::context::PropertiesContext;
use crate::infra::database::PostgresPhotoRepository;
use crate::infra::database::PostgresPropertyRepository;

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        let mut doc = property::ApiDoc::openapi();
        doc.merge(photo::ApiDoc::openapi());
        doc
    }
}

pub fn router(context: &PropertiesContext) -> Router {
    let desk = PropertyDesk::new(
        Arc::new(PostgresPropertyRepository::new(context.pool.clone())),
        context.members.clone(),
    );
    let photos = PhotoDesk {
        property_desk: desk.clone(),
        photo_repository: Arc::new(PostgresPhotoRepository::new(
            context.pool.clone(),
            context.photo_space.clone(),
        )),
        storage: context.storage.clone(),
    };
    let covers = Arc::new(ListCoversUseCase::new(photos.clone()));
    property::router(desk, covers)
        .merge(photo::router(photos))
        .layer(middleware::from_fn(hide_from_agencies))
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
