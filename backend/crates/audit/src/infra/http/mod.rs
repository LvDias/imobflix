use std::sync::Arc;

use axum::extract::rejection::{PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shared_kernel::{Actor, Channel, ErrorBody, PageMeta, PageRequest, UseCaseError};
use sqlx::PgPool;
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::AuditRecordFilter;
use crate::application::usecases::audit_record::get::{
    GetAuditRecordRequest, GetAuditRecordUseCase,
};
use crate::application::usecases::audit_record::list::{
    ListAuditRecordsRequest, ListAuditRecordsUseCase,
};
use crate::enterprise::entities::AuditRecord;
use crate::infra::database::PostgresAuditRecordRepository;

#[derive(OpenApi)]
#[openapi(paths(list_audit_records, get_audit_record))]
pub struct ApiDoc;

#[derive(Clone)]
struct AuditState {
    get: Arc<GetAuditRecordUseCase>,
    list: Arc<ListAuditRecordsUseCase>,
}

pub fn router(pool: PgPool) -> Router {
    let repository = Arc::new(PostgresAuditRecordRepository::new(pool));
    let state = AuditState {
        get: Arc::new(GetAuditRecordUseCase::new(repository.clone())),
        list: Arc::new(ListAuditRecordsUseCase::new(repository)),
    };
    Router::new()
        .route("/audit-records", get(list_audit_records))
        .route("/audit-records/{id}", get(get_audit_record))
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
struct AuditRecordDto {
    id: Uuid,
    actor_id: Uuid,
    channel: Channel,
    action: String,
    entity: String,
    entity_id: Uuid,
    changes: Value,
    #[serde(with = "time::serde::rfc3339")]
    occurred_at: OffsetDateTime,
}

impl From<AuditRecord> for AuditRecordDto {
    fn from(record: AuditRecord) -> Self {
        Self {
            id: record.id(),
            actor_id: record.actor_id(),
            channel: record.channel(),
            action: record.action().to_string(),
            entity: record.entity().to_string(),
            entity_id: record.entity_id(),
            changes: record.changes().clone(),
            occurred_at: record.occurred_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct AuditRecordResponse {
    data: AuditRecordDto,
}

#[derive(Serialize, ToSchema)]
struct AuditRecordListResponse {
    data: Vec<AuditRecordDto>,
    meta: PageMeta,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListAuditRecordsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
    entity: Option<String>,
    entity_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    path = "/audit-records",
    tag = "audit",
    operation_id = "listAuditRecords",
    params(ListAuditRecordsQuery),
    responses(
        (status = 200, description = "OK", body = AuditRecordListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_audit_records(
    State(state): State<AuditState>,
    actor: Actor,
    query: Result<Query<ListAuditRecordsQuery>, QueryRejection>,
) -> Result<Json<AuditRecordListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state
        .list
        .handle(
            &actor,
            ListAuditRecordsRequest {
                filter: AuditRecordFilter {
                    entity: query.entity,
                    entity_id: query.entity_id,
                },
                page,
            },
        )
        .await?;
    Ok(Json(AuditRecordListResponse {
        data: response
            .data
            .into_iter()
            .map(AuditRecordDto::from)
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    get,
    path = "/audit-records/{id}",
    tag = "audit",
    operation_id = "getAuditRecord",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "OK", body = AuditRecordResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
    )
)]
async fn get_audit_record(
    State(state): State<AuditState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<AuditRecordResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("audit_record"))?;
    let response = state
        .get
        .handle(&actor, GetAuditRecordRequest { id })
        .await?;
    Ok(Json(AuditRecordResponse {
        data: response.data.into(),
    }))
}
