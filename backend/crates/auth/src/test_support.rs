use std::sync::Arc;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

use crate::application::gateways::{InMemoryEmailGateway, InMemoryWhatsAppGateway};
use crate::application::limits::AuthLimits;
use crate::application::phone_code_budget::PhoneCodeBudget;
use crate::application::ports::fakes::FakePasswordHasher;
use crate::application::ports::{PasswordHasher, Secrets};
use crate::context::{AuthConfig, AuthContext};
use crate::enterprise::value_objects::{Email, Password, Phone, Role};
use crate::infra::crypto::{AccessTokenKeys, AuthKeys, AwsLcSecrets};

fn keys() -> AuthKeys {
    AuthKeys::from_hex(&"01".repeat(32), &"02".repeat(32)).unwrap()
}

pub fn secrets() -> Arc<dyn Secrets> {
    Arc::new(AwsLcSecrets::new(&keys()))
}

pub fn context(pool: PgPool) -> AuthContext {
    let config = AuthConfig {
        keys: keys(),
        access_token_keys: AccessTokenKeys::from_hex(&"03".repeat(32), None).unwrap(),
        limits: AuthLimits::default(),
        trusted_proxies: Vec::new(),
        evolution_webhook_key: None,
        phone_code_budget: PhoneCodeBudget::default(),
    };
    let mut context = AuthContext::new(
        pool,
        config,
        Arc::new(InMemoryEmailGateway::default()),
        Arc::new(InMemoryWhatsAppGateway::default()),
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

pub async fn insert_member(pool: &PgPool, workspace_id: Uuid, user_id: Uuid, role: Role) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO auth.members (id, workspace_id, user_id, role, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, now(), now())",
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

pub fn code_in(text: &str) -> String {
    text.split(|character: char| !character.is_ascii_digit())
        .find(|digits| digits.len() == 6)
        .unwrap()
        .to_string()
}
