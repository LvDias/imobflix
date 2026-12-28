use std::sync::Arc;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::TimelineItem;
use crate::application::usecases::activity::list_open_proposals::{
    ListOpenProposalsRequest, ListOpenProposalsUseCase,
};
use crate::context::CustomersContext;
use crate::enterprise::entities::ActivityContent;
use crate::infra::database::PostgresActivityRepository;
use crate::infra::http::activity::DealLinkDto;
use crate::infra::http::activity::dto::ProposalDto;

#[derive(OpenApi)]
#[openapi(paths(list_open_proposals))]
pub struct ApiDoc;

#[derive(Clone)]
struct OpenProposalState {
    is_enabled: bool,
    list: Arc<ListOpenProposalsUseCase>,
}

pub fn router(context: &CustomersContext, is_enabled: bool) -> Router {
    let activities = Arc::new(PostgresActivityRepository::new(context.pool.clone()));
    Router::new()
        .route("/proposals/open", get(list_open_proposals))
        .with_state(OpenProposalState {
            is_enabled,
            list: Arc::new(ListOpenProposalsUseCase::new(activities)),
        })
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListOpenProposalsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[derive(Serialize, ToSchema)]
#[schema(description = "customer_name is the one on the card of the deal")]
struct OpenProposalDto {
    id: Uuid,
    customer_name: Option<String>,
    deal: DealLinkDto,
    amount_cents: Option<i64>,
    proposal: ProposalDto,
}

impl OpenProposalDto {
    fn new(item: TimelineItem) -> Option<Self> {
        let ActivityContent::Record {
            amount_cents,
            proposal,
            ..
        } = item.activity.data().content
        else {
            return None;
        };
        Some(Self {
            id: item.activity.id(),
            customer_name: item.contact_name,
            deal: DealLinkDto {
                id: item.activity.deal_id()?,
                property_title: item.property_title,
            },
            amount_cents,
            proposal: proposal?.into(),
        })
    }
}

#[derive(Serialize, ToSchema)]
struct OpenProposalListResponse {
    data: Vec<OpenProposalDto>,
    meta: PageMeta,
}

#[utoipa::path(
    get,
    path = "/proposals/open",
    tag = "activity",
    operation_id = "listOpenProposals",
    params(ListOpenProposalsQuery),
    responses(
        (status = 200, description = "Open proposals of the deals in progress that the person sees: the ones still in time, the nearest deadline first, then the expired, the last to expire first, then the ones without a deadline", body = OpenProposalListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 404, description = "The list of open proposals is off", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_open_proposals(
    State(state): State<OpenProposalState>,
    actor: Actor,
    query: Result<Query<ListOpenProposalsQuery>, QueryRejection>,
) -> Result<Json<OpenProposalListResponse>, UseCaseError> {
    if !state.is_enabled {
        return Err(UseCaseError::NotFound("route"));
    }
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state
        .list
        .handle(&actor, ListOpenProposalsRequest { page })
        .await?;
    Ok(Json(OpenProposalListResponse {
        data: response
            .data
            .into_iter()
            .filter_map(OpenProposalDto::new)
            .collect(),
        meta: response.meta,
    }))
}
