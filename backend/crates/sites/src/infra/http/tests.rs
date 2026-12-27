mod contract;
mod look;
mod panel;
mod public;
mod template;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use serde_json::{Value, json};
use shared_kernel::{Actor, ClientIp, InMemoryStorage};
use sqlx::PgPool;
use tower::ServiceExt;
use utoipa::OpenApi;
use uuid::Uuid;

use super::{ApiDoc, ImageRooms, routes};
use crate::application::door::{SiteAccounts, SiteSwitches};
use crate::application::fakes::{World, encryption, open_site, owner, switches};
use crate::application::repositories::fakes::{InMemorySiteRepository, InMemoryTemplateRepository};
use crate::context::{SitePorts, SitesContext};

pub struct Answer {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub bytes: Vec<u8>,
}

impl Answer {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap()
    }

    pub fn data(&self) -> Value {
        assert!(self.status.is_success(), "{} {}", self.status, self.json());
        self.json()["data"].clone()
    }

    /// The status, the code and the field.
    pub fn error(&self) -> (u16, String, Option<String>) {
        let error = &self.json()["error"];
        let text = |name: &str| error[name].as_str().map(String::from);
        (self.status.as_u16(), text("code").unwrap(), text("field"))
    }

    pub fn message(&self) -> String {
        self.json()["error"]["message"].as_str().unwrap().into()
    }
}

/// Ana and Bia have an open site each, and the switches let the two in.
pub struct Scene {
    pub ana: Uuid,
    pub bia: Uuid,
    pub world: Arc<World>,
    pub sites: Arc<InMemorySiteRepository>,
    pub templates: Arc<InMemoryTemplateRepository>,
    pub storage: Arc<InMemoryStorage>,
    pub rooms: ImageRooms,
    pub router: Router,
}

pub fn context(world: &Arc<World>, storage: Arc<InMemoryStorage>, pool: PgPool) -> SitesContext {
    let ports = SitePorts {
        brokers: world.clone(),
        listings: world.clone(),
        forms: world.clone(),
    };
    SitesContext {
        public_pool: pool.clone(),
        pool,
        encryption: encryption(),
        storage,
        switches: SiteSwitches::default(),
        of_panel: ports.clone(),
        of_public: ports,
        desk: world.clone(),
        portraits: world.clone(),
    }
}

impl Scene {
    pub fn new() -> Self {
        Self::with(|_| {})
    }

    pub fn with(change: impl FnOnce(&mut SiteSwitches)) -> Self {
        let [ana, bia] = [Uuid::now_v7(), Uuid::now_v7()];
        let mut open = switches(&[ana, bia]);
        change(&mut open);
        let world = World::with(&[ana, bia]);
        let sites = Arc::new(InMemorySiteRepository::default());
        for (account, name) in [(ana, "ana-exemplo"), (bia, "bia-exemplo")] {
            sites.put(open_site(account, name));
            world.put_form(account, true);
        }
        let templates = Arc::new(InMemoryTemplateRepository::default());
        let storage = Arc::new(InMemoryStorage::default());
        let never = PgPool::connect_lazy("postgres://nobody@127.0.0.1:1/none").unwrap();
        let context = SitesContext {
            switches: open,
            ..context(&world, storage.clone(), never)
        };
        let rooms = ImageRooms::default();
        Self {
            router: routes(
                &context,
                sites.clone(),
                sites.clone(),
                templates.clone(),
                &rooms,
            ),
            rooms,
            ana,
            bia,
            world,
            sites,
            templates,
            storage,
        }
    }

    pub async fn read(&self, path: &str) -> Answer {
        call(&self.router, None, "GET", path, Body::empty()).await
    }

    pub async fn send(&self, path: &str, body: Value) -> Answer {
        let body = Body::from(body.to_string());
        call(&self.router, None, "POST", path, body).await
    }

    pub async fn as_ana(&self, method: &str, path: &str, body: Value) -> Answer {
        self.signed_in(&owner(self.ana), method, path, body).await
    }

    pub async fn signed_in(&self, actor: &Actor, method: &str, path: &str, body: Value) -> Answer {
        let body = Body::from(body.to_string());
        call(&self.router, Some(actor), method, path, body).await
    }
}

