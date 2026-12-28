use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::header;
use axum::middleware::{self, Next};
use serde_json::Value;
use shared_kernel::{Channel, InMemoryStorage, UseCaseError, clock};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

use crate::application::gateways::{InMemoryEmailGateway, InMemoryWhatsAppGateway};
use crate::application::limits::AuthLimits;
use crate::application::phone_code_budget::PhoneCodeBudget;
use crate::application::ports::fakes::FakePasswordHasher;
use crate::application::ports::{PasswordHasher, Secrets};
use crate::application::rate_limiter::RateLimiter;
use crate::application::repositories::fakes::{InMemoryAccountStore, InMemoryRateLimitRepository};
use crate::application::usecases::invitation::InvitationToken;
use crate::application::usecases::invitation::open::{
    OpenInvitationRequest, OpenInvitationResponse, OpenInvitationUseCase,
};
use crate::application::usecases::invitation::register::{
    RegisterInvitationRequest, RegisterInvitationUseCase,
};
use crate::application::usecases::invitation::resend::ResendInvitationUseCase;
use crate::context::{AuthConfig, AuthContext, CreciReviewAccounts};
use crate::enterprise::entities::{
    Invitation, InvitationData, Member, MemberData, PersonEvent, PersonEventKind, TermsSchedule,
    User, UserData, Workspace,
};
use crate::enterprise::value_objects::{
    Document, DocumentType, Email, Password, Phone, Role, WorkspaceKind,
};
use crate::infra::crypto::{AccessTokenKeys, AuthKeys, AwsLcSecrets};

pub const WEB_URL: &str = "https://imobflix.example";
const SHOWN_WORKSPACE: &str = "x-workspace-id";

fn keys() -> AuthKeys {
    AuthKeys::from_hex(&"01".repeat(32), &"02".repeat(32)).unwrap()
}

pub fn secrets() -> Arc<dyn Secrets> {
    Arc::new(AwsLcSecrets::new(&keys()))
}

pub fn context(pool: PgPool) -> AuthContext {
    // A failing test prints the reason behind each 500, which the answer hides.
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::ERROR)
        .with_test_writer()
        .try_init();
    let config = AuthConfig {
        keys: keys(),
        access_token_keys: AccessTokenKeys::from_hex(&"03".repeat(32), None).unwrap(),
        limits: AuthLimits::default(),
        terms: TermsSchedule::default(),
        trusted_proxies: Vec::new(),
        evolution_webhook_key: None,
        phone_code_budget: PhoneCodeBudget::default(),
        web_url: WEB_URL.into(),
        support_email: None,
        agency_creation_enabled: false,
        departures_enabled: false,
        sign_up_open: true,
        own_account_inviters: Vec::new(),
        properties_enabled: false,
        developments_enabled: false,
        development_units_enabled: false,
        rental_months_enabled: false,
        ad_texts_enabled: false,
        rental_fees_enabled: false,
        transfer_shares_enabled: false,
        agency_properties_enabled: false,
        contract_templates_enabled: false,
        contract_extra_fields_enabled: false,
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
        person_event_retention: None,
        creci_review: Some(CreciReviewAccounts::All),
    };
    let mut context = AuthContext::new(
        pool,
        config,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
        Arc::new(InMemoryStorage::default()),
    );
    context.password_hasher = Arc::new(FakePasswordHasher);
    context
}

pub fn unreachable_context() -> AuthContext {
    context(
        PgPoolOptions::new()
            .connect_lazy("postgres://nobody@127.0.0.1:1/none")
            .unwrap(),
    )
}

pub fn verified_user(email: &str) -> User {
    let now = clock::now();
    User::restore(
        Uuid::now_v7(),
        UserData {
            name: "Pessoa Inventada".into(),
            email: Email::parse(email).unwrap(),
            phone: Phone::parse("62900000001").unwrap(),
            password_hash: "fake:senhalonga1!".into(),
            email_verified_at: Some(now),
            phone_verified_at: Some(now),
        },
    )
}

pub fn person_event(user_id: Uuid) -> PersonEvent {
    PersonEvent::new(PersonEventKind::SessionStarted, user_id, None, clock::now())
}

pub async fn person_events(pool: &PgPool, user_id: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT event FROM auth.person_events WHERE user_id = $1 ORDER BY occurred_at, id",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

pub async fn insert_user(pool: &PgPool, email: &str, phone: &str) -> Uuid {
    let id = insert_unverified_user(pool, email, phone).await;
    sqlx::query(
        "UPDATE auth.users SET email_verified_at = now(), phone_verified_at = now() WHERE id = $1",
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    id
}

pub async fn insert_unverified_user(pool: &PgPool, email: &str, phone: &str) -> Uuid {
    let id = Uuid::now_v7();
    let email = Email::parse(email).unwrap();
    let password = Password::new("senhalonga1!".into()).unwrap();
    sqlx::query(
        "INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, created_at, updated_at) \
         VALUES ($1, 'Pessoa Inventada', $2, $3, $4, $5, now(), now())",
    )
    .bind(id)
    .bind(email.address())
    .bind(email.normalized())
    .bind(Phone::parse(phone).unwrap().as_e164())
    .bind(FakePasswordHasher.hash(&password).await.unwrap())
    .execute(pool)
    .await
    .unwrap();
    id
}

pub async fn insert_workspace(pool: &PgPool, cpf: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at) \
         VALUES ($1, 'Conta Inventada', 'cpf', $2, now(), now())",
    )
    .bind(id)
    .bind(cpf)
    .execute(pool)
    .await
    .unwrap();
    id
}

