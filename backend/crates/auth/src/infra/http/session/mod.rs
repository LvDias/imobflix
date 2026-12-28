use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{AppendHeaders, IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use shared_kernel::{Actor, ErrorBody, PageMeta, PageRequest, SignedInUser, UseCaseError, clock};
use time::OffsetDateTime;
use utoipa::{IntoParams, OpenApi, ToSchema};
use uuid::Uuid;

use crate::application::known_browser::{KNOWN_BROWSER_COOKIE, KNOWN_BROWSER_LIFETIME};
use crate::application::pending_flow;
use crate::application::ports::Secrets;
use crate::application::usecases::session::end::{EndSessionRequest, EndSessionUseCase};
use crate::application::usecases::session::end_all::EndAllSessionsUseCase;
use crate::application::usecases::session::get_current_user::{
    GetCurrentUserRequest, GetCurrentUserResponse, GetCurrentUserUseCase, PendingAcceptance,
};
use crate::application::usecases::session::list::{ListSessionsRequest, ListSessionsUseCase};
use crate::application::usecases::session::refresh::{
    RefreshSessionRequest, RefreshSessionUseCase,
};
use crate::application::usecases::session::sign_in::{SignInOutcome, SignInRequest, SignInUseCase};
use crate::application::usecases::session::sign_out::{SignOutRequest, SignOutUseCase};
use crate::application::usecases::session::switch_workspace::{
    SwitchWorkspaceRequest, SwitchWorkspaceUseCase,
};
use crate::context::AuthContext;
use crate::enterprise::entities::{Member, Session, TermsNotice};
use crate::enterprise::value_objects::Role;
use crate::infra::crypto::AccessTokenKeys;
use crate::infra::database::{
    PostgresMembershipRepository, PostgresSessionRepository, PostgresTwoFactorRepository,
    PostgresUserRepository,
};
use crate::infra::http::client_ip::ClientIp;
use crate::infra::http::cookies::{read_cookie, set_cookie};
use crate::infra::http::member::RoleDto;
use crate::infra::http::protection::TermsOutdated;
use crate::infra::http::session_cookies::{REFRESH_COOKIE, clear_session_cookies, session_cookies};
use crate::infra::http::workspace::WorkspaceKindDto;

#[cfg(test)]
pub(super) mod tests;

#[derive(OpenApi)]
#[openapi(paths(
    sign_in,
    refresh_session,
    sign_out,
    get_current_user,
    switch_workspace,
    list_sessions,
    end_session,
    end_all_sessions
))]
pub struct ApiDoc;

#[derive(Clone)]
struct SessionState {
    sign_in: Arc<SignInUseCase>,
    refresh: Arc<RefreshSessionUseCase>,
    get_current_user: Arc<GetCurrentUserUseCase>,
    switch_workspace: Arc<SwitchWorkspaceUseCase>,
    list: Arc<ListSessionsUseCase>,
    end: Arc<EndSessionUseCase>,
    sign_out: Arc<SignOutUseCase>,
    end_all: Arc<EndAllSessionsUseCase>,
    secrets: Arc<dyn Secrets>,
    keys: AccessTokenKeys,
    agency_creation_enabled: bool,
    departures_enabled: bool,
    properties_enabled: bool,
    developments_enabled: bool,
    development_units_enabled: bool,
    rental_months_enabled: bool,
    ad_texts_enabled: bool,
    rental_fees_enabled: bool,
    transfer_shares_enabled: bool,
    agency_properties_enabled: bool,
    contract_templates_enabled: bool,
    contract_extra_fields_enabled: bool,
    visits_enabled: bool,
    property_visits_enabled: bool,
    owner_search_enabled: bool,
    account_balances_enabled: bool,
    undo_import_enabled: bool,
    auto_charges_enabled: bool,
    property_match_enabled: bool,
    proposals_enabled: bool,
    rent_funnel_enabled: bool,
    proposals_on_home_enabled: bool,
    authorization_fee_hint_enabled: bool,
    morning_email_enabled: bool,
    account_export_enabled: bool,
    only_own_account_inviters: Option<Vec<Uuid>>,
    site_accounts: Option<Arc<[Uuid]>>,
    catalogue_accounts: Arc<[Uuid]>,
}

