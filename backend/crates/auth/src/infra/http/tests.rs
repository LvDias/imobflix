use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{ConnectInfo, Request};
use axum::http::{Method, StatusCode, header};
use serde_json::{Value, json};
use shared_kernel::{SignedInUser, WORKSPACE_CREATED, clock};
use sqlx::PgPool;
use tokio::task::JoinSet;
use tower::ServiceExt;
use uuid::Uuid;

use super::{protect, router};
use crate::application::gateways::{InMemoryEmailGateway, InMemoryWhatsAppGateway};
use crate::application::repositories::traits::{SessionRepository, UserRepository};
use crate::context::AuthContext;
use crate::enterprise::entities::Session;
use crate::enterprise::value_objects::{Device, Role};
use crate::infra::database::{PostgresSessionRepository, PostgresUserRepository};
use crate::test_support::{
    code_in, context, insert_member, insert_user, insert_workspace, person_event,
    showing_the_active_account, token_in, wait_for_a_blocked_query,
};

mod agency_rule;
mod own_account_invitations;
mod sent_invitations;
mod several_accounts;
mod sign_up_switch;
mod suspended_accounts;
mod terms;
mod workspace_kind;

const CPF_A: &str = "52998224725";
const CPF_B: &str = "11144477735";

struct Reply {
    status: StatusCode,
    cookie: Option<String>,
    cookies: String,
    body: Value,
}

impl Reply {
    fn error(&self) -> (u16, &str, Option<&str>) {
        let error = &self.body["error"];
        (
            self.status.as_u16(),
            error["code"].as_str().unwrap_or_default(),
            error["field"].as_str(),
        )
    }
}

#[derive(Clone)]
struct Api {
    pool: PgPool,
    context: AuthContext,
    router: Router,
    email_gateway: Arc<InMemoryEmailGateway>,
    whatsapp_gateway: Arc<InMemoryWhatsAppGateway>,
}

impl Api {
    async fn new(pool: PgPool) -> Self {
        Self::with(context(pool)).await
    }

    async fn with(context: AuthContext) -> Self {
        shared_kernel::migrate(&context.pool).await.unwrap();
        let email_gateway = Arc::new(InMemoryEmailGateway::default());
        let whatsapp_gateway = Arc::new(InMemoryWhatsAppGateway::default());
        let context = AuthContext {
            email_gateway: email_gateway.clone(),
            whatsapp_gateway: whatsapp_gateway.clone(),
            ..context
        };
        Self {
            pool: context.pool.clone(),
            router: showing_the_active_account(protect(router(context.clone()), &context)),
            context,
            email_gateway,
            whatsapp_gateway,
        }
    }

