use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::Value;
use shared_kernel::{Actor, ErrorBody, UseCaseError};
use utoipa::{IntoParams, OpenApi};
use uuid::Uuid;

use super::look::{SaveSiteTemplateBody, SiteOwnTemplateResponse, UpdateSiteTemplateBody};
use super::{found, panel_door, strict};
use crate::application::repositories::traits::{SiteRepository, TemplateRepository};
use crate::application::usecases::template::MyTemplatesUseCase;
use crate::context::SitesContext;

#[derive(OpenApi)]
#[openapi(paths(create_site_template, update_site_template, delete_site_template))]
pub struct ApiDoc;

type TemplateState = State<Arc<MyTemplatesUseCase>>;

pub fn router(
    context: &SitesContext,
    sites: Arc<dyn SiteRepository>,
    templates: Arc<dyn TemplateRepository>,
) -> Router {
    let door = panel_door(context, sites);
    let listings = context.of_panel.listings.clone();
    Router::new()
        .route("/site/templates", post(create_site_template))
        .route(
            "/site/templates/{id}",
            put(update_site_template).delete(delete_site_template),
        )
        .with_state(Arc::new(MyTemplatesUseCase::new(door, templates, listings)))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct DeleteSiteTemplateQuery {
    version: i64,
}

#[utoipa::path(
    post,
    path = "/site/templates",
    tag = "site",
    operation_id = "createSiteTemplate",
    request_body = SaveSiteTemplateBody,
    responses(
        (status = 201, description = "Created. The site is the same until changeSiteLook", body = SiteOwnTemplateResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site", body = ErrorBody),
        (status = 409, description = "refused, with the message to show: the account already has 20", body = ErrorBody),
        (status = 422, description = "On name: empty, too long or of another template of the account. On opening_picture and contact_picture: the photo is not on the site of the account. On look: a repeated block, or without contact", body = ErrorBody),
    )
)]
async fn create_site_template(
    State(templates): TemplateState,
    actor: Actor,
    body: Result<Json<Value>, JsonRejection>,
) -> Result<(StatusCode, Json<SiteOwnTemplateResponse>), UseCaseError> {
    let request = strict::<SaveSiteTemplateBody>(body)?.try_into()?;
    let data = templates.create(&actor, request).await?.into();
    Ok((StatusCode::CREATED, Json(SiteOwnTemplateResponse { data })))
}

#[utoipa::path(
    put,
    path = "/site/templates/{id}",
    tag = "site",
    operation_id = "updateSiteTemplate",
    params(("id" = Uuid, Path)),
    request_body = UpdateSiteTemplateBody,
    responses(
        (status = 200, description = "Saved. A site that uses it stays as it is until changeSiteLook", body = SiteOwnTemplateResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site, or the template is not of it", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "As in createSiteTemplate", body = ErrorBody),
    )
)]
async fn update_site_template(
    State(templates): TemplateState,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<Value>, JsonRejection>,
) -> Result<Json<SiteOwnTemplateResponse>, UseCaseError> {
    let id = found(id)?;
    let body: UpdateSiteTemplateBody = strict(body)?;
    let version = body.version;
    let request = body.try_into()?;
    let saved = templates.update(&actor, (id, version), request).await?;
    let data = saved.into();
    Ok(Json(SiteOwnTemplateResponse { data }))
}

#[utoipa::path(
    delete,
    path = "/site/templates/{id}",
    tag = "site",
    operation_id = "deleteSiteTemplate",
    params(("id" = Uuid, Path), DeleteSiteTemplateQuery),
    responses(
        (status = 204, description = "Deleted, for good. A site that uses it stays as it is"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The account may not have a site, or the template is not of it", body = ErrorBody),
        (status = 409, description = "Someone else saved it first", body = ErrorBody),
        (status = 422, description = "Without version", body = ErrorBody),
    )
)]
async fn delete_site_template(
    State(templates): TemplateState,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    query: Result<Query<DeleteSiteTemplateQuery>, QueryRejection>,
) -> Result<StatusCode, UseCaseError> {
    let id = found(id)?;
    let version = query?.0.version;
    templates.delete(&actor, id, version).await?;
    Ok(StatusCode::NO_CONTENT)
}
