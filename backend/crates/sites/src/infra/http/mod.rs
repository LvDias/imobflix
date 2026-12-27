mod listing;
mod look;
mod options;
mod panel;
mod panel_listing;
mod public;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::Router;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, Request, State};
use axum::http::header;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use shared_kernel::{Actor, UseCaseError};
use sqlx::PgPool;
use utoipa::OpenApi;

use super::database::PostgresSiteRepository;
use crate::application::door::{PanelDoor, no_site};
use crate::application::portraits::{ImageRoom, PortraitFiles};
use crate::application::repositories::traits::SiteRepository;
use crate::context::SitesContext;

pub struct ApiDoc;

impl OpenApi for ApiDoc {
    fn openapi() -> utoipa::openapi::OpenApi {
        public::ApiDoc::openapi()
            .merge_from(panel::ApiDoc::openapi())
            .merge_from(panel_listing::ApiDoc::openapi())
    }
}

pub fn router(context: &SitesContext) -> Router {
    let repository =
        |pool: &PgPool| PostgresSiteRepository::new(pool.clone(), context.encryption.clone());
    routes(
        context,
        Arc::new(repository(&context.pool)),
        Arc::new(repository(&context.public_pool)),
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
    rooms: &ImageRooms,
) -> Router {
    let of_accounts = middleware::from_fn_with_state(
        panel_door(context, sites.clone()),
        only_accounts_with_a_site,
    );
    let panel = Router::new()
        .merge(panel::router(context, sites.clone(), rooms.panel.clone()))
        .merge(panel_listing::router(context, sites))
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
    door.require_account(actor.workspace_id())?;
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
fn webp(bytes: Vec<u8>) -> Response {
    ([(header::CONTENT_TYPE, "image/webp")], bytes).into_response()
}

/// An id or a width that is not one is as something that does not exist.
fn found<T>(path: Result<Path<T>, PathRejection>) -> Result<T, UseCaseError> {
    path.map(|Path(value)| value).map_err(|_| no_site())
}
