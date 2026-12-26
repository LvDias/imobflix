use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{
    Actor, Channel, ErrorBody, PageMeta, PageRequest, SignedInUser, UseCaseError, clock,
};
use time::{Duration, OffsetDateTime};
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use super::agency_rule::RuleTermsDto;
use super::cookies::{read_cookie, set_cookie};
use super::member::RoleDto;
use super::workspace::WorkspaceKindDto;
use crate::application::usecases::agency_rule::RuleAnswer;
use crate::application::usecases::invitation::InvitationToken;
use crate::application::usecases::invitation::accept::{
    AcceptInvitationRequest, AcceptInvitationUseCase,
};
use crate::application::usecases::invitation::list::{
    ListInvitationsRequest, ListInvitationsUseCase,
};
use crate::application::usecases::invitation::open::{
    InvitationViewer, OpenInvitationRequest, OpenInvitationUseCase, OpenedInvitation,
};
use crate::application::usecases::invitation::register::{
    RegisterInvitationRequest, RegisterInvitationUseCase,
};
use crate::application::usecases::invitation::remove::{
    RemoveInvitationRequest, RemoveInvitationUseCase,
};
use crate::application::usecases::invitation::resend::{
    ResendInvitationRequest, ResendInvitationUseCase,
};
use crate::context::AuthContext;
use crate::enterprise::entities::Invitation;
use crate::infra::database::{
    PostgresInvitationRepository, PostgresMemberRepository, PostgresMembershipRepository,
    PostgresUserRepository, PostgresWorkspaceRepository,
};

const COOKIE: &str = "invitation";
// Long enough for a second tab, or a retry after a lost answer, to be told that the person is in.
const KEPT_AFTER_ACCEPTING: Duration = Duration::minutes(10);

#[derive(OpenApi)]
#[openapi(paths(
    list_invitations,
    create_invitation,
    resend_invitation,
    cancel_invitation,
    open_invitation,
    get_opened_invitation,
    dismiss_opened_invitation,
    accept_opened_invitation
))]
pub struct ApiDoc;

#[derive(Clone)]
struct InvitationState {
    list: Arc<ListInvitationsUseCase>,
    register: Arc<RegisterInvitationUseCase>,
    resend: Arc<ResendInvitationUseCase>,
    remove: Arc<RemoveInvitationUseCase>,
    open: Arc<OpenInvitationUseCase>,
    accept: Arc<AcceptInvitationUseCase>,
}

pub(super) fn open_use_case(context: &AuthContext) -> OpenInvitationUseCase {
    let pool = &context.pool;
    OpenInvitationUseCase {
        invitation_repository: Arc::new(PostgresInvitationRepository::new(pool.clone())),
        workspace_repository: Arc::new(PostgresWorkspaceRepository::new(pool.clone())),
        user_repository: Arc::new(PostgresUserRepository::new(pool.clone())),
        membership_repository: Arc::new(PostgresMembershipRepository::new(pool.clone())),
        secrets: context.secrets.clone(),
    }
}

pub fn router(context: &AuthContext) -> Router {
    let pool = &context.pool;
    let invitations = Arc::new(PostgresInvitationRepository::new(pool.clone()));
    let memberships = Arc::new(PostgresMembershipRepository::new(pool.clone()));
    let workspaces = Arc::new(PostgresWorkspaceRepository::new(pool.clone()));
    let emails_per_workspace = context.config.limits.invitation_emails_per_workspace;
    let emails_per_user = context.config.limits.invitation_emails_per_user;
    let open = Arc::new(open_use_case(context));
    let state = InvitationState {
        list: Arc::new(ListInvitationsUseCase::new(invitations.clone())),
        register: Arc::new(RegisterInvitationUseCase {
            invitation_repository: invitations.clone(),
            member_repository: Arc::new(PostgresMemberRepository::new(pool.clone())),
            membership_repository: memberships.clone(),
            workspace_repository: workspaces.clone(),
            email_gateway: context.email_gateway.clone(),
            secrets: context.secrets.clone(),
            rate_limiter: context.rate_limiter.clone(),
            emails_per_workspace,
            emails_per_user,
            web_url: context.config.web_url.clone(),
            support_email: context.config.support_email.clone(),
            only_own_account_inviters: context.config.only_own_account_inviters(),
        }),
        resend: Arc::new(ResendInvitationUseCase {
            invitation_repository: invitations.clone(),
            membership_repository: memberships.clone(),
            workspace_repository: workspaces,
            email_gateway: context.email_gateway.clone(),
            secrets: context.secrets.clone(),
            rate_limiter: context.rate_limiter.clone(),
            emails_per_workspace,
            emails_per_user,
            web_url: context.config.web_url.clone(),
            support_email: context.config.support_email.clone(),
            only_own_account_inviters: context.config.only_own_account_inviters(),
        }),
        remove: Arc::new(RemoveInvitationUseCase::new(invitations.clone())),
        accept: Arc::new(AcceptInvitationUseCase {
            open: open.clone(),
            invitation_repository: invitations,
            membership_repository: memberships,
        }),
        open,
    };
    Router::new()
        .route(
            "/invitations",
            get(list_invitations).post(create_invitation),
        )
        .route("/invitations/{id}", delete(cancel_invitation))
        .route("/invitations/{id}/resend", post(resend_invitation))
        .route(
            "/opened-invitation",
            get(get_opened_invitation)
                .post(open_invitation)
                .delete(dismiss_opened_invitation),
        )
        .route("/opened-invitation/accept", post(accept_opened_invitation))
        .with_state(state)
}

