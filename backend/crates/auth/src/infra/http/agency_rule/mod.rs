use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, PageMeta, PageRequest, SignedInUser, UseCaseError};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::invitation::RuleAnswerBody;
use crate::application::repositories::traits::AcceptedRule;
use crate::application::usecases::agency_rule::AgencyRule;
use crate::application::usecases::agency_rule::accept::{
    AcceptAgencyRuleRequest, AcceptAgencyRuleUseCase,
};
use crate::application::usecases::agency_rule::get::GetAgencyRuleUseCase;
use crate::application::usecases::agency_rule::list_accepted::{
    ListAcceptedRulesRequest, ListAcceptedRulesUseCase,
};
use crate::application::usecases::agency_rule::update::{
    UpdateAgencyRuleRequest, UpdateAgencyRuleUseCase,
};
use crate::context::AuthContext;
use crate::enterprise::entities::{RULE_TEXT_VERSION, RuleAcceptance};
use crate::enterprise::value_objects::HoldDays;
use crate::infra::database::{
    PostgresAgencyRuleRepository, PostgresMembershipRepository, PostgresWorkspaceRepository,
};

#[derive(OpenApi)]
#[openapi(paths(
    get_agency_rule,
    update_agency_rule,
    accept_agency_rule,
    list_accepted_rules
))]
pub struct ApiDoc;

#[derive(Clone)]
struct RuleState {
    get: Arc<GetAgencyRuleUseCase>,
    update: Arc<UpdateAgencyRuleUseCase>,
    accept: Arc<AcceptAgencyRuleUseCase>,
    list_accepted: Arc<ListAcceptedRulesUseCase>,
}

pub fn router(context: &AuthContext) -> Router {
    let pool = &context.pool;
    let rules = Arc::new(PostgresAgencyRuleRepository::new(pool.clone()));
    let memberships = Arc::new(PostgresMembershipRepository::new(pool.clone()));
    let workspaces = Arc::new(PostgresWorkspaceRepository::new(pool.clone()));
    let state = RuleState {
        get: Arc::new(GetAgencyRuleUseCase {
            rule_repository: rules.clone(),
            membership_repository: memberships.clone(),
            workspace_repository: workspaces.clone(),
        }),
        update: Arc::new(UpdateAgencyRuleUseCase {
            rule_repository: rules.clone(),
            membership_repository: memberships.clone(),
            workspace_repository: workspaces.clone(),
        }),
        accept: Arc::new(AcceptAgencyRuleUseCase {
            rule_repository: rules.clone(),
            membership_repository: memberships,
            workspace_repository: workspaces,
        }),
        list_accepted: Arc::new(ListAcceptedRulesUseCase {
            rule_repository: rules,
        }),
    };
    Router::new()
        .route("/agency-rule", get(get_agency_rule).put(update_agency_rule))
        .route("/agency-rule/acceptances", post(accept_agency_rule))
        .route("/me/rule-acceptances", get(list_accepted_rules))
        .with_state(state)
}

#[derive(Serialize, ToSchema)]
pub struct RuleTermsDto {
    #[schema(example = 1)]
    text_version: i16,
    #[schema(minimum = 1, maximum = 180, example = 90)]
    hold_days: i16,
}