    async fn session_cookie(&self, user_id: Uuid) -> String {
        let user = PostgresUserRepository::new(self.pool.clone())
            .find_by_id(user_id)
            .await
            .unwrap()
            .unwrap();
        let now = clock::now();
        let session = Session::new(user_id, Device::default(), now);
        let started = PostgresSessionRepository::new(self.pool.clone())
            .start(
                &session,
                &Uuid::now_v7().to_string(),
                user.password_hash(),
                &person_event(user_id),
            )
            .await;
        assert!(started.unwrap());
        let signed_in = SignedInUser {
            user_id,
            session_id: session.id(),
        };
        let keys = &self.context.config.access_token_keys;
        format!("__Host-access={}", keys.issue(signed_in, now).unwrap())
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        user: Option<Uuid>,
        cookie: Option<&str>,
        body: Value,
    ) -> Reply {
        let mut cookies: Vec<String> = cookie.map(str::to_string).into_iter().collect();
        if let Some(user) = user {
            cookies.push(self.session_cookie(user).await);
        }
        self.send(method, path, &cookies.join("; "), "same-origin", body)
            .await
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        cookies: &str,
        site: &str,
        body: Value,
    ) -> Reply {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::COOKIE, cookies)
            .header("sec-fetch-site", site)
            .body(match body {
                Value::Null => Body::empty(),
                body => Body::from(body.to_string()),
            })
            .unwrap();
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 4000))));
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let set_cookies: Vec<String> = response
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|value| value.to_str().unwrap().to_string())
            .collect();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Reply {
            status,
            cookie: set_cookies.first().cloned(),
            cookies: set_cookies
                .iter()
                .filter_map(|cookie| cookie.split(';').next())
                .collect::<Vec<_>>()
                .join("; "),
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn post(&self, path: &str, user: Uuid, body: Value) -> Reply {
        self.call(Method::POST, path, Some(user), None, body).await
    }

    async fn get(&self, path: &str, user: Uuid) -> Reply {
        self.call(Method::GET, path, Some(user), None, Value::Null)
            .await
    }

    async fn create_workspace(&self, user: Uuid, document: &str) -> Reply {
        let body = json!({ "name": "Ana Imóveis", "document_type": "cpf", "document": document });
        self.post("/workspaces", user, body).await
    }

    async fn invite(&self, user: Uuid, email: &str, role: &str) -> Reply {
        self.post(
            "/invitations",
            user,
            json!({ "email": email, "role": role }),
        )
        .await
    }

    async fn invite_to_create(&self, user: Uuid, email: &str) -> Reply {
        let body = json!({ "email": email, "kind": "own_account" });
        self.post("/invitations", user, body).await
    }

    async fn open_last_invitation(&self, user: Option<Uuid>) -> (String, Reply) {
        let message = self.email_gateway.sent().pop().unwrap();
        let token = token_in(&message.text).to_string();
        let body = json!({ "token": token });
        let reply = self
            .call(Method::POST, "/opened-invitation", user, None, body)
            .await;
        (token, reply)
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn outbox(&self) -> String {
        sqlx::query_scalar(
            "SELECT coalesce(string_agg(event_type || payload::text, ' '), '') FROM kernel.outbox",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

async fn all<F: Future<Output = Reply> + Send + 'static>(
    calls: impl IntoIterator<Item = F>,
) -> Vec<Reply> {
    calls.into_iter().collect::<JoinSet<_>>().join_all().await
}

#[sqlx::test(migrations = "./migrations")]
async fn routes_need_a_session_and_business_routes_need_a_workspace(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let user = insert_user(&pool, "ana@example.com", "62900000001").await;
    let id = Uuid::now_v7();
    for (method, path, status_without_workspace) in [
        (Method::GET, "/members".to_string(), 403),
        (Method::PATCH, format!("/members/{id}"), 403),
        (Method::DELETE, format!("/members/{id}"), 403),
        (Method::GET, "/invitations".into(), 403),
        (Method::POST, "/invitations".into(), 403),
        (Method::DELETE, format!("/invitations/{id}"), 403),
        (Method::POST, format!("/invitations/{id}/resend"), 403),
        (Method::POST, "/workspaces".into(), 422),
        (Method::POST, "/opened-invitation/accept".into(), 404),
    ] {
        let call = |user| api.call(method.clone(), &path, user, None, json!({}));
        assert_eq!(call(None).await.status, StatusCode::UNAUTHORIZED, "{path}");
        let reply = call(Some(user)).await;
        assert_eq!(reply.status.as_u16(), status_without_workspace, "{path}");
        if status_without_workspace == 403 {
            assert_eq!(reply.error().1, "workspace_required");
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn creating_a_workspace_publishes_it_once_and_masks_the_document(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let ana = insert_user(&pool, "ana@example.com", "62900000001").await;

    let replies = all((0..5).map(|_| {
        let api = api.clone();
        async move { api.create_workspace(ana, "529.982.247-25").await }
    }))
    .await;

    for reply in &replies {
        assert_eq!(reply.status, StatusCode::CREATED);
        assert_eq!(reply.body, replies[0].body);
    }
    assert_eq!(api.count("SELECT count(*) FROM auth.workspaces").await, 1);
    let published: Vec<(Uuid, Value)> =
        sqlx::query_as("SELECT workspace_id, payload FROM kernel.outbox WHERE event_type = $1")
            .bind(WORKSPACE_CREATED)
            .fetch_all(&pool)
            .await
            .unwrap();
    let [(workspace_id, payload)] = &published[..] else {
        panic!("published {} times", published.len());
    };
    assert_eq!(replies[0].body["data"]["id"], json!(workspace_id));
    assert_eq!(payload["workspace_id"], json!(workspace_id));
    assert!(!api.outbox().await.contains(CPF_A));
    let members = api.get("/members", ana).await;
    assert_eq!(members.body["data"][0]["role"], "owner");
}

#[sqlx::test(migrations = "./migrations")]
async fn two_people_with_the_same_document_at_once_get_one_workspace(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    let mut calls = Vec::new();
    for index in 0..6 {
        let email = format!("pessoa{index}@example.com");
        let user = insert_user(&pool, &email, &format!("6290000000{index}")).await;
        let api = api.clone();
        calls.push(async move { api.create_workspace(user, CPF_A).await });
    }

    let replies = all(calls).await;

    let created = replies.iter().filter(|r| r.status == StatusCode::CREATED);
    assert_eq!(created.count(), 1);
    for reply in replies.iter().filter(|r| r.status != StatusCode::CREATED) {
        assert_eq!(reply.error(), (422, "validation_error", Some("document")));
        assert_eq!(
            reply.body["error"]["message"],
            "Não foi possível usar este documento. Fale com o suporte."
        );
    }
    assert_eq!(api.count("SELECT count(*) FROM auth.members").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn twenty_simultaneous_refused_documents_never_pass_the_daily_limit(pool: PgPool) {
    let api = Api::new(pool.clone()).await;
    insert_workspace(&pool, CPF_A).await;
    let bia = insert_user(&pool, "bia@example.com", "62900000002").await;

    let replies = all((0..20).map(|_| {
        let api = api.clone();
        async move { api.create_workspace(bia, CPF_A).await }
    }))
    .await;

    let refused = replies.iter().filter(|r| r.status.as_u16() == 422).count();
    let limited = replies
        .iter()
        .filter(|r| r.error().1 == "daily_limit_reached")
        .count();
    assert_eq!((refused, limited), (5, 15));
}

struct TwoWorkspaces {
    api: Api,
    owner_a: Uuid,
    owner_b: Uuid,
    admin_b: Uuid,
    broker_b: Uuid,
    broker_b_member: Uuid,
}

async fn two_workspaces(pool: PgPool) -> TwoWorkspaces {
    let api = Api::new(pool.clone()).await;
    let owner_a = insert_user(&pool, "ana@example.com", "62900000001").await;
    let owner_b = insert_user(&pool, "bia@example.com", "62900000002").await;
    let admin_b = insert_user(&pool, "caio@example.com", "62900000003").await;
    let broker_b = insert_user(&pool, "davi@example.com", "62900000004").await;
    let a = insert_workspace(&pool, CPF_A).await;
    let b = insert_workspace(&pool, CPF_B).await;
    insert_member(&pool, a, owner_a, Role::Owner).await;
    let broker_b_member = insert_member(&pool, b, broker_b, Role::Broker).await;
    insert_member(&pool, b, admin_b, Role::Admin).await;
    insert_member(&pool, b, owner_b, Role::Owner).await;
    TwoWorkspaces {
        api,
        owner_a,
        owner_b,
        admin_b,
        broker_b,
        broker_b_member,
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn one_workspace_never_sees_or_changes_members_and_invitations_of_another(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_a,
        owner_b,
        broker_b_member,
        ..
    } = two_workspaces(pool).await;
    let invitation = api.invite(owner_b, "nova@example.com", "broker").await;
    let invitation_id = invitation.body["data"]["id"].as_str().unwrap().to_string();
    let events = api.count("SELECT count(*) FROM kernel.outbox").await;

    for (method, path) in [
        (Method::PATCH, format!("/members/{broker_b_member}")),
        (Method::DELETE, format!("/members/{broker_b_member}")),
        (Method::DELETE, format!("/invitations/{invitation_id}")),
        (Method::POST, format!("/invitations/{invitation_id}/resend")),
        (Method::DELETE, "/members/x".into()),
    ] {
        let body = json!({ "role": "assistant" });
        let reply = api.call(method, &path, Some(owner_a), None, body).await;
        assert_eq!(reply.error(), (404, "not_found", None), "{path}");
    }
    let members = api.get("/members", owner_a).await.body;
    assert_eq!(members["meta"]["total"], 1);
    assert_eq!(members["data"].as_array().unwrap().len(), 1);
    let invitations = api.get("/invitations", owner_a).await.body;
    assert_eq!(invitations["meta"]["total"], 0);
    assert_eq!(invitations["data"], json!([]));

    assert_eq!(api.get("/members", owner_b).await.body["meta"]["total"], 3);
    let kept = api.get("/invitations", owner_b).await.body;
    assert_eq!(kept["data"][0]["id"], invitation_id.as_str());
    assert_eq!(
        api.count("SELECT count(*) FROM kernel.outbox").await,
        events
    );
    let same_email = api.invite(owner_a, "davi@example.com", "broker").await;
    assert_eq!(same_email.status, StatusCode::CREATED);
}

#[sqlx::test(migrations = "./migrations")]
async fn members_are_listed_owner_first_and_emails_only_to_managers(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_b,
        admin_b,
        broker_b,
        ..
    } = two_workspaces(pool).await;

    for (user, sees_emails) in [(owner_b, true), (admin_b, true), (broker_b, false)] {
        let reply = api.get("/members", user).await;
        let members = reply.body["data"].as_array().unwrap();
        assert_eq!(members[0]["role"], "owner");
        assert!(
            members
                .iter()
                .all(|m| m["email"].is_string() == sees_emails)
        );
        let current: Vec<_> = members
            .iter()
            .filter(|m| m["is_current_user"] == json!(true))
            .collect();
        assert_eq!(current.len(), 1);
    }
    let page = api.get("/members?page=2&per_page=2", owner_b).await.body;
    assert_eq!(page["data"].as_array().unwrap().len(), 1);
    assert_eq!(page["meta"]["total"], 3);
    assert_eq!(
        api.get("/members?per_page=101", owner_b).await.error().2,
        Some("per_page")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_change_over_what_the_screen_no_longer_shows_writes_nothing(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_b,
        broker_b_member,
        ..
    } = two_workspaces(pool).await;
    let path = format!("/members/{broker_b_member}");
    let change = |body| api.call(Method::PATCH, &path, Some(owner_b), None, body);
    let stored = async || -> (String, bool) {
        sqlx::query_as("SELECT role, finance_granted FROM auth.members WHERE id = $1")
            .bind(broker_b_member)
            .fetch_one(&api.pool)
            .await
            .unwrap()
    };
    let on_the_screen = json!({ "role": "broker", "finance_granted": false });

    let elsewhere = json!({ "role": "assistant", "shown": on_the_screen });
    assert_eq!(change(elsewhere).await.status, StatusCode::OK);
    let undoing = json!({ "role": "broker", "finance_granted": true, "shown": on_the_screen });
    assert_eq!(change(undoing).await.error(), (409, "conflict", None));
    assert_eq!(stored().await, ("assistant".into(), false));
    let old_page = change(json!({ "role": "broker" })).await;
    assert_eq!(old_page.error(), (422, "page_outdated", None));
    assert_eq!(stored().await, ("assistant".into(), false));

    let shown = json!({ "role": "assistant", "finance_granted": false });
    let granted = json!({ "role": "broker", "finance_granted": true, "shown": shown });
    assert_eq!(change(granted.clone()).await.status, StatusCode::OK);
    assert_eq!(change(granted).await.status, StatusCode::OK);
    let shown = json!({ "role": "broker", "finance_granted": false });
    let over_the_grant = json!({ "role": "admin", "finance_granted": false, "shown": shown });
    let refused = change(over_the_grant).await;
    assert_eq!(refused.error(), (409, "conflict", None));
    assert_eq!(stored().await, ("broker".into(), true));
    assert_eq!(api.count("SELECT count(*) FROM kernel.outbox").await, 2);
}

/// Both screens show the same, and the two requests arrive together.
#[sqlx::test(migrations = "./migrations")]
async fn of_two_changes_over_the_same_screen_only_one_is_saved(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_b,
        admin_b,
        broker_b_member,
        ..
    } = two_workspaces(pool).await;
    let shown = json!({ "role": "broker", "finance_granted": false });
    let replies = all(
        [(owner_b, "admin"), (admin_b, "assistant")].map(|(user, role)| {
            let api = api.clone();
            let body = json!({ "role": role, "shown": shown });
            async move {
                let path = format!("/members/{broker_b_member}");
                api.call(Method::PATCH, &path, Some(user), None, body).await
            }
        }),
    )
    .await;
    let mut statuses: Vec<u16> = replies.iter().map(|reply| reply.status.as_u16()).collect();
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409]);
    assert_eq!(api.count("SELECT count(*) FROM kernel.outbox").await, 1);
}

/// The request passed the first check, and only then the change of who asks is saved.
#[sqlx::test(migrations = "./migrations")]
async fn a_manager_who_loses_the_role_meanwhile_saves_nothing(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_b,
        admin_b,
        broker_b_member,
        ..
    } = two_workspaces(pool).await;
    let invited = api.invite(owner_b, "nova@example.com", "broker").await;
    let invitation = invited.body["data"]["id"].as_str().unwrap().to_string();
    let member = format!("/members/{broker_b_member}");
    let shown = json!({ "role": "broker", "finance_granted": false });
    let change = json!({ "role": "admin", "shown": shown });
    let invite = json!({ "email": "outra@example.com", "role": "broker" });
    let saved =
        "SELECT (SELECT count(*) FROM kernel.outbox) + (SELECT count(*) FROM auth.invitations)";
    let before = api.count(saved).await;

    for lost in [
        "UPDATE auth.members SET role = 'broker' WHERE user_id = $1",
        "UPDATE auth.members SET deleted_at = now() WHERE user_id = $1",
    ] {
        for (method, path, body, status) in [
            (Method::PATCH, member.clone(), change.clone(), 409),
            (Method::DELETE, member.clone(), Value::Null, 409),
            (Method::POST, "/invitations".into(), invite.clone(), 403),
            (
                Method::POST,
                format!("/invitations/{invitation}/resend"),
                Value::Null,
                403,
            ),
            (
                Method::DELETE,
                format!("/invitations/{invitation}"),
                Value::Null,
                403,
            ),
        ] {
            let case = format!("{lost}: {method} {path}");
            let mut losing = api.pool.begin().await.unwrap();
            sqlx::query(lost)
                .bind(admin_b)
                .execute(&mut *losing)
                .await
                .unwrap();
            let asking = tokio::spawn({
                let api = api.clone();
                async move { api.call(method, &path, Some(admin_b), None, body).await }
            });
            wait_for_a_blocked_query(&api.pool).await;
            losing.commit().await.unwrap();

            let reply = asking.await.unwrap();
            assert_eq!(reply.status.as_u16(), status, "{case}");
            assert_eq!(api.count(saved).await, before, "{case}");
            sqlx::query(
                "UPDATE auth.members SET role = 'admin', deleted_at = NULL WHERE user_id = $1",
            )
            .bind(admin_b)
            .execute(&api.pool)
            .await
            .unwrap();
        }
    }
    let members = api.get("/members", owner_b).await.body;
    assert_eq!(members["meta"]["total"], 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn of_two_managers_who_change_each_other_only_one_does(pool: PgPool) {
    let TwoWorkspaces {
        api,
        admin_b,
        broker_b,
        broker_b_member,
        ..
    } = two_workspaces(pool).await;
    let admin_b_member: Uuid = sqlx::query_scalar("SELECT id FROM auth.members WHERE user_id = $1")
        .bind(admin_b)
        .fetch_one(&api.pool)
        .await
        .unwrap();
    let shown = json!({ "role": "admin", "finance_granted": false });
    let change = json!({ "role": "broker", "shown": shown });
    for round in 0..10 {
        sqlx::query(
            "UPDATE auth.members SET role = 'admin', deleted_at = NULL WHERE user_id IN ($1, $2)",
        )
        .bind(admin_b)
        .bind(broker_b)
        .execute(&api.pool)
        .await
        .unwrap();
        let method = [Method::PATCH, Method::DELETE][round % 2].clone();
        let replies = all(
            [(admin_b, broker_b_member), (broker_b, admin_b_member)].map(|(user, member)| {
                let (api, method, body) = (api.clone(), method.clone(), change.clone());
                async move {
                    let path = format!("/members/{member}");
                    api.call(method, &path, Some(user), None, body).await
                }
            }),
        )
        .await;
        let statuses: Vec<u16> = replies.iter().map(|reply| reply.status.as_u16()).collect();
        let saved = statuses.iter().filter(|status| **status == 200).count();
        // 403: the other one was done before this one came.
        let refused = statuses
            .iter()
            .all(|status| [200, 403, 409].contains(status));
        assert!(saved == 1 && refused, "{round}: {statuses:?}");
    }
}

/// Who asks is still a manager, but can no longer do all that was checked at the start.
#[sqlx::test(migrations = "./migrations")]
async fn a_manager_who_loses_the_finance_access_meanwhile_saves_nothing(pool: PgPool) {
    let TwoWorkspaces {
        api,
        admin_b,
        broker_b_member,
        ..
    } = two_workspaces(pool).await;
    let path = format!("/members/{broker_b_member}");
    let shown = json!({ "role": "broker", "finance_granted": false });
    let change = json!({ "role": "assistant", "shown": shown });
    let grant = "UPDATE auth.members SET finance_granted = $2 WHERE user_id = $1";
    let saved = "SELECT count(*) FROM kernel.outbox";
    let before = api.count(saved).await;

    for (method, body) in [(Method::PATCH, change), (Method::DELETE, Value::Null)] {
        sqlx::query(grant)
            .bind(admin_b)
            .bind(true)
            .execute(&api.pool)
            .await
            .unwrap();
        let mut losing = api.pool.begin().await.unwrap();
        sqlx::query(grant)
            .bind(admin_b)
            .bind(false)
            .execute(&mut *losing)
            .await
            .unwrap();
        let asking = tokio::spawn({
            let (api, method, path) = (api.clone(), method.clone(), path.clone());
            async move { api.call(method, &path, Some(admin_b), None, body).await }
        });
        wait_for_a_blocked_query(&api.pool).await;
        losing.commit().await.unwrap();

        let reply = asking.await.unwrap();
        assert_eq!(reply.status, StatusCode::CONFLICT, "{method}");
        assert_eq!(api.count(saved).await, before, "{method}");
    }
}

/// A request that waits for the first manager holds none of the others, so two requests never wait for each other.
#[sqlx::test(migrations = "./migrations")]
async fn the_managers_are_held_always_in_the_same_order(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_b,
        admin_b,
        broker_b_member,
        ..
    } = two_workspaces(pool).await;
    // Written again, the oldest membership is no longer the first in the table: only the order asked for keeps it first.
    sqlx::query("UPDATE auth.members SET role = 'admin' WHERE id = $1")
        .bind(broker_b_member)
        .execute(&api.pool)
        .await
        .unwrap();
    let managers: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, user_id FROM auth.members \
         WHERE workspace_id = (SELECT workspace_id FROM auth.members WHERE id = $1) ORDER BY id",
    )
    .bind(broker_b_member)
    .fetch_all(&api.pool)
    .await
    .unwrap();
    let ids: Vec<Uuid> = managers.iter().map(|(id, _)| *id).collect();
    assert_eq!((ids.len(), ids[0]), (3, broker_b_member));
    let (target, _) = managers.iter().find(|(_, user)| *user == admin_b).unwrap();
    let path = format!("/members/{target}");
    let hold = "SELECT id FROM auth.members WHERE id = $1 FOR UPDATE NOWAIT";
    let mut holding = api.pool.begin().await.unwrap();
    sqlx::query(hold)
        .bind(ids[0])
        .execute(&mut *holding)
        .await
        .unwrap();

    let asking = tokio::spawn({
        let api = api.clone();
        async move {
            api.call(Method::DELETE, &path, Some(owner_b), None, Value::Null)
                .await
        }
    });
    wait_for_a_blocked_query(&api.pool).await;
    for other in &ids[1..] {
        let held = sqlx::query(hold).bind(other).execute(&mut *holding).await;
        assert!(held.is_ok(), "{other} was already held");
    }
    holding.commit().await.unwrap();

    assert_eq!(asking.await.unwrap().status, StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_changed_role_and_a_removal_apply_to_the_next_request(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_b,
        broker_b,
        broker_b_member,
        ..
    } = two_workspaces(pool).await;
    let path = format!("/members/{broker_b_member}");
    let shown = json!({ "role": "broker", "finance_granted": false });
    let body = json!({ "role": "admin", "finance_granted": true, "shown": shown });

    let changed = api
        .call(Method::PATCH, &path, Some(owner_b), None, body)
        .await;
    assert_eq!(changed.status, StatusCode::OK);
    assert_eq!(changed.body["data"]["finance_granted"], json!(true));
    assert_eq!(
        api.get("/invitations", broker_b).await.status,
        StatusCode::OK
    );

    let remove = || api.call(Method::DELETE, &path, Some(owner_b), None, Value::Null);
    assert_eq!(remove().await.status, StatusCode::OK);
    assert_eq!(remove().await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        api.get("/members", broker_b).await.error().1,
        "workspace_required"
    );
    let audited: Vec<Value> = sqlx::query_scalar("SELECT payload FROM kernel.outbox ORDER BY id")
        .fetch_all(&api.pool)
        .await
        .unwrap();
    let actions: Vec<_> = audited.iter().map(|payload| &payload["action"]).collect();
    assert_eq!(actions, ["updated", "deleted"]);
    assert_eq!(audited[0]["channel"], "web");
    assert_eq!(audited[0]["actor_id"], json!(owner_b));
}

#[sqlx::test(migrations = "./migrations")]
async fn an_opened_invitation_survives_sign_up_and_is_accepted_only_on_request(pool: PgPool) {
    let TwoWorkspaces { api, owner_b, .. } = two_workspaces(pool.clone()).await;
    let invited = api.invite(owner_b, "Nova@example.com", "finance").await;
    assert_eq!(invited.status, StatusCode::CREATED);

    let (token, opened) = api.open_last_invitation(None).await;
    assert_eq!(
        opened.body["data"],
        json!({ "id": invited.body["data"]["id"], "kind": "member", "workspace_name": "Conta Inventada", "workspace_kind": "individual", "role": "finance", "viewer": "signed_out" })
    );
    let cookie = opened.cookie.unwrap();
    assert!(cookie.starts_with("__Host-invitation="));
    assert!(cookie.ends_with("; HttpOnly; Secure; SameSite=Lax"));
    let cookie = cookie.split(';').next().unwrap();

    let nova = insert_user(&pool, "nova@example.com", "62900000009").await;
    let call = |method, path, user| api.call(method, path, Some(user), Some(cookie), Value::Null);
    let seen = call(Method::GET, "/opened-invitation", nova).await;
    assert_eq!(seen.body["data"]["viewer"], "recipient");
    let seen = call(Method::GET, "/opened-invitation", owner_b).await;
    assert_eq!(seen.body["data"]["viewer"], "other_email");
    assert_eq!(
        api.get("/members", nova).await.error().1,
        "workspace_required"
    );
    let refused = call(Method::POST, "/opened-invitation/accept", owner_b).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);

    let accepted = call(Method::POST, "/opened-invitation/accept", nova).await;
    assert_eq!(accepted.status, StatusCode::OK);
    assert_eq!(accepted.body["data"]["role"], "finance");
    assert!(accepted.cookie.unwrap().contains("Max-Age=600;"));
    assert_eq!(api.get("/members", nova).await.status, StatusCode::OK);
    assert_eq!(
        api.get("/invitations", owner_b).await.body["meta"]["total"],
        0
    );

    let secret = token.split_once('.').unwrap().1;
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM auth.invitations")
        .fetch_one(&pool)
        .await
        .unwrap();
    let outbox = api.outbox().await.to_lowercase();
    assert!(!stored.contains(secret) && !outbox.contains(secret));
    assert!(!outbox.contains("nova@example.com") && !outbox.contains(&stored));
    for body in [invited.body, opened.body, accepted.body] {
        assert!(!body.to_string().contains(secret));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn cancelled_resent_and_expired_links_give_the_same_404(pool: PgPool) {
    let TwoWorkspaces { api, owner_b, .. } = two_workspaces(pool.clone()).await;
    let invited = api.invite(owner_b, "nova@example.com", "broker").await;
    let id = invited.body["data"]["id"].as_str().unwrap().to_string();
    let open = |token: String| {
        let body = json!({ "token": token });
        api.call(Method::POST, "/opened-invitation", None, None, body)
    };
    let (first, _) = api.open_last_invitation(None).await;

    let resent = api
        .post(&format!("/invitations/{id}/resend"), owner_b, Value::Null)
        .await;
    assert_eq!(resent.status, StatusCode::OK);
    let (second, opened) = api.open_last_invitation(None).await;
    assert_eq!(opened.status, StatusCode::OK);
    let replaced = open(first).await;

    sqlx::query("UPDATE auth.invitations SET expires_at = now() - interval '1 minute'")
        .execute(&pool)
        .await
        .unwrap();
    let expired = open(second.clone()).await;
    let listed = api.get("/invitations", owner_b).await.body;
    assert_eq!(listed["data"][0]["is_expired"], json!(true));

    sqlx::query("UPDATE auth.invitations SET expires_at = now() + interval '1 day'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(open(second.clone()).await.status, StatusCode::OK);
    let path = format!("/invitations/{id}");
    let cancelled = api
        .call(Method::DELETE, &path, Some(owner_b), None, Value::Null)
        .await;
    assert_eq!(cancelled.status, StatusCode::OK);

    for reply in [
        replaced,
        expired,
        open(second).await,
        open("x".into()).await,
    ] {
        assert_eq!(reply.error(), (404, "not_found", None));
        assert_eq!(reply.body, replaced_body());
        assert!(reply.cookie.is_none());
    }
    let invited_again = api.invite(owner_b, "nova@example.com", "broker").await;
    assert_eq!(invited_again.status, StatusCode::CREATED);
}

fn replaced_body() -> Value {
    json!({
        "error": { "code": "not_found", "message": "Registro não encontrado.", "field": null }
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn the_inviter_gets_the_same_answer_for_known_and_unknown_emails(pool: PgPool) {
    let TwoWorkspaces { api, owner_b, .. } = two_workspaces(pool).await;

    let known = api.invite(owner_b, "ana@example.com", "broker").await;
    let unknown = api.invite(owner_b, "ninguem@example.com", "broker").await;

    assert_eq!(known.status, unknown.status);
    let shape = |mut reply: Reply| {
        for field in ["id", "email", "expires_at"] {
            assert!(reply.body["data"][field].take().is_string());
        }
        reply.body
    };
    assert_eq!(shape(known), shape(unknown));
}

#[sqlx::test(migrations = "./migrations")]
async fn simultaneous_acceptances_join_each_account_once(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_a,
        owner_b,
        ..
    } = two_workspaces(pool.clone()).await;
    let nova = insert_user(&pool, "nova@example.com", "62900000009").await;
    let mut cookies = Vec::new();
    for owner in [owner_a, owner_b] {
        api.invite(owner, "nova@example.com", "broker").await;
        let (token, _) = api.open_last_invitation(None).await;
        cookies.push(format!("__Host-invitation={token}"));
    }

    let replies = all((0..10).map(|index| {
        let (api, cookie) = (api.clone(), cookies[index % 2].clone());
        async move {
            let path = "/opened-invitation/accept";
            api.call(Method::POST, path, Some(nova), Some(&cookie), Value::Null)
                .await
        }
    }))
    .await;

    let joined = replies.iter().filter(|r| r.status == StatusCode::OK);
    assert_eq!(joined.count(), 2);
    for reply in replies.iter().filter(|r| r.status != StatusCode::OK) {
        assert_eq!(reply.error(), (409, "conflict", None));
    }
    let members = "SELECT count(*) FROM auth.members WHERE deleted_at IS NULL";
    assert_eq!(api.count(members).await, 6);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_who_joined_with_a_link_and_is_still_in_learns_that_it_was_used(pool: PgPool) {
    let TwoWorkspaces { api, owner_b, .. } = two_workspaces(pool.clone()).await;
    let nova = insert_user(&pool, "nova@example.com", "62900000009").await;
    let stranger = insert_user(&pool, "outra@example.com", "62900000010").await;
    api.invite(owner_b, "nova@example.com", "broker").await;
    let (token, _) = api.open_last_invitation(None).await;
    let answers = async |user: Option<Uuid>, token: &str| {
        let cookie = format!("__Host-invitation={token}");
        let link = json!({ "token": token });
        let open = "/opened-invitation";
        let mut answers = vec![
            api.call(Method::POST, open, user, None, link).await,
            api.call(Method::GET, open, user, Some(&cookie), Value::Null)
                .await,
        ];
        if user.is_some() {
            let accept = "/opened-invitation/accept";
            answers.push(
                api.call(Method::POST, accept, user, Some(&cookie), Value::Null)
                    .await,
            );
        }
        answers
    };
    let unknown = async |user: Option<Uuid>, token: &str| {
        for reply in answers(user, token).await {
            assert_eq!(reply.error(), (404, "not_found", None));
            assert_eq!(reply.body, replaced_body());
            assert!(reply.cookie.is_none());
        }
    };
    let cookie = format!("__Host-invitation={token}");
    let accept = "/opened-invitation/accept";
    let joined = api
        .call(Method::POST, accept, Some(nova), Some(&cookie), Value::Null)
        .await;
    assert_eq!(joined.status, StatusCode::OK);
    let [members, outbox] = [
        "SELECT count(*) FROM auth.members",
        "SELECT count(*) FROM kernel.outbox",
    ];
    let before = [api.count(members).await, api.count(outbox).await];

    for reply in answers(Some(nova), &token).await {
        assert_eq!(reply.error(), (409, "conflict", None));
        assert!(!reply.body.to_string().contains("Conta Inventada"));
        assert!(reply.cookie.is_none());
    }
    let (id, secret) = token.split_once('.').unwrap();
    let wrong = format!("{id}.{}", secret.chars().rev().collect::<String>());
    unknown(Some(nova), &wrong).await;
    for user in [None, Some(owner_b), Some(stranger)] {
        unknown(user, &token).await;
    }
    assert_eq!([api.count(members).await, api.count(outbox).await], before);

    sqlx::query("UPDATE auth.members SET deleted_at = now() WHERE user_id = $1")
        .bind(nova)
        .execute(&pool)
        .await
        .unwrap();
    unknown(Some(nova), &token).await;

    let workspace_id = joined.body["data"]["id"].as_str().unwrap();
    api.invite(owner_b, "outra@example.com", "broker").await;
    let (cancelled, _) = api.open_last_invitation(None).await;
    sqlx::query("UPDATE auth.invitations SET deleted_at = now() WHERE accepted_at IS NULL")
        .execute(&pool)
        .await
        .unwrap();
    unknown(Some(stranger), &cancelled).await;
    let workspace_id: Uuid = workspace_id.parse().unwrap();
    insert_member(&pool, workspace_id, stranger, Role::Broker).await;
    unknown(Some(stranger), &cancelled).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn twenty_five_simultaneous_invitations_send_at_most_twenty_emails(pool: PgPool) {
    let TwoWorkspaces { api, owner_b, .. } = two_workspaces(pool).await;

    let replies = all((0..25).map(|index| {
        let api = api.clone();
        async move {
            let email = format!("pessoa{index}@example.com");
            api.invite(owner_b, &email, "broker").await
        }
    }))
    .await;

    let limited = replies.iter().filter(|r| r.status.as_u16() == 429).count();
    assert_eq!(limited, 5);
    assert_eq!(api.email_gateway.sent().len(), 20);
}

#[sqlx::test(migrations = "./migrations")]
async fn accepting_and_creating_a_workspace_at_once_both_succeed(pool: PgPool) {
    let TwoWorkspaces { api, owner_b, .. } = two_workspaces(pool.clone()).await;
    let documents = [
        "39053344705",
        "12345678062",
        "98765432029",
        "24681357090",
        "13579246070",
    ];
    for (round, document) in (0u8..).zip(documents) {
        let nova = insert_user(
            &pool,
            &format!("nova{round}@example.com"),
            &format!("6290000002{round}"),
        )
        .await;
        api.invite(owner_b, &format!("nova{round}@example.com"), "broker")
            .await;
        let (token, _) = api.open_last_invitation(None).await;
        let cookie = format!("__Host-invitation={token}");

        let accept = {
            let api = api.clone();
            async move {
                let path = "/opened-invitation/accept";
                api.call(Method::POST, path, Some(nova), Some(&cookie), Value::Null)
                    .await
            }
        };
        let create = {
            let api = api.clone();
            async move { api.create_workspace(nova, document).await }
        };
        let mut statuses: Vec<u16> = all([
            Box::pin(accept) as std::pin::Pin<Box<dyn Future<Output = Reply> + Send>>,
            Box::pin(create),
        ])
        .await
        .iter()
        .map(|reply| reply.status.as_u16())
        .collect();
        statuses.sort_unstable();

        assert_eq!(statuses, [200, 201]);
        let memberships = api
            .count("SELECT count(*) FROM auth.members WHERE deleted_at IS NULL")
            .await;
        assert_eq!(memberships, 4 + 2 * (i64::from(round) + 1));
        let orphans = api
            .count(
                "SELECT count(*) FROM auth.workspaces w WHERE NOT EXISTS \
                 (SELECT 1 FROM auth.members m WHERE m.workspace_id = w.id)",
            )
            .await;
        assert_eq!(orphans, 0);
        sqlx::query("DELETE FROM auth.rate_limits")
            .execute(&pool)
            .await
            .unwrap();
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_admin_cannot_hand_out_finance_or_touch_the_owner_over_http(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_b,
        admin_b,
        broker_b_member,
        ..
    } = two_workspaces(pool).await;
    let members = api.get("/members", owner_b).await.body;
    let id_of = |role: &str| {
        members["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|member| member["role"] == role)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let (owner_id, admin_id) = (id_of("owner"), id_of("admin"));
    let events = api.count("SELECT count(*) FROM kernel.outbox").await;

    let finance_invite = api.invite(admin_b, "nova@example.com", "finance").await;
    assert_eq!(finance_invite.status, StatusCode::FORBIDDEN);
    let owner_invite = api.invite(admin_b, "nova@example.com", "owner").await;
    assert_eq!(owner_invite.error().0, 422);
    for (path, body) in [
        (
            format!("/members/{broker_b_member}"),
            json!({ "role": "finance" }),
        ),
        (
            format!("/members/{broker_b_member}"),
            json!({ "role": "broker", "finance_granted": true }),
        ),
        (format!("/members/{owner_id}"), json!({ "role": "admin" })),
        (format!("/members/{admin_id}"), json!({ "role": "broker" })),
    ] {
        let reply = api
            .call(Method::PATCH, &path, Some(admin_b), None, body)
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}");
    }
    for path in [
        format!("/members/{owner_id}"),
        format!("/members/{admin_id}"),
    ] {
        let reply = api
            .call(Method::DELETE, &path, Some(admin_b), None, Value::Null)
            .await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path}");
    }
    assert_eq!(
        api.count("SELECT count(*) FROM kernel.outbox").await,
        events
    );
    assert_eq!(api.count("SELECT count(*) FROM auth.invitations").await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_person_opens_the_link_signs_up_and_returns_to_the_invitation(pool: PgPool) {
    let TwoWorkspaces { api, owner_b, .. } = two_workspaces(pool).await;
    api.invite(owner_b, "nova@example.com", "assistant").await;
    let (_, opened) = api.open_last_invitation(None).await;
    let invitation = opened.cookies;
    let send = |method, path, cookies: String, body| {
        let api = api.clone();
        async move { api.send(method, path, &cookies, "same-origin", body).await }
    };

    let body = json!({
        "name": "Pessoa Nova",
        "email": "nova@example.com",
        "phone": "62900000009",
        "password": "senhalonga1!",
        "terms": true,
        "terms_version": "0.1"
    });
    let signed_up = send(Method::POST, "/sign-ups", invitation.clone(), body).await;
    assert!(signed_up.status.is_success(), "{}", signed_up.body);
    let pending = format!("{invitation}; {}", signed_up.cookies);
    let path = "/opened-invitation";
    let seen = send(Method::GET, path, pending.clone(), Value::Null).await;
    assert_eq!(seen.body["data"]["viewer"], "signed_out");
    let accept = "/opened-invitation/accept";
    let early = send(Method::POST, accept, pending.clone(), Value::Null).await;
    assert_eq!(early.status, StatusCode::UNAUTHORIZED);

    let code = code_in(&api.email_gateway.sent().pop().unwrap().text);
    let confirm = "/sign-ups/current/email/confirm";
    let email = send(
        Method::POST,
        confirm,
        pending.clone(),
        json!({ "code": code }),
    )
    .await;
    assert_eq!(email.status, StatusCode::OK);
    let code = api.whatsapp_gateway.sent().pop().unwrap().1;
    let confirm = "/sign-ups/current/phone/confirm";
    let phone = send(Method::POST, confirm, pending, json!({ "code": code })).await;
    assert_eq!(phone.status, StatusCode::OK);

    let signed_in = format!("{invitation}; {}", phone.cookies);
    let seen = send(Method::GET, path, signed_in.clone(), Value::Null).await;
    assert_eq!(seen.body["data"]["viewer"], "recipient");
    let accepted = send(Method::POST, accept, signed_in.clone(), Value::Null).await;
    assert_eq!(accepted.status, StatusCode::OK);
    let members = send(Method::GET, "/members", signed_in, Value::Null).await;
    assert_eq!(members.body["meta"]["total"], 4);
}

#[sqlx::test(migrations = "./migrations")]
async fn signing_in_returns_to_the_invitation_and_signing_out_stops_the_acceptance(pool: PgPool) {
    let TwoWorkspaces { api, owner_b, .. } = two_workspaces(pool.clone()).await;
    insert_user(&pool, "nova@example.com", "62900000009").await;
    api.invite(owner_b, "nova@example.com", "broker").await;
    let (_, opened) = api.open_last_invitation(None).await;
    let invitation = opened.cookies;
    let sign_in = || {
        let body = json!({ "email": "nova@example.com", "password": "senhalonga1!" });
        api.send(Method::POST, "/sign-in", &invitation, "same-origin", body)
    };
    let send = |method, path, cookies: String| {
        let api = api.clone();
        async move {
            api.send(method, path, &cookies, "same-origin", Value::Null)
                .await
        }
    };
    let accept = "/opened-invitation/accept";

    let first = sign_in().await;
    assert_eq!(first.status, StatusCode::OK);
    let ended = format!("{invitation}; {}", first.cookies);
    let seen = send(Method::GET, "/opened-invitation", ended.clone()).await;
    assert_eq!(seen.body["data"]["viewer"], "recipient");
    assert!(
        send(Method::POST, "/sign-out", ended.clone())
            .await
            .status
            .is_success()
    );
    let seen = send(Method::GET, "/opened-invitation", ended.clone()).await;
    assert_eq!(seen.body["data"]["viewer"], "signed_out");
    let refused = send(Method::POST, accept, ended).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);

    let second = sign_in().await;
    let signed_in = format!("{invitation}; {}", second.cookies);
    let accepted = send(Method::POST, accept, signed_in.clone()).await;
    assert_eq!(accepted.status, StatusCode::OK);
    let members = send(Method::GET, "/members", signed_in).await;
    assert_eq!(members.status, StatusCode::OK);
}

#[sqlx::test(migrations = "./migrations")]
async fn writes_from_another_site_are_refused_and_change_nothing(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_b,
        broker_b_member,
        ..
    } = two_workspaces(pool.clone()).await;
    let nova = insert_user(&pool, "nova@example.com", "62900000009").await;
    let invited = api.invite(owner_b, "nova@example.com", "broker").await;
    let id = invited.body["data"]["id"].as_str().unwrap().to_string();
    let (token, opened) = api.open_last_invitation(None).await;
    let owner = api.session_cookie(owner_b).await;
    let recipient = format!("{}; {}", opened.cookies, api.session_cookie(nova).await);
    let events = api.outbox().await;

    let workspace = json!({ "name": "Conta", "document_type": "cpf", "document": "39053344705" });
    for (method, path, cookies, body) in [
        (
            Method::POST,
            "/workspaces".to_string(),
            &recipient,
            workspace,
        ),
        (
            Method::PATCH,
            format!("/members/{broker_b_member}"),
            &owner,
            json!({ "role": "admin" }),
        ),
        (
            Method::DELETE,
            format!("/members/{broker_b_member}"),
            &owner,
            Value::Null,
        ),
        (
            Method::POST,
            "/invitations".into(),
            &owner,
            json!({ "email": "outra@example.com", "role": "broker" }),
        ),
        (
            Method::POST,
            format!("/invitations/{id}/resend"),
            &owner,
            Value::Null,
        ),
        (
            Method::DELETE,
            format!("/invitations/{id}"),
            &owner,
            Value::Null,
        ),
        (
            Method::POST,
            "/opened-invitation".into(),
            &owner,
            json!({ "token": token }),
        ),
        (
            Method::DELETE,
            "/opened-invitation".into(),
            &recipient,
            Value::Null,
        ),
        (
            Method::POST,
            "/opened-invitation/accept".into(),
            &recipient,
            Value::Null,
        ),
    ] {
        for site in ["cross-site", "same-site"] {
            let reply = api
                .send(method.clone(), &path, cookies, site, body.clone())
                .await;
            assert_eq!(reply.error(), (403, "forbidden", None), "{method} {path}");
            assert!(reply.cookie.is_none());
        }
    }
    assert_eq!(api.outbox().await, events);
    assert_eq!(api.email_gateway.sent().len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn joining_or_creating_an_account_becomes_active_alone_only_for_who_had_none(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_a,
        owner_b,
        ..
    } = two_workspaces(pool.clone()).await;
    let nova = insert_user(&pool, "nova@example.com", "62900000009").await;
    let session = api.session_cookie(nova).await;
    let send = |method, path: &'static str, cookies: String, body| {
        let api = api.clone();
        async move { api.send(method, path, &cookies, "same-origin", body).await }
    };
    let active = || async {
        let me = send(Method::GET, "/me", session.clone(), Value::Null).await;
        me.body["data"]["workspace"]["role"].clone()
    };
    let join = |owner, role: &'static str| {
        let (api, session) = (api.clone(), session.clone());
        async move {
            api.invite(owner, "nova@example.com", role).await;
            let (token, _) = api.open_last_invitation(None).await;
            let cookies = format!("{session}; __Host-invitation={token}");
            let accept = "/opened-invitation/accept";
            api.send(Method::POST, accept, &cookies, "same-origin", Value::Null)
                .await
                .status
        }
    };

    assert_eq!(join(owner_a, "assistant").await, StatusCode::OK);
    assert_eq!(active().await, "assistant");
    sqlx::query("UPDATE auth.members SET deleted_at = now() WHERE user_id = $1")
        .bind(nova)
        .execute(&pool)
        .await
        .unwrap();
    let body = json!({ "name": "Conta Nova", "document_type": "cpf", "document": "39053344705" });
    let create = || send(Method::POST, "/workspaces", session.clone(), body.clone());
    let created = create().await;
    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(active().await, "owner");
    for (owner, role) in [(owner_b, "broker"), (owner_a, "admin")] {
        assert_eq!(join(owner, role).await, StatusCode::OK);
        assert_eq!(active().await, "owner");
    }
    assert_eq!(create().await.body, created.body);
    let me = send(Method::GET, "/me", session.clone(), Value::Null).await;
    assert_eq!(me.body["data"]["workspaces"].as_array().unwrap().len(), 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_member_never_joins_the_same_account_twice(pool: PgPool) {
    let TwoWorkspaces {
        api,
        owner_a,
        owner_b,
        ..
    } = two_workspaces(pool.clone()).await;
    let nova = insert_user(&pool, "nova@example.com", "62900000009").await;
    api.invite(owner_b, "nova@example.com", "broker").await;
    let (token, _) = api.open_last_invitation(None).await;
    let cookie = format!("__Host-invitation={token}");
    let workspace_of = async |owner: Uuid| -> Uuid {
        sqlx::query_scalar("SELECT workspace_id FROM auth.members WHERE user_id = $1")
            .bind(owner)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    for owner in [owner_a, owner_b] {
        insert_member(&pool, workspace_of(owner).await, nova, Role::Broker).await;
    }

    let path = "/opened-invitation/accept";
    let again = api
        .call(Method::POST, path, Some(nova), Some(&cookie), Value::Null)
        .await;

    assert_eq!(again.error(), (409, "conflict", None));
}