pub fn router(context: &AuthContext) -> Router {
    let users = Arc::new(PostgresUserRepository::new(context.pool.clone()));
    let sessions = Arc::new(PostgresSessionRepository::new(context.pool.clone()));
    let memberships = Arc::new(PostgresMembershipRepository::new(context.pool.clone()));
    let state = SessionState {
        sign_in: Arc::new(SignInUseCase::new(
            users.clone(),
            Arc::new(PostgresTwoFactorRepository::new(context.pool.clone())),
            context.password_hasher.clone(),
            context.rate_limiter.clone(),
            context.config.limits.clone(),
            context.session_starter(),
            context.secrets.clone(),
        )),
        refresh: Arc::new(RefreshSessionUseCase::new(
            sessions.clone(),
            context.secrets.clone(),
        )),
        get_current_user: Arc::new(GetCurrentUserUseCase::new(
            users,
            memberships.clone(),
            context.terms_check(),
        )),
        switch_workspace: Arc::new(SwitchWorkspaceUseCase::new(sessions.clone(), memberships)),
        list: Arc::new(ListSessionsUseCase::new(sessions.clone())),
        end: Arc::new(EndSessionUseCase::new(sessions.clone())),
        sign_out: Arc::new(SignOutUseCase::new(
            sessions.clone(),
            context.secrets.clone(),
        )),
        end_all: Arc::new(EndAllSessionsUseCase::new(sessions)),
        secrets: context.secrets.clone(),
        keys: context.config.access_token_keys.clone(),
        agency_creation_enabled: context.config.agency_creation_enabled,
        departures_enabled: context.config.departures_enabled,
        properties_enabled: context.config.properties_enabled,
        developments_enabled: context.developments_enabled(),
        development_units_enabled: context.development_units_enabled(),
        rental_months_enabled: context.rental_months_enabled(),
        ad_texts_enabled: context.ad_texts_enabled(),
        rental_fees_enabled: context.rental_fees_enabled(),
        transfer_shares_enabled: context.transfer_shares_enabled(),
        agency_properties_enabled: context.agency_properties_enabled(),
        contract_templates_enabled: context.contract_templates_enabled(),
        contract_extra_fields_enabled: context.contract_extra_fields_enabled(),
        visits_enabled: context.config.visits_enabled,
        property_visits_enabled: context.property_visits_enabled(),
        owner_search_enabled: context.owner_search_enabled(),
        account_balances_enabled: context.config.account_balances_enabled,
        undo_import_enabled: context.config.undo_import_enabled,
        auto_charges_enabled: context.config.auto_charges_enabled,
        property_match_enabled: context.config.property_match_enabled,
        proposals_enabled: context.config.proposals_enabled,
        rent_funnel_enabled: context.config.rent_funnel_enabled,
        proposals_on_home_enabled: context.proposals_on_home_enabled(),
        authorization_fee_hint_enabled: context.config.authorization_fee_hint_enabled,
        morning_email_enabled: context.config.morning_email_enabled,
        account_export_enabled: context.config.account_export_enabled,
        only_own_account_inviters: context.config.only_own_account_inviters(),
        site_accounts: context.site_accounts.clone(),
        catalogue_accounts: context.catalogue_accounts.clone(),
    };
    Router::new()
        .route("/sign-in", post(sign_in))
        .route("/sign-out", post(sign_out))
        .route("/me", get(get_current_user))
        .route("/active-workspace", put(switch_workspace))
        .route("/sessions", get(list_sessions).delete(end_all_sessions))
        .route("/sessions/refresh", post(refresh_session))
        .route("/sessions/{id}", delete(end_session))
        .with_state(state)
}