pub async fn insert_agency(pool: &PgPool, cnpj: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, hold_days, created_at, updated_at) \
         VALUES ($1, 'Imobiliária Inventada', 'agency', 'cnpj', $2, 90, now(), now())",
    )
    .bind(id)
    .bind(cnpj)
    .execute(pool)
    .await
    .unwrap();
    id
}

pub async fn insert_member(pool: &PgPool, workspace_id: Uuid, user_id: Uuid, role: Role) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO auth.members (id, workspace_id, kind, user_id, role, created_at, updated_at) \
         VALUES ($1, $2, (SELECT kind FROM auth.workspaces WHERE id = $2), $3, $4, now(), now())",
    )
    .bind(id)
    .bind(workspace_id)
    .bind(user_id)
    .bind(role.as_str())
    .execute(pool)
    .await
    .unwrap();
    id
}

pub fn showing_the_active_account(router: Router) -> Router {
    let api = router.clone();
    router.layer(middleware::from_fn(
        move |mut request: Request, next: Next| {
            let api = api.clone();
            async move {
                if !request.method().is_safe() && !request.headers().contains_key(SHOWN_WORKSPACE) {
                    let mut me = axum::http::Request::get("/me").body(Body::empty()).unwrap();
                    if let Some(cookies) = request.headers().get(header::COOKIE) {
                        me.headers_mut().insert(header::COOKIE, cookies.clone());
                    }
                    let me = api.oneshot(me).await.unwrap().into_body();
                    let me = to_bytes(me, usize::MAX).await.unwrap();
                    let me: Value = serde_json::from_slice(&me).unwrap_or_default();
                    if let Some(id) = me["data"]["workspace"]["id"].as_str() {
                        let id = id.parse().unwrap();
                        request.headers_mut().insert(SHOWN_WORKSPACE, id);
                    }
                }
                next.run(request).await
            }
        },
    ))
}

pub async fn wait_for_a_blocked_query(pool: &PgPool) {
    for _ in 0..500 {
        let blocked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_stat_activity \
             WHERE datname = current_database() AND wait_event_type = 'Lock')",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if blocked {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("no query waited for a lock");
}

pub fn code_in(text: &str) -> String {
    text.split(|character: char| !character.is_ascii_digit())
        .find(|digits| digits.len() == 6)
        .unwrap()
        .to_string()
}

fn user(email: &str, verified: bool) -> User {
    let verified_at = verified.then(clock::now);
    User::restore(
        Uuid::now_v7(),
        UserData {
            name: "Pessoa Inventada".into(),
            email: Email::parse(email).unwrap(),
            phone: Phone::parse("62900000000").unwrap(),
            password_hash: String::new(),
            email_verified_at: verified_at,
            phone_verified_at: verified_at,
        },
    )
}

pub fn account_store() -> (Arc<InMemoryAccountStore>, [Member; 5]) {
    let document = Document::parse(DocumentType::Cpf, "52998224725").unwrap();
    store_with(WorkspaceKind::Individual, document, Role::ALL)
}

pub fn agency_store() -> (Arc<InMemoryAccountStore>, [Member; 3]) {
    let document = Document::parse(DocumentType::Cnpj, "11222333000181").unwrap();
    let roles = [Role::Owner, Role::Admin, Role::Broker];
    store_with(WorkspaceKind::Agency, document, roles)
}

fn store_with<const N: usize>(
    kind: WorkspaceKind,
    document: Document,
    roles: [Role; N],
) -> (Arc<InMemoryAccountStore>, [Member; N]) {
    let store = InMemoryAccountStore::default();
    let workspace = Workspace::new("Conta Inventada", kind, document, clock::now()).unwrap();
    let members = roles.map(|role| {
        let user = user(&format!("{}@example.com", role.as_str()), true);
        let member = Member::new(MemberData {
            workspace_id: workspace.id(),
            workspace_kind: kind,
            user_id: user.id(),
            role,
            finance_granted: false,
        })
        .unwrap();
        store.state().users.push(user);
        store.state().members.push(member.clone());
        member
    });
    store.state().workspaces.push(workspace);
    (Arc::new(store), members)
}