#[derive(Clone, Copy, Default, PartialEq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(
    description = "member: to join this account, with a role. own_account: only to create an account of their own"
)]
enum InvitationKindDto {
    #[default]
    Member,
    OwnAccount,
}

impl From<&Invitation> for InvitationKindDto {
    fn from(invitation: &Invitation) -> Self {
        match invitation.role() {
            Some(_) => InvitationKindDto::Member,
            None => InvitationKindDto::OwnAccount,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(description = "role comes only with the kind member")]
struct InvitationDto {
    id: Uuid,
    email: String,
    kind: InvitationKindDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<RoleDto>,
    #[serde(with = "time::serde::rfc3339")]
    expires_at: OffsetDateTime,
    is_expired: bool,
}

impl From<Invitation> for InvitationDto {
    fn from(invitation: Invitation) -> Self {
        Self {
            id: invitation.id(),
            email: invitation.email().address().to_string(),
            kind: (&invitation).into(),
            role: invitation.role().map(Into::into),
            expires_at: invitation.expires_at(),
            is_expired: invitation.is_expired(clock::now()),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct InvitationResponse {
    data: InvitationDto,
}

#[derive(Serialize, ToSchema)]
struct InvitationListResponse {
    data: Vec<InvitationDto>,
    meta: PageMeta,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum InvitationViewerDto {
    SignedOut,
    Recipient,
    OtherEmail,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "With the kind own_account there is nothing to accept, and workspace_name, workspace_kind, role and rule do not come. rule comes only in an agency that has a deadline: what the caller has to accept before joining"
)]
struct OpenedInvitationDto {
    id: Uuid,
    kind: InvitationKindDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace_kind: Option<WorkspaceKindDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<RoleDto>,
    viewer: InvitationViewerDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    rule: Option<RuleTermsDto>,
}

impl From<OpenedInvitation> for OpenedInvitationDto {
    fn from(opened: OpenedInvitation) -> Self {
        let role = opened.invitation.role();
        let workspace = role.map(|_| opened.workspace);
        Self {
            id: opened.invitation.id(),
            kind: (&opened.invitation).into(),
            workspace_name: workspace.as_ref().map(|account| account.name().to_string()),
            workspace_kind: workspace.as_ref().map(|account| account.kind().into()),
            role: role.map(Into::into),
            rule: workspace
                .and_then(|account| account.hold_days())
                .map(Into::into),
            viewer: match opened.viewer {
                InvitationViewer::SignedOut => InvitationViewerDto::SignedOut,
                InvitationViewer::Recipient => InvitationViewerDto::Recipient,
                InvitationViewer::OtherEmail => InvitationViewerDto::OtherEmail,
            },
        }
    }
}

#[derive(Serialize, ToSchema)]
struct OpenedInvitationResponse {
    data: OpenedInvitationDto,
}

#[derive(Serialize, ToSchema)]
struct JoinedWorkspaceDto {
    id: Uuid,
    name: String,
    role: RoleDto,
}

#[derive(Serialize, ToSchema)]
struct JoinedWorkspaceResponse {
    data: JoinedWorkspaceDto,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListInvitationsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[derive(Deserialize, ToSchema)]
struct CreateInvitationBody {
    #[serde(default)]
    email: String,
    #[serde(default)]
    kind: InvitationKindDto,
    #[serde(default)]
    #[schema(value_type = RoleDto)]
    role: String,
}

#[derive(Deserialize, ToSchema)]
struct OpenInvitationBody {
    #[serde(default)]
    token: String,
}

#[derive(Deserialize, ToSchema)]
struct AcceptInvitationBody {
    invitation_id: Option<Uuid>,
    rule: Option<RuleAnswerBody>,
}

#[derive(Deserialize, ToSchema)]
pub struct RuleAnswerBody {
    #[serde(default)]
    accepted: bool,
    #[serde(default)]
    text_version: i64,
    #[serde(default)]
    hold_days: i64,
}

impl From<RuleAnswerBody> for RuleAnswer {
    fn from(body: RuleAnswerBody) -> Self {
        Self {
            accepted: body.accepted,
            text_version: body.text_version,
            hold_days: body.hold_days,
        }
    }
}

type SetCookie = [(header::HeaderName, HeaderValue); 1];

fn forget_invitation() -> Result<SetCookie, UseCaseError> {
    Ok([(header::SET_COOKIE, set_cookie(COOKIE, "", Duration::ZERO)?)])
}

pub(super) fn remembered_token(headers: &HeaderMap) -> Option<InvitationToken> {
    read_cookie(headers, COOKIE).map(|token| InvitationToken::received(token.to_string()))
}

fn token_from(headers: &HeaderMap) -> Result<InvitationToken, UseCaseError> {
    remembered_token(headers).ok_or(UseCaseError::NotFound("invitation"))
}

fn user_id(user: Option<Extension<SignedInUser>>) -> Option<Uuid> {
    user.map(|Extension(user)| user.user_id)
}

#[utoipa::path(
    get,
    path = "/invitations",
    tag = "invitation",
    operation_id = "listInvitations",
    params(ListInvitationsQuery),
    responses(
        (status = 200, description = "Pending invitations, expired ones included, newest first", body = InvitationListResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission or no workspace yet", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_invitations(
    State(state): State<InvitationState>,
    actor: Actor,
    query: Result<Query<ListInvitationsQuery>, QueryRejection>,
) -> Result<Json<InvitationListResponse>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state
        .list
        .handle(&actor, ListInvitationsRequest { page })
        .await?;
    Ok(Json(InvitationListResponse {
        data: response.data.into_iter().map(Into::into).collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    post,
    path = "/invitations",
    tag = "invitation",
    operation_id = "createInvitation",
    request_body(content = CreateInvitationBody, description = "Without kind, it is member, which needs role. With own_account, role is ignored"),
    responses(
        (status = 201, description = "Invitation sent; the same whether or not the e-mail has an account", body = InvitationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or the finance role given by someone other than the owner", body = ErrorBody),
        (status = 422, description = "Invalid email or role, already a member or already invited, or an agency that invites to create an account (kind)", body = ErrorBody),
        (status = 429, description = "Too many invitation e-mails today", body = ErrorBody),
        (status = 502, description = "The e-mail was refused and no invitation was kept", body = ErrorBody),
    )
)]
async fn create_invitation(
    State(state): State<InvitationState>,
    actor: Actor,
    body: Result<Json<CreateInvitationBody>, JsonRejection>,
) -> Result<(StatusCode, Json<InvitationResponse>), UseCaseError> {
    let Json(body) = body?;
    let response = state
        .register
        .handle(
            &actor,
            RegisterInvitationRequest {
                email: body.email,
                role: (body.kind == InvitationKindDto::Member).then_some(body.role),
            },
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(InvitationResponse {
            data: response.data.into(),
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/invitations/{id}/resend",
    tag = "invitation",
    operation_id = "resendInvitation",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Sent again for 7 more days; the previous link stops working", body = InvitationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission, or a finance invitation resent by someone other than the owner", body = ErrorBody),
        (status = 404, description = "Not pending in this workspace", body = ErrorBody),
        (status = 409, description = "Changed by someone else meanwhile", body = ErrorBody),
        (status = 422, description = "With the sign-up closed, this account does not invite somebody to create an account of their own (field kind); the previous link still works", body = ErrorBody),
        (status = 429, description = "Too many invitation e-mails today; the previous link still works", body = ErrorBody),
        (status = 502, description = "The e-mail was refused; the previous link no longer works, resend again", body = ErrorBody),
    )
)]
async fn resend_invitation(
    State(state): State<InvitationState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<InvitationResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("invitation"))?;
    let response = state
        .resend
        .handle(&actor, ResendInvitationRequest { id })
        .await?;
    Ok(Json(InvitationResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    delete,
    path = "/invitations/{id}",
    tag = "invitation",
    operation_id = "cancelInvitation",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "The cancelled invitation", body = InvitationResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "No permission", body = ErrorBody),
        (status = 404, description = "Not pending in this workspace", body = ErrorBody),
        (status = 409, description = "Changed by someone else meanwhile", body = ErrorBody),
    )
)]
async fn cancel_invitation(
    State(state): State<InvitationState>,
    actor: Actor,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<InvitationResponse>, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("invitation"))?;
    let response = state
        .remove
        .handle(&actor, RemoveInvitationRequest { id })
        .await?;
    Ok(Json(InvitationResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    post,
    path = "/opened-invitation",
    tag = "invitation",
    operation_id = "openInvitation",
    request_body = OpenInvitationBody,
    responses(
        (status = 200, description = "Remembers the invitation in a cookie, so it survives sign-up and sign-in; accepts nothing", body = OpenedInvitationResponse),
        (status = 404, description = "Expired, used, cancelled or invalid link", body = ErrorBody),
        (status = 409, description = "conflict: the caller already joined this account with this link; anyone else gets the 404", body = ErrorBody),
    )
)]
async fn open_invitation(
    State(state): State<InvitationState>,
    user: Option<Extension<SignedInUser>>,
    body: Result<Json<OpenInvitationBody>, JsonRejection>,
) -> Result<(SetCookie, Json<OpenedInvitationResponse>), UseCaseError> {
    let Json(body) = body?;
    let token = InvitationToken::received(body.token);
    let opened = state
        .open
        .handle(OpenInvitationRequest {
            token: token.clone(),
            user_id: user_id(user),
        })
        .await?
        .data;
    let lifetime = opened.invitation.expires_at() - clock::now();
    Ok((
        [(
            header::SET_COOKIE,
            set_cookie(COOKIE, token.as_str(), lifetime)?,
        )],
        Json(OpenedInvitationResponse {
            data: opened.into(),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/opened-invitation",
    tag = "invitation",
    operation_id = "getOpenedInvitation",
    responses(
        (status = 200, description = "The invitation opened in this browser", body = OpenedInvitationResponse),
        (status = 404, description = "None opened, or it can no longer be used", body = ErrorBody),
        (status = 409, description = "conflict: the caller joined this account with it in the last minutes", body = ErrorBody),
    )
)]
async fn get_opened_invitation(
    State(state): State<InvitationState>,
    user: Option<Extension<SignedInUser>>,
    headers: HeaderMap,
) -> Result<Json<OpenedInvitationResponse>, UseCaseError> {
    let response = state
        .open
        .handle(OpenInvitationRequest {
            token: token_from(&headers)?,
            user_id: user_id(user),
        })
        .await?;
    Ok(Json(OpenedInvitationResponse {
        data: response.data.into(),
    }))
}

#[utoipa::path(
    delete,
    path = "/opened-invitation",
    tag = "invitation",
    operation_id = "dismissOpenedInvitation",
    responses((status = 204, description = "Forgotten in this browser; the link in the e-mail still works"))
)]
async fn dismiss_opened_invitation() -> Result<(StatusCode, SetCookie), UseCaseError> {
    Ok((StatusCode::NO_CONTENT, forget_invitation()?))
}

#[utoipa::path(
    post,
    path = "/opened-invitation/accept",
    tag = "invitation",
    operation_id = "acceptOpenedInvitation",
    request_body(content = Option<AcceptInvitationBody>, description = "What the page shows. Always send invitation_id: without it, or without rule, no agency can be joined"),
    responses(
        (status = 200, description = "The caller is now a member", body = JoinedWorkspaceResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "The invitation is for another e-mail", body = ErrorBody),
        (status = 404, description = "None opened, it can no longer be used, or it is only to create an account", body = ErrorBody),
        (status = 409, description = "invitation_changed: another invitation was opened in this browser since the page was read; nobody joined, read it again. conflict: the caller already belongs to this account. refused: the agency has no deadline yet", body = ErrorBody),
        (status = 422, description = "page_outdated: an agency without invitation_id. Rule of the agency not accepted (accepted), or changed since it was shown (text_version, hold_days): nobody joined, read the invitation again", body = ErrorBody),
    )
)]
async fn accept_opened_invitation(
    State(state): State<InvitationState>,
    user: SignedInUser,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(SetCookie, Json<JoinedWorkspaceResponse>), UseCaseError> {
    let body = match body.is_empty() {
        true => None,
        false => Json::<Option<AcceptInvitationBody>>::from_bytes(&body)?.0,
    };
    let (shown_invitation_id, rule) =
        body.map_or((None, None), |body| (body.invitation_id, body.rule));
    let token = token_from(&headers)?;
    let cookie = set_cookie(COOKIE, token.as_str(), KEPT_AFTER_ACCEPTING)?;
    let joined = state
        .accept
        .handle(
            user,
            AcceptInvitationRequest {
                token,
                shown_invitation_id,
                rule: rule.map(Into::into),
                channel: Channel::Web,
            },
        )
        .await?
        .data;
    Ok((
        [(header::SET_COOKIE, cookie)],
        Json(JoinedWorkspaceResponse {
            data: JoinedWorkspaceDto {
                id: joined.workspace.id(),
                name: joined.workspace.name().to_string(),
                role: joined.role.into(),
            },
        }),
    ))
}