#[derive(Deserialize, ToSchema)]
struct SignInBody {
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
enum SignInStatusDto {
    SignedIn,
    VerificationRequired,
    SecondStepRequired,
}

#[derive(Serialize, ToSchema)]
struct SignInDto {
    status: SignInStatusDto,
}

#[derive(Serialize, ToSchema)]
struct SignInResponseBody {
    data: SignInDto,
}

#[derive(Serialize, ToSchema)]
struct CurrentUserWorkspaceDto {
    id: Uuid,
    role: &'static str,
    permissions: Vec<String>,
}

impl From<Member> for CurrentUserWorkspaceDto {
    fn from(member: Member) -> Self {
        Self {
            id: member.workspace_id(),
            role: member.role().as_str(),
            permissions: member.permissions(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct OwnWorkspaceDto {
    id: Uuid,
    name: String,
    kind: WorkspaceKindDto,
    role: RoleDto,
    is_suspended: bool,
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "version: the one to accept. effective_on: the day it is required, in Sao Paulo. outdated: that day came, so the routes of the account answer 403 terms_outdated. Only then active_workspace_id is the active account of this session, null when there is none or when one must be chosen, and owns_an_account says whether the person is the owner of any account they are in; before that day they are null and false. Also only then, and only while departures are on, agencies_to_leave has the agencies that the person may leave without accepting, neither theirs nor suspended, and own_account_name the name of their own individual account; both are left out when there is no agency to leave"
)]
struct PendingTermsDto {
    version: String,
    #[schema(format = Date)]
    effective_on: String,
    outdated: bool,
    active_workspace_id: Option<Uuid>,
    owns_an_account: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    agencies_to_leave: Vec<AgencyToLeaveDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    own_account_name: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct AgencyToLeaveDto {
    id: Uuid,
    name: String,
}

impl PendingTermsDto {
    fn new(pending: PendingAcceptance, departures_enabled: bool) -> Self {
        let agencies = pending.agencies_to_leave.into_iter();
        Self {
            version: pending.terms.version,
            effective_on: pending.terms.effective_on.to_string(),
            outdated: pending.terms.is_outdated,
            active_workspace_id: pending.active_workspace_id,
            owns_an_account: pending.owns_an_account,
            agencies_to_leave: agencies
                .filter(|_| departures_enabled)
                .map(|(id, name)| AgencyToLeaveDto { id, name })
                .collect(),
            own_account_name: pending.own_account_name.filter(|_| departures_enabled),
        }
    }
}

#[derive(Serialize, ToSchema)]
#[schema(
    description = "A version of the terms in force since effective_on that asks for nothing: shown until the person dismisses it"
)]
struct TermsNoticeDto {
    version: String,
    #[schema(format = Date)]
    effective_on: String,
}

impl From<TermsNotice> for TermsNoticeDto {
    fn from(notice: TermsNotice) -> Self {
        Self {
            version: notice.version,
            effective_on: notice.effective_on.to_string(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct CurrentUserDto {
    id: Uuid,
    name: String,
    email: String,
    phone: String,
    agency_creation_enabled: bool,
    departures_enabled: bool,
    properties_enabled: bool,
    developments_enabled: bool,
    development_units_enabled: bool,
    rental_months_enabled: bool,
    rental_fees_enabled: bool,
    can_register_properties: bool,
    contract_templates_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    own_account_invitations_closed: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    site_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    catalogue_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    ad_texts_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    transfer_shares_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    visits_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    property_visits_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    owner_search_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    account_balances_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    undo_import_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    auto_charges_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    property_match_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    proposals_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    rent_funnel_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    contract_extra_fields_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    proposals_on_home_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    authorization_fee_hint_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    morning_email_enabled: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    account_export_enabled: bool,
    workspace: Option<CurrentUserWorkspaceDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    workspaces: Vec<OwnWorkspaceDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pending_terms: Option<PendingTermsDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    terms_notice: Option<TermsNoticeDto>,
}

impl CurrentUserDto {
    fn new(
        response: GetCurrentUserResponse,
        agency_creation_enabled: bool,
        departures_enabled: bool,
        properties_enabled: bool,
        developments_enabled: bool,
        rental_months_enabled: bool,
        can_register_properties: bool,
    ) -> Self {
        let user = response.data;
        Self {
            id: user.id(),
            name: user.name().to_string(),
            email: user.email().address().to_string(),
            phone: user.phone().as_e164().to_string(),
            agency_creation_enabled,
            departures_enabled,
            properties_enabled,
            developments_enabled,
            development_units_enabled: false,
            rental_months_enabled,
            rental_fees_enabled: false,
            can_register_properties,
            contract_templates_enabled: false,
            contract_extra_fields_enabled: false,
            own_account_invitations_closed: false,
            site_enabled: false,
            catalogue_enabled: false,
            ad_texts_enabled: false,
            transfer_shares_enabled: false,
            visits_enabled: false,
            property_visits_enabled: false,
            owner_search_enabled: false,
            account_balances_enabled: false,
            undo_import_enabled: false,
            auto_charges_enabled: false,
            property_match_enabled: false,
            proposals_enabled: false,
            rent_funnel_enabled: false,
            proposals_on_home_enabled: false,
            authorization_fee_hint_enabled: false,
            morning_email_enabled: false,
            account_export_enabled: false,
            workspace: response.active.map(Into::into),
            workspaces: response
                .memberships
                .into_iter()
                .map(|membership| OwnWorkspaceDto {
                    id: membership.member.workspace_id(),
                    name: membership.workspace_name,
                    kind: membership.workspace_kind.into(),
                    role: membership.member.role().into(),
                    is_suspended: membership.is_suspended,
                })
                .collect(),
            pending_terms: response
                .pending_terms
                .map(|pending| PendingTermsDto::new(pending, departures_enabled)),
            terms_notice: response.terms_notice.map(Into::into),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct CurrentUserResponseBody {
    data: CurrentUserDto,
}

#[derive(Serialize, ToSchema)]
struct SessionDto {
    id: Uuid,
    device: Option<String>,
    mobile: bool,
    current: bool,
    #[serde(with = "time::serde::rfc3339")]
    last_used_at: OffsetDateTime,
}

impl SessionDto {
    fn new(session: &Session, user: &SignedInUser) -> Self {
        Self {
            id: session.id(),
            device: session.device().name.clone(),
            mobile: session.device().mobile,
            current: session.id() == user.session_id,
            last_used_at: session.last_used_at(),
        }
    }
}

#[derive(Serialize, ToSchema)]
struct SessionResponseBody {
    data: SessionDto,
}

#[derive(Serialize, ToSchema)]
struct SessionListResponseBody {
    data: Vec<SessionDto>,
    meta: PageMeta,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
struct ListSessionsQuery {
    page: Option<u32>,
    per_page: Option<u32>,
}

#[utoipa::path(
    post,
    path = "/sign-in",
    tag = "session",
    operation_id = "signIn",
    request_body = SignInBody,
    responses(
        (status = 200, description = "Signed in (access and refresh cookies), a sign-up still to be verified (sign-up cookie), or two-step verification pending (second-step cookie, 10 minutes)", body = SignInResponseBody),
        (status = 401, description = "Wrong e-mail or password", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 422, description = "Invalid e-mail", body = ErrorBody),
        (status = 429, description = "Too many failed attempts", body = ErrorBody),
    )
)]
async fn sign_in(
    State(state): State<SessionState>,
    client_ip: ClientIp,
    headers: HeaderMap,
    body: Result<Json<SignInBody>, JsonRejection>,
) -> Result<Response, UseCaseError> {
    let Json(body) = body?;
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let response = state
        .sign_in
        .handle(SignInRequest {
            email: body.email,
            password: body.password,
            ip_subject: client_ip.limit_subject(),
            user_agent: user_agent.to_string(),
            known_browser: read_cookie(&headers, KNOWN_BROWSER_COOKIE).map(str::to_string),
        })
        .await?;
    let now = clock::now();
    let (mut cookies, status) = match response.data {
        SignInOutcome::SignedIn(started) => (
            session_cookies(
                &state.keys,
                &started.session,
                Some(&started.refresh_token),
                now,
            )?,
            SignInStatusDto::SignedIn,
        ),
        SignInOutcome::VerificationRequired { user } => {
            let flow = pending_flow::SIGN_UP;
            let token = flow.issue(state.secrets.as_ref(), &user, now);
            let cookie = set_cookie(flow.cookie, &token, flow.lifetime)?;
            (
                AppendHeaders(vec![(header::SET_COOKIE, cookie)]),
                SignInStatusDto::VerificationRequired,
            )
        }
        SignInOutcome::SecondStepRequired { user } => {
            let flow = pending_flow::SECOND_STEP;
            let token = flow.issue(state.secrets.as_ref(), &user, now);
            let cookie = set_cookie(flow.cookie, &token, flow.lifetime)?;
            (
                AppendHeaders(vec![(header::SET_COOKIE, cookie)]),
                SignInStatusDto::SecondStepRequired,
            )
        }
    };
    let known = set_cookie(
        KNOWN_BROWSER_COOKIE,
        &response.known_browser,
        KNOWN_BROWSER_LIFETIME,
    )?;
    cookies.0.push((header::SET_COOKIE, known));
    let body = SignInResponseBody {
        data: SignInDto { status },
    };
    Ok((cookies, Json(body)).into_response())
}

#[utoipa::path(
    post,
    path = "/sessions/refresh",
    tag = "session",
    operation_id = "refreshSession",
    responses(
        (status = 204, description = "New access cookie, and a new refresh cookie unless another tab has just refreshed"),
        (status = 401, description = "Session ended; both cookies are cleared", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
    )
)]
async fn refresh_session(
    State(state): State<SessionState>,
    headers: HeaderMap,
) -> Result<Response, UseCaseError> {
    let refreshed = match read_cookie(&headers, REFRESH_COOKIE) {
        Some(refresh_token) => {
            let refresh_token = refresh_token.to_string();
            state
                .refresh
                .handle(RefreshSessionRequest { refresh_token })
                .await
        }
        None => Err(UseCaseError::Unauthorized),
    };
    match refreshed {
        Ok(response) => {
            let cookies = session_cookies(
                &state.keys,
                &response.data,
                response.refresh_token.as_deref(),
                clock::now(),
            )?;
            Ok((cookies, StatusCode::NO_CONTENT).into_response())
        }
        Err(UseCaseError::Unauthorized) => {
            Ok((clear_session_cookies()?, UseCaseError::Unauthorized).into_response())
        }
        Err(error) => Err(error),
    }
}

#[utoipa::path(
    post,
    path = "/sign-out",
    tag = "session",
    operation_id = "signOut",
    responses(
        (status = 204, description = "Session of the access or refresh cookie ended, if any; cookies always cleared"),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
    )
)]
async fn sign_out(
    State(state): State<SessionState>,
    user: Option<Extension<SignedInUser>>,
    headers: HeaderMap,
) -> Result<Response, UseCaseError> {
    state
        .sign_out
        .handle(SignOutRequest {
            user: user.map(|Extension(user)| user),
            refresh_token: read_cookie(&headers, REFRESH_COOKIE).map(str::to_string),
        })
        .await?;
    Ok((clear_session_cookies()?, StatusCode::NO_CONTENT).into_response())
}

#[utoipa::path(
    get,
    path = "/me",
    tag = "session",
    operation_id = "getCurrentUser",
    responses(
        (status = 200, description = "Signed-in user. workspace is the active account of this session, null when there is none or when one must be chosen; workspaces lists every account of the person and is left out when there is none, each with is_suspended: every route of a suspended account answers 403 account_suspended, and signing out, the security of the person, the copy of their data and switching to another account stay open; agency_creation_enabled says whether the creation of agencies is turned on; departures_enabled whether somebody can leave an agency or be removed from it; properties_enabled whether the active account has properties, which an agency only has when they are turned on for agencies; developments_enabled whether it has developments too; development_units_enabled whether it has the units of the developments too; rental_months_enabled whether it has the months of the rentals too; rental_fees_enabled whether the fees of those months wait for a review in the finance too; can_register_properties whether the person may register a property in the active account, which property:write alone does not say; contract_templates_enabled whether the templates of contracts are turned on; site_enabled comes only when true: the active account, an individual one that is not suspended, may have a site; catalogue_enabled comes only when true: the active account, an individual one, is in the list of the catalogue between brokers; ad_texts_enabled comes only when true: the properties of the active account have the texts of the ad by channel; own_account_invitations_closed comes only when true: with the sign-up closed, the active account, an individual one, may not invite somebody to create an account of their own; visits_enabled comes only when true: a follow-up can be a visit; property_visits_enabled comes only when true: the page of a property has its visits; owner_search_enabled comes only when true: searchProperties exists, and also finds a property by the name of its owner; account_balances_enabled comes only when true: the finance has the balance of each account; undo_import_enabled comes only when true: the import of a bank statement can be undone; auto_charges_enabled comes only when true: a charge can enter the book by itself on its due day; property_match_enabled comes only when true: the active account has properties, and what a customer looks for is compared with them; proposals_enabled comes only when true: a proposal of a deal can have a state; proposals_on_home_enabled comes only when true: the open ones are listed too; rent_funnel_enabled comes only when true: a rental deal can be created; authorization_fee_hint_enabled comes only when true: the active account has properties, and the closing of a deal shows the agreed fee of the authorization of its property; contract_extra_fields_enabled comes only when true: the templates of contracts have the address of the property and the amounts in words; morning_email_enabled comes only when true: the person may turn on the e-mail of the morning; account_export_enabled comes only when true: the person is the owner of the active account, an individual one, and may ask for the file with its customers and deals; pending_terms comes only while there is a version of the terms to accept, and once it is required workspace is null and workspaces is left out; terms_notice comes only while there is a notice to dismiss, never together with pending_terms", body = CurrentUserResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
    )
)]
async fn get_current_user(
    State(state): State<SessionState>,
    user: SignedInUser,
    actor: Option<Extension<Actor>>,
) -> Result<Json<CurrentUserResponseBody>, UseCaseError> {
    let is_individual = actor
        .as_ref()
        .is_some_and(|Extension(actor)| actor.agency_member_id().is_none());
    let has_properties = match is_individual {
        true => state.properties_enabled,
        false => state.agency_properties_enabled && actor.is_some(),
    };
    // In an agency who registers becomes the captor, who reads the documents.
    let can_register_properties = has_properties
        && actor.as_ref().is_some_and(|Extension(actor)| {
            actor.require("property:write").is_ok()
                && (is_individual || actor.require("customer:document").is_ok())
        });
    let own_account_invitations_closed = is_individual
        && actor.as_ref().is_some_and(|Extension(actor)| {
            let only = state.only_own_account_inviters.as_ref();
            only.is_some_and(|accounts| !accounts.contains(&actor.workspace_id()))
        });
    let request = GetCurrentUserRequest {
        active_workspace_id: actor.map(|Extension(actor)| actor.workspace_id()),
    };
    let response = state.get_current_user.handle(&user, request).await?;
    let active_id = response.active.as_ref().map(|member| member.workspace_id());
    // None: every individual one.
    let is_let_in = |accounts: Option<&[Uuid]>| {
        is_individual
            && has_properties
            && response.memberships.iter().any(|membership| {
                let id = membership.member.workspace_id();
                Some(id) == active_id
                    && !membership.is_suspended
                    && accounts.is_none_or(|accounts| accounts.contains(&id))
            })
    };
    let site_enabled = is_let_in(state.site_accounts.as_deref());
    let catalogue_enabled = is_let_in(Some(&state.catalogue_accounts));
    let pending = response.pending_terms.as_ref();
    let are_terms_outdated = pending.is_some_and(|pending| pending.terms.is_outdated);
    let is_holder = is_individual
        && response.memberships.iter().any(|membership| {
            Some(membership.member.workspace_id()) == active_id
                && membership.member.role() == Role::Owner
                && !membership.is_suspended
        });
    let data = CurrentUserDto {
        contract_templates_enabled: state.contract_templates_enabled,
        contract_extra_fields_enabled: state.contract_extra_fields_enabled,
        own_account_invitations_closed,
        site_enabled,
        catalogue_enabled,
        ad_texts_enabled: state.ad_texts_enabled && has_properties,
        visits_enabled: state.visits_enabled,
        property_visits_enabled: state.property_visits_enabled && has_properties,
        owner_search_enabled: state.owner_search_enabled && has_properties,
        property_match_enabled: state.property_match_enabled && has_properties,
        development_units_enabled: state.development_units_enabled && is_individual,
        rental_fees_enabled: state.rental_fees_enabled && is_individual,
        transfer_shares_enabled: state.transfer_shares_enabled && is_individual,
        account_balances_enabled: state.account_balances_enabled,
        undo_import_enabled: state.undo_import_enabled,
        auto_charges_enabled: state.auto_charges_enabled,
        proposals_enabled: state.proposals_enabled,
        rent_funnel_enabled: state.rent_funnel_enabled,
        proposals_on_home_enabled: state.proposals_on_home_enabled,
        authorization_fee_hint_enabled: state.authorization_fee_hint_enabled && has_properties,
        // Its routes are closed until the terms are accepted.
        morning_email_enabled: state.morning_email_enabled && !are_terms_outdated,
        account_export_enabled: state.account_export_enabled && is_holder,
        ..CurrentUserDto::new(
            response,
            state.agency_creation_enabled,
            state.departures_enabled,
            has_properties,
            state.developments_enabled && is_individual,
            state.rental_months_enabled && is_individual,
            can_register_properties,
        )
    };
    Ok(Json(CurrentUserResponseBody { data }))
}

#[derive(Deserialize, ToSchema)]
struct SwitchWorkspaceBody {
    workspace_id: Uuid,
}

#[derive(Serialize, ToSchema)]
struct ActiveWorkspaceResponseBody {
    data: ActiveWorkspaceDto,
}

/// While a version of the terms has to be accepted, only the id.
#[derive(Serialize, ToSchema)]
struct ActiveWorkspaceDto {
    id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permissions: Option<Vec<String>>,
}

#[utoipa::path(
    put,
    path = "/active-workspace",
    tag = "session",
    operation_id = "switchWorkspace",
    request_body = SwitchWorkspaceBody,
    responses(
        (status = 200, description = "The account is now the active one in every tab of this session; other sessions keep theirs. While a version of the terms has to be accepted, the answer has only the id", body = ActiveWorkspaceResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 404, description = "Not an account of the caller, or it does not exist", body = ErrorBody),
        (status = 422, description = "Invalid workspace_id", body = ErrorBody),
    )
)]
async fn switch_workspace(
    State(state): State<SessionState>,
    user: SignedInUser,
    outdated: Option<Extension<TermsOutdated>>,
    body: Result<Json<SwitchWorkspaceBody>, JsonRejection>,
) -> Result<Json<ActiveWorkspaceResponseBody>, UseCaseError> {
    let Json(body) = body?;
    let request = SwitchWorkspaceRequest {
        workspace_id: body.workspace_id,
    };
    let response = state.switch_workspace.handle(&user, request).await?;
    let shown = CurrentUserWorkspaceDto::from(response.data);
    let accepted = outdated.is_none();
    Ok(Json(ActiveWorkspaceResponseBody {
        data: ActiveWorkspaceDto {
            id: shown.id,
            role: accepted.then_some(shown.role),
            permissions: accepted.then_some(shown.permissions),
        },
    }))
}

#[utoipa::path(
    get,
    path = "/sessions",
    tag = "session",
    operation_id = "listSessions",
    params(ListSessionsQuery),
    responses(
        (status = 200, description = "Active sessions, the current one first", body = SessionListResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 422, description = "Invalid query", body = ErrorBody),
    )
)]
async fn list_sessions(
    State(state): State<SessionState>,
    user: SignedInUser,
    query: Result<Query<ListSessionsQuery>, QueryRejection>,
) -> Result<Json<SessionListResponseBody>, UseCaseError> {
    let Query(query) = query?;
    let page = PageRequest::new(query.page, query.per_page)?;
    let response = state
        .list
        .handle(&user, ListSessionsRequest { page })
        .await?;
    Ok(Json(SessionListResponseBody {
        data: response
            .data
            .iter()
            .map(|session| SessionDto::new(session, &user))
            .collect(),
        meta: response.meta,
    }))
}

#[utoipa::path(
    delete,
    path = "/sessions/{id}",
    tag = "session",
    operation_id = "endSession",
    params(("id" = Uuid, Path)),
    responses(
        (status = 200, description = "Session ended; cookies are cleared when it is the current one", body = SessionResponseBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
        (status = 404, description = "Already ended, or not a session of this user", body = ErrorBody),
    )
)]
async fn end_session(
    State(state): State<SessionState>,
    user: SignedInUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Response, UseCaseError> {
    let Path(id) = id.map_err(|_| UseCaseError::NotFound("session"))?;
    let response = state.end.handle(&user, EndSessionRequest { id }).await?;
    let body = SessionResponseBody {
        data: SessionDto::new(&response.data, &user),
    };
    if body.data.current {
        return Ok((clear_session_cookies()?, Json(body)).into_response());
    }
    Ok(Json(body).into_response())
}

#[utoipa::path(
    delete,
    path = "/sessions",
    tag = "session",
    operation_id = "endAllSessions",
    responses(
        (status = 204, description = "Every session ended, the current one included; cookies cleared"),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not from the same origin", body = ErrorBody),
    )
)]
async fn end_all_sessions(
    State(state): State<SessionState>,
    user: SignedInUser,
) -> Result<Response, UseCaseError> {
    state.end_all.handle(&user).await?;
    Ok((clear_session_cookies()?, StatusCode::NO_CONTENT).into_response())
}