impl From<HoldDays> for RuleTermsDto {
    fn from(hold_days: HoldDays) -> Self {
        Self {
            text_version: RULE_TEXT_VERSION,
            hold_days: hold_days.days(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct RuleAcceptanceDto {
    text_version: i16,
    hold_days: i16,
    #[serde(with = "time::serde::rfc3339")]
    accepted_at: OffsetDateTime,
}

impl From<RuleAcceptance> for RuleAcceptanceDto {
    fn from(acceptance: RuleAcceptance) -> Self {
        Self {
            text_version: acceptance.text_version,
            hold_days: acceptance.hold_days.days(),
            accepted_at: acceptance.accepted_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "current: what the agency asks for now, null while it has no deadline. accepted: the last one the caller accepted, always null for the owner"
)]
struct AgencyRuleDto {
    current: Option<RuleTermsDto>,
    accepted: Option<RuleAcceptanceDto>,
}

impl From<AgencyRule> for AgencyRuleDto {
    fn from(rule: AgencyRule) -> Self {
        Self {
            current: rule.hold_days.map(Into::into),
            accepted: rule.latest.map(Into::into),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct AgencyRuleResponse {
    data: AgencyRuleDto,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "workspace_name is the name of the agency when the rule was accepted, not the current one"
)]
struct AcceptedRuleDto {
    id: Uuid,
    workspace_name: String,
    #[serde(flatten)]
    acceptance: RuleAcceptanceDto,
}

impl From<AcceptedRule> for AcceptedRuleDto {
    fn from(accepted: AcceptedRule) -> Self {
        Self {
            id: accepted.acceptance.id,
            workspace_name: accepted.workspace_name,
            acceptance: accepted.acceptance.into(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct AcceptedRuleListResponse {
    data: Vec<AcceptedRuleDto>,
    meta: PageMeta,
}

#[derive(Deserialize, ToSchema)]
struct UpdateAgencyRuleBody {
    #[serde(default)]
    #[schema(minimum = 1, maximum = 180)]
    hold_days: i64,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListAcceptedRulesQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[utoipa::path(
    get,
    path = "/agency-rule",
    tag = "agency-rule",
    operation_id = "getAgencyRule",
    responses(
        (status = 200, description = "The rule of the active agency, and what the caller accepted", body = AgencyRuleResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "The active account is not an agency", body = ErrorBody),
    )
)]
async fn get_agency_rule(
    State(state): State<RuleState>,
    actor: Actor,
) -> Result<Json<AgencyRuleResponse>, UseCaseError> {
    let response = state.get.handle(&actor).await?;
    Ok(Json(AgencyRuleResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    put,
    path = "/agency-rule",
    tag = "agency-rule",
    operation_id = "updateAgencyRule",
    request_body = UpdateAgencyRuleBody,
    responses(
        (status = 200, description = "Holds for whoever joins from now on, invitations already sent included. Members keep the one they accepted", body = AgencyRuleResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Only the owner of an agency", body = ErrorBody),
        (status = 409, description = "Changed meanwhile", body = ErrorBody),
        (status = 422, description = "hold_days is not a whole number from 1 to 180", body = ErrorBody),
    )
)]
async fn update_agency_rule(
    State(state): State<RuleState>,
    actor: Actor,
    body: Result<Json<UpdateAgencyRuleBody>, JsonRejection>,
) -> Result<Json<AgencyRuleResponse>, UseCaseError> {
    let Json(body) = body?;
    let request = UpdateAgencyRuleRequest {
        hold_days: body.hold_days,
    };
    let response = state.update.handle(&actor, request).await?;
    Ok(Json(AgencyRuleResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    post,
    path = "/agency-rule/acceptances",
    tag = "agency-rule",
    operation_id = "acceptAgencyRule",
    request_body = RuleAnswerBody,
    responses(
        (status = 200, description = "The current rule holds for the caller. Repeating it records nothing new", body = AgencyRuleResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "The active account is not an agency, or the caller owns it", body = ErrorBody),
        (status = 409, description = "Accepted meanwhile, or the agency has no deadline yet (refused)", body = ErrorBody),
        (status = 422, description = "Not accepted (accepted), or the rule changed since it was shown (text_version, hold_days)", body = ErrorBody),
    )
)]
async fn accept_agency_rule(
    State(state): State<RuleState>,
    actor: Actor,
    body: Result<Json<RuleAnswerBody>, JsonRejection>,
) -> Result<Json<AgencyRuleResponse>, UseCaseError> {
    let Json(body) = body?;
    let request = AcceptAgencyRuleRequest {
        answer: body.into(),
    };
    let response = state.accept.handle(&actor, request).await?;
    Ok(Json(AgencyRuleResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/me/rule-acceptances",
    tag = "agency-rule",
    operation_id = "listAcceptedRules",
    params(ListAcceptedRulesQuery),
    responses(
        (status = 200, description = "Every rule the caller accepted, newest first, also of agencies they left. Needs no active account", body = AcceptedRuleListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_accepted_rules(
    State(state): State<RuleState>,
    user: SignedInUser,
    query: Result<Query<ListAcceptedRulesQuery>, QueryRejection>,
) -> Result<Json<AcceptedRuleListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state
        .list_accepted
        .handle(user, ListAcceptedRulesRequest { page })
        .await?;
    Ok(Json(AcceptedRuleListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}
