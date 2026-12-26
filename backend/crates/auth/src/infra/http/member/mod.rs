use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::routing::{get, patch};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, PageMeta, PageRequest, UseCaseError};
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::repositories::traits::MemberProfile;
use crate::application::usecases::member::list::{ListMembersRequest, ListMembersUseCase};
use crate::application::usecases::member::remove::{RemoveMemberRequest, RemoveMemberUseCase};
use crate::application::usecases::member::update::{
    ShownMember, UpdateMemberRequest, UpdateMemberUseCase,
};
use crate::context::AuthContext;
use crate::enterprise::value_objects::Role;
use crate::infra::database::{PostgresMemberRepository, PostgresMembershipRepository};

#[derive(OpenApi)]
#[openapi(paths(list_members, update_member, remove_member))]
pub struct ApiDoc;

#[derive(Clone)]
struct MemberState {
    list: Arc<ListMembersUseCase>,
    update: Arc<UpdateMemberUseCase>,
    remove: Arc<RemoveMemberUseCase>,
}

pub fn router(context: &AuthContext) -> Router {
    let members = Arc::new(PostgresMemberRepository::guarded(
        context.pool.clone(),
        context.manager_guard.clone(),
    ));
    let memberships = Arc::new(PostgresMembershipRepository::new(context.pool.clone()));
    let state = MemberState {
        list: Arc::new(ListMembersUseCase::new(members.clone())),
        update: Arc::new(UpdateMemberUseCase::new(
            members.clone(),
            memberships.clone(),
        )),
        remove: Arc::new(RemoveMemberUseCase::new(members, memberships)),
    };
    Router::new()
        .route("/members", get(list_members))
        .route("/members/{id}", patch(update_member).delete(remove_member))
        .with_state(state)
}

#[derive(Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RoleDto {
    Owner,
    Admin,
    Broker,
    Finance,
    Assistant,
}

impl From<Role> for RoleDto {
    fn from(role: Role) -> Self {
        match role {
            Role::Owner => RoleDto::Owner,
            Role::Admin => RoleDto::Admin,
            Role::Broker => RoleDto::Broker,
            Role::Finance => RoleDto::Finance,
            Role::Assistant => RoleDto::Assistant,
        }
    }
}

#[derive(Serialize, ToSchema)]
struct MemberDto {
    id: Uuid,
    name: String,
    email: Option<String>,
    role: RoleDto,
    finance_granted: bool,
    is_current_user: bool,
}

impl MemberDto {
    fn new(profile: MemberProfile, actor: &Actor, shows_email: bool) -> Self {
        Self {
            id: profile.member.id(),
            name: profile.name,
            email: shows_email.then(|| profile.email.address().to_string()),
            role: profile.member.role().into(),
            finance_granted: profile.member.finance_granted(),
            is_current_user: profile.member.user_id() == actor.user_id(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct MemberResponse {
    data: MemberDto,
}

#[derive(Serialize, ToSchema)]
struct MemberListResponse {
    data: Vec<MemberDto>,
    meta: PageMeta,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListMembersQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[derive(Deserialize, ToSchema)]
#[schema(description = "The role and the finance access that the person had on the screen")]
struct ShownMemberBody {
    #[schema(value_type = RoleDto)]
    role: String,
    finance_granted: bool,
}

#[derive(Deserialize, ToSchema)]
struct UpdateMemberBody {
    #[serde(default)]
    #[schema(value_type = RoleDto)]
    role: String,
    finance_granted: Option<bool>,
    #[schema(value_type = ShownMemberBody)]
    shown: Option<ShownMemberBody>,
}

#[utoipa::path(
    get,
    path = "/members",
    tag = "member",
    operation_id = "listMembers",
    params(ListMembersQuery),
    responses(
        (status = 200, description = "Owner first, then by name", body = MemberListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_members(
    State(state): State<MemberState>,
    actor: Actor,
    query: Result<Query<ListMembersQuery>, QueryRejection>,
) -> Result<Json<MemberListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state
        .list
        .handle(&actor, ListMembersRequest { page })
        .await?;
    Ok(Json(MemberListResponse {
        data: response
            .data
            .into_iter()
            .map(|profile| MemberDto::new(profile, &actor, response.shows_emails))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    patch,
    path = "/members/{id}",
    tag = "member",
    operation_id = "updateMember",
    params(("id" = Uuid, Path)),
    request_body = UpdateMemberBody,
    responses(
        (status = 200, description = "OK; without finance_granted the grant is kept while the role accepts it", body = MemberResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, the owner's or the caller's own membership, or finance access changed by someone other than the owner", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "The member is no longer as shown, or, in an agency, the person was saving something for more than 5 seconds. refused, with the message to show: the last one who can answer a request, or who still captures a property of their own and would take a role that captures none. Nothing changes", body = ErrorBody),
        (status = 422, description = "Invalid role or finance_granted, or page_outdated: without shown", body = ErrorBody),
    )
)]
async fn update_member(
    State(state): State<MemberState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<Json<UpdateMemberBody>, JsonRejection>,
) -> Result<Json<MemberResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("member"))?;
    let Json(body) = body?;
    let response = state
        .update
        .handle(
            &actor,
            UpdateMemberRequest {
                id,
                role: body.role,
                finance_granted: body.finance_granted,
                shown: body.shown.map(|shown| ShownMember {
                    role: shown.role,
                    finance_granted: shown.finance_granted,
                }),
            },
        )
        .await?;
    Ok(Json(MemberResponse {
        data: MemberDto::new(response.data, &actor, true),
    }))
}

#[utoipa::path(
    delete,
    path = "/members/{id}",
    tag = "member",
    operation_id = "removeMember",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The removed member", body = MemberResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or the owner's or the caller's own membership", body = ErrorBody),
        (status = 404, description = "Not found in this workspace", body = ErrorBody),
        (status = 409, description = "Changed by someone else meanwhile, or a member of an agency, who cannot be removed yet (refused)", body = ErrorBody),
    )
)]
async fn remove_member(
    State(state): State<MemberState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<MemberResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("member"))?;
    let response = state
        .remove
        .handle(&actor, RemoveMemberRequest { id })
        .await?;
    Ok(Json(MemberResponse {
        data: MemberDto::new(response.data, &actor, true),
    }))
}