pub async fn call(
    router: &Router,
    actor: Option<&Actor>,
    method: &str,
    path: &str,
    body: Body,
) -> Answer {
    let request = Request::builder().method(method).uri(path);
    let request = request.header(header::CONTENT_TYPE, "application/json");
    let mut request = request.body(body).unwrap();
    let client = ClientIp::Address([192, 0, 2, 1].into());
    request.extensions_mut().insert(client);
    if let Some(actor) = actor {
        request.extensions_mut().insert(actor.clone());
    }
    let response = router.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
    Answer {
        status: parts.status,
        headers: parts.headers,
        bytes: bytes.into(),
    }
}

/// Every route of the contract, with something that has the shape of each parameter.
pub fn every_route() -> Vec<(String, String)> {
    let doc = serde_json::to_value(ApiDoc::openapi()).unwrap();
    let mut routes = Vec::new();
    for (path, operations) in doc["paths"].as_object().unwrap() {
        let key = Uuid::nil().to_string();
        let path = path
            .replace("{address}", "ana-exemplo")
            .replace("{code}", "IM-0042")
            .replace("{width}", "320")
            .replace("{public_key}", &key)
            .replace("{portrait_key}", &key)
            .replace("{property_id}", &key)
            .replace("{id}", &key);
        assert!(!path.contains('{'), "{path}");
        for method in operations.as_object().unwrap().keys() {
            routes.push((method.to_uppercase(), path.clone()));
        }
    }
    routes
}

#[tokio::test]
async fn an_account_without_a_site_gets_the_same_404_from_every_route() {
    let off = Scene::with(|switches| switches.is_enabled = false);
    let out_of_the_list = Scene::with(|switches| switches.accounts = SiteAccounts::default());
    let unknown = json!({ "error": {
        "code": "not_found", "message": "Registro não encontrado.", "field": null
    } });
    let mut visited = 0;
    for (method, path) in every_route() {
        for scene in [&off, &out_of_the_list] {
            for body in [json!({}), json!("nada")] {
                let answer = scene.as_ana(&method, &path, body).await;
                if path.ends_with("/resolution") {
                    let nothing =
                        json!({ "outcome": "not_found", "path": null, "is_indexed": false });
                    assert_eq!(answer.data(), nothing);
                    continue;
                }
                assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method} {path}");
                assert_eq!(answer.json(), unknown, "{method} {path}");
            }
        }
        visited += 1;
    }
    assert_eq!(visited, 33);
    for scene in [off, out_of_the_list] {
        assert!(scene.world.leads.lock().unwrap().is_empty());
        assert!(scene.world.desk_calls.lock().unwrap().is_empty());
        assert!(scene.sites.take_events().is_empty());
        assert!(scene.templates.all().is_empty());
    }
}

/// The routes with the tables of the database, and not the ones of the memory.
#[sqlx::test(migrations = false)]
async fn a_site_goes_on_the_air_and_leaves_it(pool: PgPool) {
    shared_kernel::migrate(&pool).await.unwrap();
    crate::migrate(&pool).await.unwrap();
    let ana = Uuid::now_v7();
    let world = World::with(&[ana]);
    let context = SitesContext {
        switches: switches(&[ana]),
        ..context(&world, Arc::default(), pool)
    };
    let router = super::router(&context);
    let actor = owner(ana);
    let panel = async |path: &str, body: Value| {
        let body = Body::from(body.to_string());
        call(&router, Some(&actor), "PUT", path, body).await
    };
    let public = async || {
        let path = "/public/sites/ana-exemplo";
        call(&router, None, "GET", path, Body::empty()).await.status
    };

    let address = json!({ "version": 0, "address": "ana-exemplo" });
    assert_eq!(panel("/site/address", address).await.data()["version"], 1);
    let form = json!({
        "version": 0, "is_active": true, "consent_text": "Autorizo.", "policy_url": null
    });
    panel("/site/form", form).await.data();
    assert_eq!(public().await, StatusCode::NOT_FOUND);
    let on = panel("/site/state", json!({ "version": 1, "is_on": true })).await;
    assert_eq!(
        (&on.data()["state"], public().await),
        (&json!("on"), StatusCode::OK)
    );
    let portrait = panel("/site/portrait", json!({ "version": 2, "is_used": true })).await;
    assert_eq!(portrait.data()["portrait"]["images"][0]["width"], 160);
    let off = panel("/site/state", json!({ "version": 3, "is_on": false })).await;
    assert_eq!(
        (&off.data()["state"], public().await),
        (&json!("off"), StatusCode::NOT_FOUND)
    );
}