pub fn token_in(text: &str) -> &str {
    let (_, rest) = text.split_once("/convite#token=").unwrap();
    rest.split_whitespace().next().unwrap()
}

pub struct InvitationFixture {
    pub store: Arc<InMemoryAccountStore>,
    pub members: [Member; 5],
    pub email_gateway: Arc<InMemoryEmailGateway>,
    pub secrets: Arc<dyn Secrets>,
    rate_limiter: Arc<RateLimiter>,
}

impl InvitationFixture {
    pub fn new() -> Self {
        let (store, members) = account_store();
        Self {
            store,
            members,
            email_gateway: Arc::new(InMemoryEmailGateway::default()),
            secrets: secrets(),
            rate_limiter: Arc::new(RateLimiter::new(
                Arc::new(InMemoryRateLimitRepository::default()),
                secrets(),
            )),
        }
    }

    pub fn register(&self) -> RegisterInvitationUseCase {
        RegisterInvitationUseCase {
            invitation_repository: self.store.clone(),
            member_repository: self.store.clone(),
            membership_repository: self.store.clone(),
            workspace_repository: self.store.clone(),
            email_gateway: self.email_gateway.clone(),
            secrets: self.secrets.clone(),
            rate_limiter: self.rate_limiter.clone(),
            emails_per_workspace: AuthLimits::default().invitation_emails_per_workspace,
            emails_per_user: AuthLimits::default().invitation_emails_per_user,
            web_url: WEB_URL.into(),
            support_email: Some(Email::parse("suporte@example.com").unwrap()),
            only_own_account_inviters: None,
        }
    }

    pub fn resend(&self) -> ResendInvitationUseCase {
        ResendInvitationUseCase {
            invitation_repository: self.store.clone(),
            membership_repository: self.store.clone(),
            workspace_repository: self.store.clone(),
            email_gateway: self.email_gateway.clone(),
            secrets: self.secrets.clone(),
            rate_limiter: self.rate_limiter.clone(),
            emails_per_workspace: AuthLimits::default().invitation_emails_per_workspace,
            emails_per_user: AuthLimits::default().invitation_emails_per_user,
            web_url: WEB_URL.into(),
            support_email: Some(Email::parse("suporte@example.com").unwrap()),
            only_own_account_inviters: None,
        }
    }

    pub fn open_use_case(&self) -> OpenInvitationUseCase {
        OpenInvitationUseCase {
            invitation_repository: self.store.clone(),
            workspace_repository: self.store.clone(),
            user_repository: self.store.clone(),
            membership_repository: self.store.clone(),
            secrets: self.secrets.clone(),
        }
    }

    pub async fn open(
        &self,
        token: InvitationToken,
        user_id: Option<Uuid>,
    ) -> Result<OpenInvitationResponse, UseCaseError> {
        self.open_use_case()
            .handle(OpenInvitationRequest { token, user_id })
            .await
    }

    pub fn add_workspace_of(&self, user_id: Uuid, document: &str) -> Member {
        let document = Document::parse(DocumentType::Cnpj, document).unwrap();
        let kind = WorkspaceKind::Agency;
        let workspace = Workspace::new("Outra Conta", kind, document, clock::now()).unwrap();
        let member = Member::new(MemberData {
            workspace_id: workspace.id(),
            workspace_kind: kind,
            user_id,
            role: Role::Owner,
            finance_granted: false,
        })
        .unwrap();
        self.store.state().workspaces.push(workspace);
        self.store.state().members.push(member.clone());
        member
    }

    pub async fn invite(&self, email: &str, role: &str) -> Invitation {
        self.send(email, Some(role)).await
    }

    pub async fn invite_to_create(&self, email: &str) -> Invitation {
        self.send(email, None).await
    }

    async fn send(&self, email: &str, role: Option<&str>) -> Invitation {
        self.register()
            .handle(
                &self.members[0].actor(Channel::Web),
                RegisterInvitationRequest {
                    email: email.into(),
                    role: role.map(Into::into),
                },
            )
            .await
            .unwrap()
            .data
    }

    pub fn last_token(&self) -> InvitationToken {
        let message = self.email_gateway.sent().pop().unwrap();
        InvitationToken::received(token_in(&message.text).into())
    }

    pub fn add_user(&self, email: &str, verified: bool) -> Uuid {
        let user = user(email, verified);
        let id = user.id();
        self.store.state().users.push(user);
        id
    }

    pub fn expire_invitations(&self) {
        for invitation in &mut self.store.state().invitations {
            *invitation = Invitation::restore(
                invitation.id(),
                InvitationData {
                    workspace_id: invitation.workspace_id(),
                    email: invitation.email().clone(),
                    role: invitation.role(),
                    token_hash: invitation.token_hash().to_string(),
                    invited_by: invitation.invited_by(),
                    created_at: invitation.created_at(),
                    expires_at: clock::now(),
                },
            );
        }
    }
}
