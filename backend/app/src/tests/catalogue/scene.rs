//! The accounts of section 9 of `docs/product/catalogue.md`, with everything that is really behind the catalogue, in the
//! role of the API. No routine and no consumer runs by itself.

use ::catalogue::{CatalogueContext, CatalogueSwitches, Creci};
use shared_kernel::Storage;

use super::super::properties::body as property_body;
use super::super::*;
use crate::catalogue_ports;
use crate::property_members::properties_context;

pub const STREET: &str = "Rua Marcada do Endereço";

pub struct Account {
    pub person: Person,
    pub session: String,
    pub creci: &'static str,
}

pub struct Scene {
    /// The owner of the tables.
    pub pool: PgPool,
    pub app: PgPool,
    pub switches: CatalogueSwitches,
    storage: Arc<InMemoryStorage>,
}

pub struct Offered {
    pub property_id: Uuid,
    pub offer_id: Uuid,
}

impl Scene {
    pub async fn new(pool: &PgPool) -> Self {
        Self {
            pool: pool.clone(),
            app: app_role_pool(pool).await,
            switches: CatalogueSwitches {
                is_enabled: true,
                ..CatalogueSwitches::default()
            },
            storage: Arc::default(),
        }
    }

    fn parts(&self) -> (AuthContext, CustomersContext, CatalogueContext) {
        let auth = AuthContext::new(
            self.app.clone(),
            auth_config(),
            Arc::new(InMemoryEmailGateway::default()),
            Arc::new(InMemoryWhatsAppGateway::default()),
            self.storage.clone(),
        );
        let mut customers = customers_context(&self.app, &auth);
        customers.storage = self.storage.clone();
        let properties = properties_context(self.app.clone(), &auth, &customers, roomy());
        let catalogue = catalogue_ports::context(&auth, &properties, self.switches.clone());
        (auth, customers, catalogue)
    }

    pub fn context(&self) -> CatalogueContext {
        self.parts().2
    }

    /// With the switches of now, as after a start of the API.
    pub fn router(&self) -> Router {
        let (auth, customers, catalogue) = self.parts();
        showing_the_active_account(http::router(
            self.app.clone(),
            auth,
            customers,
            http::Configured {
                catalogue: Some(catalogue),
                ..http::Configured::default()
            },
            roomy(),
            UploadLimits::default(),
            BodyLimits::default(),
        ))
    }

