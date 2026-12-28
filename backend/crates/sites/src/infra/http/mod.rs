mod listing;
mod look;
mod options;
mod panel;
mod panel_listing;
mod public;
mod template;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use shared_kernel::{Actor, OpenedFile, UseCaseError};
use sqlx::PgPool;
use utoipa::OpenApi;

use super::database::{PostgresSiteRepository, PostgresTemplateRepository};
use crate::application::door::{PanelDoor, no_site};
use crate::application::portraits::{ImageRoom, PortraitFiles};
use crate::application::repositories::traits::{SiteRepository, TemplateRepository};
use crate::context::SitesContext;

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        public::ApiDoc::openapi()
            .merge_from(panel::ApiDoc::openapi())
            .merge_from(panel_listing::ApiDoc::openapi())
            .merge_from(template::ApiDoc::openapi())
    }
}

pub fn router(context: &SitesContext) -> Router {
    let repository =
        |pool: &PgPool| PostgresSiteRepository::new(pool.clone(), context.encryption.clone());
    routes(
        context,
        Arc::new(repository(&context.pool)),
        Arc::new(repository(&context.public_pool)),
        Arc::new(PostgresTemplateRepository::new(context.pool.clone())),
        &ImageRooms::default(),
    )
}

/// Apart, so that many visitors never stop the preview.
#[derive(Default)]
struct ImageRooms {
    visitors: ImageRoom,
    panel: ImageRoom,
}

fn routes(
    context: &SitesContext,
    sites: Arc<dyn SiteRepository>,
    public_sites: Arc<dyn SiteRepository>,
    templates: Arc<dyn TemplateRepository>,
    rooms: &ImageRooms,
) -> Router {
    let of_accounts = middleware::from_fn_with_state(
        panel_door(context, sites.clone()),
        only_accounts_with_a_site,
    );
    let panel = Router::new()
        .merge(panel::router(
            context,
            sites.clone(),
            templates.clone(),
            rooms.panel.clone(),
        ))
        .merge(panel_listing::router(context, sites.clone()))
        .merge(template::router(context, sites, templates))
        .route_layer(of_accounts);
    public::router(context, public_sites, rooms.visitors.clone()).merge(panel)
}

/// Before the body and the query are read: an account that may not have a site gets the same 404 whatever it sends.
async fn only_accounts_with_a_site(
    State(door): State<PanelDoor>,
    actor: Actor,
    request: Request,
    next: Next,
) -> Result<Response, UseCaseError> {
    door.require_account(&actor)?;
    Ok(next.run(request).await)
}

fn portrait_files(context: &SitesContext, room: ImageRoom) -> PortraitFiles {
    PortraitFiles::new(context.storage.clone(), context.portraits.clone(), room)
}

fn panel_door(context: &SitesContext, sites: Arc<dyn SiteRepository>) -> PanelDoor {
    let switches = Arc::new(context.switches.clone());
    PanelDoor::new(switches, sites, context.of_panel.brokers.clone())
}

/// The answer of an image. How long it may be kept is of `app`, which says it for every route.
fn webp(file: OpenedFile) -> Response {
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static("image/webp")),
        (header::CONTENT_LENGTH, file.size.into()),
    ];
    (headers, file.body).into_response()
}

/// Any field that is not known is refused, also inside a block or a picture without fields of its own, where
/// `deny_unknown_fields` does not see it.
fn strict<T: Serialize + DeserializeOwned>(
    body: Result<Json<Value>, JsonRejection>,
) -> Result<T, UseCaseError> {
    let Json(sent) = body?;
    let read: Option<T> = serde_json::from_value(sent.clone()).ok();
    read.filter(|read| serde_json::to_value(read).is_ok_and(|known| known == sent))
        .ok_or_else(|| UseCaseError::Validation {
            field: None,
            message: "Dados inválidos. Confira o preenchimento.".into(),
        })
}

/// An id or a width that is not one is as something that does not exist.
fn found<T>(path: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    path.map(|Path(value)| value).map_err(|_| no_site())
}