    /// In the list, with a whole profile.
    pub async fn listed(
        &mut self,
        person: Person,
        name: &str,
        (in_the_list, in_the_profile): (&'static str, &str),
        creci_type: &str,
    ) -> Account {
        sqlx::query(
            "INSERT INTO auth.broker_profiles (user_id, full_name, professional_name, document_type, document, \
             photo_workspace_id, photo_key, identification_version, creci_number, creci_state, creci_type, creci_status, \
             zip_code, street, street_number, district, city, state, cities, created_at, updated_at) \
             SELECT $1, 'Pessoa Inventada', $3, 'cpf', w.holder_document, $2, 'photo', 1, $4, 'GO', $5, 'active', \
             '74000000', 'Rua Inventada', '10', 'Centro', 'Goiânia', 'GO', '{Goiânia}', now(), now() \
             FROM auth.workspaces w WHERE w.id = $2",
        )
        .bind(person.user_id)
        .bind(person.workspace_id)
        .bind(name)
        .bind(in_the_profile)
        .bind(creci_type)
        .execute(&self.pool)
        .await
        .unwrap();
        let creci = Creci::new("GO", in_the_list).unwrap();
        self.switches.accounts.insert(person.workspace_id, creci);
        Account {
            session: person.sign_in(&self.router()).await,
            person,
            creci: in_the_list,
        }
    }

    pub async fn accept(&self, account: &Account) {
        let body = json!({ "version": 0, "partner_whatsapp": "62 90000-0001", "accepted_rules_version": 1 });
        let uri = "/api/catalogue/participation";
        let (status, saved) = call(&self.router(), &account.session, "PUT", uri, body).await;
        assert_eq!(status, 200, "{saved}");
        assert_eq!(saved["data"]["is_open"], true, "{saved}");
    }

    /// Ana Exemplo, who captures, and Bruno Inventado, both inside.
    pub async fn ana_and_bruno(&mut self) -> [Account; 2] {
        let pool = self.pool.clone();
        let ana = Person::ana(&pool).await;
        let ana = self
            .listed(ana, "Ana Exemplo", ("10001", "10.001"), "individual")
            .await;
        let bruno = Person::bia(&pool, "owner").await;
        let bruno = self
            .listed(bruno, "Bruno Inventado", ("20002", "020002"), "individual")
            .await;
        for account in [&ana, &bruno] {
            self.accept(account).await;
        }
        [ana, bruno]
    }

    /// For sale, with a ready photo and a signed authorization.
    pub async fn property(&self, owner: &Account, change: Value) -> Uuid {
        let mut body = property_body();
        let own = json!({ "street": STREET, "number": "77" });
        for change in [own, change] {
            let change = change.as_object().unwrap().clone();
            body.as_object_mut().unwrap().extend(change);
        }
        let router = self.router();
        let made = call(&router, &owner.session, "POST", "/api/properties", body).await;
        assert_eq!(made.0, 201, "{}", made.1);
        let id: Uuid = made.1["data"]["id"].as_str().unwrap().parse().unwrap();
        let photo = Uuid::now_v7();
        for sql in [
            "INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, \
             batch_id, batch_place, position, status, content_type, sha256, size_bytes, versions_bytes, version_widths, \
             version_heights, attempts, next_attempt_at, created_at, updated_at) \
             VALUES ($3, $1, $2, $3, $3, $3, $3, 1, 1, 'ready', 'image/jpeg', sha256('x'), 10, 10, '{320}', '{240}', \
             1, now(), now(), now())",
            "INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, \
             is_exclusive, starts_on, file_name, storage_key, content_type, size_bytes, sent_at, \
             registered_by_member_id, created_at) VALUES ($3, $1, $2, $3, 'sale', 'Ana', false, '2026-01-01', \
             'a.pdf', $3::text, 'application/pdf', 10, now(), $3, now())",
        ] {
            let insert = sqlx::query(sql)
                .bind(owner.person.workspace_id)
                .bind(id)
                .bind(photo);
            insert.execute(&self.pool).await.unwrap();
        }
        let key = format!("property-photos/{photo}/320.webp");
        let owner = owner.person.workspace_id;
        let put = self.storage.put(owner, &key, vec![7], "image/webp");
        put.await.unwrap();
        id
    }

    /// The answer of saving the offer with the photos of the property. `readers`: `None` for everybody.
    pub async fn save(
        &self,
        owner: &Account,
        property_id: Uuid,
        readers: Option<Value>,
    ) -> (u16, Value) {
        let uri = format!("/api/catalogue/desk/{property_id}");
        let router = self.router();
        let (status, draft) = get_as(&router, &owner.session, &uri).await;
        assert_eq!(status, 200, "{draft}");
        let draft = &draft["data"];
        let photos = draft["photos"].as_array().unwrap().iter();
        let photos = photos.map(|photo| json!({ "photo_id": photo["photo_id"], "caption": null }));
        let body = json!({ "version": draft["version"], "title": "Apartamento claro", "description": null,
            "photos": photos.collect::<Vec<_>>(), "is_checked": true, "is_on_site": false, "is_in_catalogue": true,
            "audience": if readers.is_some() { "chosen" } else { "everyone" },
            "readers": readers.unwrap_or_else(|| json!([])), "confirms_partners": true });
        call(&router, &owner.session, "PUT", &uri, body).await
    }

    pub async fn offer(&self, owner: &Account, change: Value, readers: Option<Value>) -> Offered {
        let property_id = self.property(owner, change).await;
        let (status, saved) = self.save(owner, property_id, readers).await;
        assert_eq!(status, 200, "{saved}");
        assert_eq!(saved["data"]["is_shown"], true, "{saved}");
        let offer_id = saved["data"]["offer_id"].as_str().unwrap().parse().unwrap();
        Offered {
            property_id,
            offer_id,
        }
    }

    pub async fn ask(&self, asker: &Account, offer_id: Uuid) -> (u16, Value) {
        let uri = format!("/api/catalogue/offers/{offer_id}/requests");
        let body = json!({ "action_id": Uuid::now_v7(), "reason": "customer" });
        call(&self.router(), &asker.session, "POST", &uri, body).await
    }

    pub async fn release(&self, captor: &Account, request: &Value) -> (u16, Value) {
        let uri = format!(
            "/api/catalogue/requests/{}/release",
            request["id"].as_str().unwrap()
        );
        let body = json!({ "version": request["version"], "days": 15, "owner_agreed_version": 1 });
        call(&self.router(), &captor.session, "POST", &uri, body).await
    }

    /// The id of a request that was asked and released.
    pub async fn released(&self, captor: &Account, asker: &Account, offer_id: Uuid) -> String {
        let (status, asked) = self.ask(asker, offer_id).await;
        assert_eq!(status, 201, "{asked}");
        let (status, released) = self.release(captor, &asked["data"]).await;
        assert_eq!(status, 200, "{released}");
        asked["data"]["id"].as_str().unwrap().into()
    }

    pub async fn open(&self, asker: &Account, request_id: &str) -> (u16, Value) {
        let uri = format!("/api/catalogue/requests/{request_id}/address");
        call(&self.router(), &asker.session, "POST", &uri, json!({})).await
    }

    pub async fn run(&self, sql: &str) {
        let done = sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()));
        let done = done.execute(&self.pool).await;
        done.unwrap_or_else(|error| panic!("{sql}: {error}"));
    }

    /// Status and cause of the end.
    pub async fn state_of(&self, request_id: &str) -> (String, Option<String>) {
        let id: Uuid = request_id.parse().unwrap();
        sqlx::query_as("SELECT status, end_cause FROM catalogue.address_requests WHERE id = $1")
            .bind(id)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

pub fn ended(status: &str, cause: &str) -> (String, Option<String>) {
    (status.into(), Some(cause.into()))
}

pub fn creci_of(number: &str) -> Value {
    json!({ "state": "GO", "number": number })
}
