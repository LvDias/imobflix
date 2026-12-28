use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use async_trait::async_trait;
use axum::body::Body;
use axum::http::Request;
use axum::{Extension, Router};
use serde_json::{Value, json};
use shared_kernel::{Actor, ClientIp, InMemoryStorage, UseCaseError, clock};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use time::Duration;
use tower::ServiceExt;
use uuid::Uuid;

use super::*;
use crate::application::ports::fakes::{
    FakePasswordCheck, InMemoryLimits, InMemoryMemberDirectory, InMemoryPropertyDirectory,
};
use crate::application::ports::{Member, RegisteredProperty, SiteLeadEmail, SiteLeadMailer};
use crate::application::usecases::broker_form::get::BrokerFormSettings;
use crate::application::usecases::broker_form::receive::ReceiveBrokerLeadRequest;
use crate::application::usecases::broker_form::save::SaveBrokerFormRequest;
use crate::application::usecases::broker_form::show::ShowBrokerFormRequest;
use crate::application::usecases::lead_form::receive::{ShownProperty, SiteInterest};
use crate::infra::database::TheseManagers;
use crate::infra::jobs::site_lead_emails;
use crate::test_support::{
    actor, encryption, insert_contact, insert_deal, member, no_properties, registered_property,
};

const WEB_URL: &str = "http://localhost:3000";
const PAGE: &str = "http://localhost:3000/corretor/ana-exemplo/contato";

struct Scene {
    pool: PgPool,
    context: CustomersContext,
    form: BrokerForm,
    routes: Router,
    owner: Actor,
    property: RegisteredProperty,
}

/// With the property at `held_version` when it is locked, after it was read.
async fn scene_with(pool: PgPool, held_version: i64) -> Scene {
    shared_kernel::migrate(&pool).await.unwrap();
    let workspace_id = Uuid::now_v7();
    let property = registered_property();
    let held = RegisteredProperty {
        version: held_version,
        ..property.clone()
    };
    let directory =
        |property| Arc::new(InMemoryPropertyDirectory::default().with(workspace_id, property));
    let owner = Member {
        is_owner: true,
        ..member("Ana Inventada", true)
    };
    let context = CustomersContext {
        property_directory: directory(property.clone()),
        property_lock: directory(held),
        managers: Arc::new(TheseManagers::default()),
        passwords: Arc::new(FakePasswordCheck),
        properties: no_properties(),
        site_form_limits: Default::default(),
        departures: Default::default(),
        referrals_enabled: false,
        visits_enabled: false,
        property_visits_enabled: false,
        property_match_enabled: false,
        proposals_enabled: false,
        rent_funnel_enabled: false,
        owner_notice_retention: None,
        pool: pool.clone(),
        encryption: encryption(),
        members: Arc::new(
            InMemoryMemberDirectory::known_as(Some("Ana Imóveis")).with(workspace_id, owner),
        ),
        limits: Arc::new(InMemoryLimits::default()),
        storage: Arc::new(InMemoryStorage::default()),
        deal_stopped_after_days: 7,
    };
    Scene {
        form: broker_form(&context, WEB_URL),
        routes: crate::infra::http::router(&context),
        owner: actor(workspace_id, &["workspace:write"]),
        property,
        pool,
        context,
    }
}

async fn scene(pool: PgPool) -> Scene {
    scene_with(pool, registered_property().version).await
}

fn settings(version: i64) -> SaveBrokerFormRequest {
    SaveBrokerFormRequest {
        version,
        is_active: true,
        consent_text: "Autorizo Ana a falar comigo.".into(),
        policy_url: None,
    }
}

impl Scene {
    async fn save(&self, request: SaveBrokerFormRequest) -> BrokerFormSettings {
        let saved = self.form.save.handle(&self.owner, request).await;
        saved.unwrap().data
    }

    fn lead(&self, whatsapp: &str, is_to_rent: Option<bool>) -> ReceiveBrokerLeadRequest {
        ReceiveBrokerLeadRequest {
            workspace_id: self.owner.workspace_id(),
            client: ClientIp::Address([192, 0, 2, 1].into()),
            submission_id: Uuid::now_v7(),
            name: "Visitante Inventado".into(),
            whatsapp: whatsapp.into(),
            email: None,
            message: Some("Quero visitar".into()),
            interest: is_to_rent.map(|is_to_rent| SiteInterest {
                code_number: 1,
                property: Some(ShownProperty {
                    id: self.property.id,
                    title: "Apartamento no Setor Bueno".into(),
                    is_to_rent,
                }),
            }),
            page_url: PAGE.into(),
            consent: true,
            consent_version: Some(1),
            trap: None,
        }
    }

    async fn send(&self, lead: ReceiveBrokerLeadRequest) {
        self.form.receive.handle(lead).await.unwrap();
    }

    async fn count(&self, table: &str) -> i64 {
        let sql = format!("SELECT count(*) FROM customers.{table} WHERE workspace_id = $1");
        sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(self.owner.workspace_id())
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// The property, the title and the value of the deal, and the interest of the lead, from the oldest lead.
    async fn deals(&self) -> Vec<(Option<Uuid>, Option<String>, Option<i64>, Option<String>)> {
        sqlx::query_as(
            "SELECT d.property_id, d.property_title, d.value_cents, l.property_of_interest \
             FROM customers.leads l JOIN customers.deals d ON d.id = l.deal_id \
             WHERE l.workspace_id = $1 ORDER BY l.id",
        )
        .bind(self.owner.workspace_id())
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn request(&self, method: &str, uri: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .header("origin", WEB_URL)
            .extension(ClientIp::Address([192, 0, 2, 1].into()))
            .body(Body::from(body.to_string()))
            .unwrap();
        let routes = self.routes.clone().layer(Extension(self.owner.clone()));
        let response = routes.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX);
        (
            status,
            serde_json::from_slice(&bytes.await.unwrap()).unwrap(),
        )
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_broker_saves_one_form_and_the_visitor_reads_it_only_while_it_is_on(pool: PgPool) {
    let scene = scene(pool).await;
    let workspace_id = scene.owner.workspace_id();
    let shown = async |workspace_id| {
        let request = ShowBrokerFormRequest { workspace_id };
        scene.form.show.handle(request).await.unwrap().data
    };
    let read = scene.form.get.handle(&scene.owner).await.unwrap().data;
    assert_eq!(read, BrokerFormSettings::default());
    assert_eq!(shown(workspace_id).await, None);

    let first = scene.save(settings(0)).await;
    assert_eq!((first.version, first.consent_version), (1, Some(1)));
    let visible = shown(workspace_id).await.unwrap();
    assert_eq!(visible.consent_text, "Autorizo Ana a falar comigo.");
    assert!(visible.notice.is_some() && visible.policy_name.is_none());
    assert_eq!(shown(Uuid::now_v7()).await, None);

    let with_policy = SaveBrokerFormRequest {
        policy_url: Some("https://exemplo.com.br/privacidade".into()),
        ..settings(1)
    };
    let second = scene.save(with_policy).await;
    assert_eq!((second.version, second.consent_version), (2, Some(2)));
    let visible = shown(workspace_id).await.unwrap();
    assert_eq!(visible.policy_name.as_deref(), Some("Ana Imóveis"));

    for version in [0, 1, 3] {
        let stale = scene
            .form
            .save
            .handle(&scene.owner, settings(version))
            .await;
        assert!(matches!(stale, Err(UseCaseError::Conflict(_))), "{version}");
    }
    let emptied = SaveBrokerFormRequest {
        consent_text: " ".into(),
        ..settings(2)
    };
    let refused = scene.form.save.handle(&scene.owner, emptied).await;
    assert_eq!(refused.err().unwrap().status().as_u16(), 422);
    let off = SaveBrokerFormRequest {
        is_active: false,
        policy_url: second.policy_url.clone(),
        ..settings(2)
    };
    assert_eq!(scene.save(off).await.consent_version, Some(2));
    assert_eq!(shown(workspace_id).await, None);
    let refused = scene
        .form
        .receive
        .handle(scene.lead("62900000001", None))
        .await;
    assert!(matches!(refused, Err(UseCaseError::NotFound("lead_form"))));
    assert_eq!(scene.count("lead_forms").await, 1);

    let broker = actor(workspace_id, &["customer:write"]);
    let read = scene.form.get.handle(&broker).await;
    assert!(matches!(read, Err(UseCaseError::Forbidden)));
    let saved = scene.form.save.handle(&broker, settings(3)).await;
    assert!(matches!(saved, Err(UseCaseError::Forbidden)));
}

/// The time of the answer never tells an address that nobody has from a site that is closed.
#[sqlx::test(migrations = "./migrations")]
async fn the_visitor_costs_the_same_queries_with_the_form_on_off_or_missing(pool: PgPool) {
    let queries = Arc::new(AtomicUsize::new(0));
    let counted = queries.clone();
    let one_connection = PgPoolOptions::new()
        .max_connections(1)
        .before_acquire(move |_, _| {
            counted.fetch_add(1, Ordering::Relaxed);
            Box::pin(async { Ok(true) })
        })
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    let scene = scene(one_connection).await;
    let workspace_id = scene.owner.workspace_id();
    let cost = async |workspace_id| {
        let before = queries.load(Ordering::Relaxed);
        let request = ShowBrokerFormRequest { workspace_id };
        let shown = scene.form.show.handle(request).await.unwrap().data;
        (shown.is_some(), queries.load(Ordering::Relaxed) - before)
    };

    assert_eq!(cost(Uuid::nil()).await, (false, 1));
    assert_eq!(cost(workspace_id).await, (false, 1));
    scene.save(settings(0)).await;
    assert_eq!(cost(workspace_id).await, (true, 1));
    let off = SaveBrokerFormRequest {
        is_active: false,
        ..settings(1)
    };
    scene.save(off).await;
    assert_eq!(cost(workspace_id).await, (false, 1));
}

#[sqlx::test(migrations = "./migrations")]
async fn two_first_saves_at_once_make_one_form(pool: PgPool) {
    let scene = scene(pool).await;
    let save = || scene.form.save.handle(&scene.owner, settings(0));
    let (one, other) = tokio::join!(save(), save());
    let saved = [one.is_ok(), other.is_ok()];
    assert_eq!(saved.iter().filter(|saved| **saved).count(), 1);
    let refused = one.err().or(other.err()).unwrap();
    assert_eq!(refused.status().as_u16(), 409);
    assert_eq!(scene.count("lead_forms").await, 1);
    assert_eq!(scene.count("lead_form_consents").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_routes_of_the_forms_of_other_sites_do_not_know_it(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    let (id, key): (Uuid, Uuid) = sqlx::query_as("SELECT id, public_key FROM customers.lead_forms")
        .fetch_one(&scene.pool)
        .await
        .unwrap();

    let (status, listed) = scene.request("GET", "/lead-forms", json!({})).await;
    assert_eq!((status, &listed["data"]), (200, &json!([])));
    assert_eq!(listed["meta"]["total"], 0);
    let off = json!({ "version": 1, "is_active": false });
    let changed = scene
        .request("PATCH", &format!("/lead-forms/{id}"), off)
        .await;
    assert_eq!(changed.0, 404);
    let version = json!({ "version": 1 });
    let rekeyed = scene
        .request("PUT", &format!("/lead-forms/{id}/key"), version)
        .await;
    assert_eq!(rekeyed.0, 404);
    let sent = json!({ "submission_id": Uuid::now_v7(), "consent": true });
    let received = scene
        .request("POST", &format!("/public/lead-forms/{key}/leads"), sent)
        .await;
    assert_eq!(received.0, 404);

    let others = json!({
        "name": "Contato",
        "intent": "buy",
        "sites": ["https://www.exemplo.com.br"],
        "consent_text": "Autorizo.",
    });
    for _ in 0..2 {
        let created = scene.request("POST", "/lead-forms", others.clone()).await;
        assert_eq!(created.0, 201);
    }
    let (_, listed) = scene.request("GET", "/lead-forms", json!({})).await;
    assert_eq!(listed["meta"]["total"], 2);
    let mine = scene.form.get.handle(&scene.owner).await.unwrap().data;
    assert_eq!(mine.version, 1);
}

/// Every number of both forms, with the notice that it showed.
#[sqlx::test(migrations = "./migrations")]
async fn each_form_has_its_own_notice_and_every_number_keeps_the_one_it_showed(pool: PgPool) {
    const WITH_CAMPAIGN: &str = "Com o envio, também ficam guardados o endereço desta página e a campanha que trouxe você até ela.";
    const WITHOUT_IT: &str = "Com o envio, também ficam guardados o endereço desta página e, se for de um imóvel, qual é ele.";
    let scene = scene(pool).await;
    let numbers = async |is_broker_site: bool| -> Vec<(i32, String, Option<String>)> {
        sqlx::query_as(
            "SELECT c.version, c.text, c.notice FROM customers.lead_form_consents c \
             JOIN customers.lead_forms f ON f.id = c.form_id WHERE f.is_broker_site = $1 ORDER BY c.version",
        )
        .bind(is_broker_site)
        .fetch_all(&scene.pool)
        .await
        .unwrap()
    };
    let number = |version, text: &str, notice: &str| (version, text.into(), Some(notice.into()));
    let first_text = "Autorizo Ana a falar comigo.";

    let saved = scene.save(settings(0)).await;
    assert_eq!(saved.notice.as_deref(), Some(WITHOUT_IT));
    let another_text = SaveBrokerFormRequest {
        consent_text: "Outro texto.".into(),
        ..settings(1)
    };
    let saved = scene.save(another_text).await;
    assert_eq!(saved.consent_version, Some(2));
    assert_eq!(saved.notice.as_deref(), Some(WITHOUT_IT));
    let request = ShowBrokerFormRequest {
        workspace_id: scene.owner.workspace_id(),
    };
    let shown = scene.form.show.handle(request).await.unwrap().data.unwrap();
    assert_eq!(shown.notice.as_deref(), Some(WITHOUT_IT));

    let others = json!({
        "name": "Contato", "intent": "buy", "sites": ["https://www.exemplo.com.br"], "consent_text": first_text,
    });
    let (status, created) = scene.request("POST", "/lead-forms", others).await;
    assert_eq!(
        (status, &created["data"]["notice"]),
        (201, &json!(WITH_CAMPAIGN))
    );
    let uri = format!("/lead-forms/{}", created["data"]["id"].as_str().unwrap());
    let change = json!({ "version": 1, "consent_text": "Outro texto." });
    let (status, changed) = scene.request("PATCH", &uri, change).await;
    assert_eq!(
        (status, &changed["data"]["notice"]),
        (200, &json!(WITH_CAMPAIGN))
    );
    assert_eq!(changed["data"]["is_notice_current"], true);

    assert_eq!(
        numbers(true).await,
        [
            number(1, first_text, WITHOUT_IT),
            number(2, "Outro texto.", WITHOUT_IT)
        ]
    );
    assert_eq!(
        numbers(false).await,
        [
            number(1, first_text, WITH_CAMPAIGN),
            number(2, "Outro texto.", WITH_CAMPAIGN)
        ]
    );

    // A number that showed another notice stays as it was: the next save makes a new one.
    sqlx::query(
        "UPDATE customers.lead_form_consents c SET notice = $1 FROM customers.lead_forms f \
         WHERE f.id = c.form_id AND f.is_broker_site AND c.version = 2",
    )
    .bind(WITH_CAMPAIGN)
    .execute(&scene.pool)
    .await
    .unwrap();
    let same_text = SaveBrokerFormRequest {
        consent_text: "Outro texto.".into(),
        ..settings(2)
    };
    assert_eq!(scene.save(same_text).await.consent_version, Some(3));
    assert_eq!(
        numbers(true).await[1..],
        [
            number(2, "Outro texto.", WITH_CAMPAIGN),
            number(3, "Outro texto.", WITHOUT_IT)
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_to_buy_is_linked_and_one_to_rent_only_says_the_property(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    scene.send(scene.lead("62900000011", Some(false))).await;
    scene.send(scene.lead("62900000012", Some(true))).await;
    scene.send(scene.lead("62900000013", None)).await;

    let property = &scene.property;
    let text = |purpose: &str| Some(format!("IM-0001 · Apartamento no Setor Bueno ({purpose})"));
    assert_eq!(
        scene.deals().await,
        [
            (
                Some(property.id),
                Some(property.title.clone()),
                property.sale_price_cents,
                text("para comprar"),
            ),
            (None, None, None, text("para alugar")),
            (None, None, None, None),
        ]
    );
    let proofs: Vec<(Option<i32>, String, String)> = sqlx::query_as(
        "SELECT s.consent_version, s.page_url, f.name FROM customers.lead_submissions s \
         JOIN customers.lead_forms f ON f.id = s.form_id",
    )
    .fetch_all(&scene.pool)
    .await
    .unwrap();
    assert_eq!(
        proofs,
        vec![(Some(1), PAGE.into(), "Site do corretor".into()); 3]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn who_has_an_open_deal_joins_it_and_its_link_and_value_stay(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    let known = insert_contact(&scene.pool, scene.owner.workspace_id(), "Bia Inventada").await;
    let deal = insert_deal(&scene.pool, &[&known]).await;
    scene
        .send(scene.lead(known.data().whatsapp.as_e164(), Some(false)))
        .await;

    assert_eq!(scene.count("deals").await, 1);
    let data = deal.data();
    let joined = scene.deals().await.remove(0);
    assert_eq!(
        (joined.0, joined.1, joined.2),
        (
            data.property.id,
            data.property.title.clone(),
            data.value_cents
        )
    );
    let interest = "IM-0001 · Apartamento no Setor Bueno (para comprar)";
    assert_eq!(joined.3.as_deref(), Some(interest));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_property_that_changed_since_it_was_read_never_loses_the_person(pool: PgPool) {
    let scene = scene_with(pool, registered_property().version + 1).await;
    scene.save(settings(0)).await;
    scene.send(scene.lead("62900000011", Some(false))).await;
    let deals = scene.deals().await;
    assert_eq!((deals.len(), deals[0].0, deals[0].2), (1, None, None));
    assert!(deals[0].3.is_some());
    let written = [
        scene.count("contacts").await,
        scene.count("deals").await,
        scene.count("lead_submissions").await,
    ];
    assert_eq!(written, [1, 1, 1]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_page_of_another_place_is_refused(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    for page_url in [
        "https://www.exemplo.com.br/",
        "http://localhost:30001/corretor/ana",
    ] {
        let lead = ReceiveBrokerLeadRequest {
            page_url: page_url.into(),
            ..scene.lead("62900000011", None)
        };
        let refused = scene.form.receive.handle(lead).await.unwrap_err();
        assert_eq!(refused.body().error.field.as_deref(), Some("page_url"));
    }
    assert_eq!(scene.count("site_lead_notices").await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn nothing_enters_a_suspended_account(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    let suspended = InMemoryMemberDirectory::suspended(scene.owner.workspace_id());
    let context = CustomersContext {
        members: Arc::new(suspended),
        ..scene.context.clone()
    };
    let form = broker_form(&context, WEB_URL);
    let refused = form.receive.handle(scene.lead("62900000011", None)).await;
    assert!(matches!(refused, Err(UseCaseError::NotFound("lead_form"))));
    assert_eq!(scene.count("contacts").await, 0);
    assert_eq!(scene.count("site_lead_notices").await, 0);
}

#[derive(Default)]
struct Mailer {
    sent: Mutex<Vec<SiteLeadEmail>>,
    answer: Mutex<Option<UseCaseError>>,
}

#[async_trait]
impl SiteLeadMailer for Mailer {
    async fn send(&self, email: &SiteLeadEmail) -> Result<(), UseCaseError> {
        self.sent.lock().unwrap().push(*email);
        self.answer.lock().unwrap().take().map_or(Ok(()), Err)
    }
}

impl Mailer {
    fn refuse(&self, error: UseCaseError) {
        *self.answer.lock().unwrap() = Some(error);
    }

    fn sent(&self) -> usize {
        self.sent.lock().unwrap().len()
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn one_email_at_most_every_fifteen_minutes_and_the_leads_between_go_together(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    let mailer = Arc::new(Mailer::default());
    let emails = site_lead_emails(scene.pool.clone(), mailer.clone());
    let start = clock::now() + Duration::seconds(1);
    let minute = |minutes| start + Duration::minutes(minutes);
    emails.handle(minute(0)).await.unwrap();
    assert_eq!(mailer.sent(), 0);

    scene.send(scene.lead("62900000011", None)).await;
    emails.handle(minute(0)).await.unwrap();
    assert_eq!(mailer.sent(), 1);
    assert_eq!(
        mailer.sent.lock().unwrap()[0].workspace_id,
        scene.owner.workspace_id()
    );
    emails.handle(minute(60)).await.unwrap();
    assert_eq!(mailer.sent(), 1, "nothing new");

    // Its transaction has a time before the attempt at minute 0, and is stored after it.
    scene.send(scene.lead("62900000012", None)).await;
    scene.send(scene.lead("62900000013", None)).await;
    emails.handle(minute(14)).await.unwrap();
    assert_eq!(mailer.sent(), 1, "still quiet");
    emails.handle(minute(15)).await.unwrap();
    assert_eq!(mailer.sent(), 2);
    emails.handle(minute(60)).await.unwrap();
    assert_eq!(mailer.sent(), 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_email_that_fails_goes_again_and_one_without_a_reader_does_not(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    let mailer = Arc::new(Mailer::default());
    let emails = site_lead_emails(scene.pool.clone(), mailer.clone());
    let start = clock::now() + Duration::seconds(1);
    let minute = |minutes| start + Duration::minutes(minutes);
    scene.send(scene.lead("62900000011", None)).await;

    mailer.refuse(UseCaseError::Internal("no answer".into()));
    emails.handle(minute(0)).await.unwrap();
    emails.handle(minute(1)).await.unwrap();
    assert_eq!(mailer.sent(), 1);
    emails.handle(minute(15)).await.unwrap();
    assert_eq!(mailer.sent(), 2);
    let sent = mailer.sent.lock().unwrap().clone();
    assert_eq!(sent[0], sent[1], "the same e-mail");
    emails.handle(minute(60)).await.unwrap();
    assert_eq!(mailer.sent(), 2);

    scene.send(scene.lead("62900000012", None)).await;
    mailer.refuse(UseCaseError::NotFound("site"));
    emails.handle(minute(90)).await.unwrap();
    emails.handle(minute(120)).await.unwrap();
    assert_eq!(mailer.sent(), 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_lead_that_arrives_while_the_email_goes_out_waits_for_the_next_one(pool: PgPool) {
    struct Slow(PgPool, Uuid);
    #[async_trait]
    impl SiteLeadMailer for Slow {
        async fn send(&self, email: &SiteLeadEmail) -> Result<(), UseCaseError> {
            let mut conn = self.0.acquire().await?;
            // The worst case: its transaction has the time of the one that is being told.
            crate::infra::database::mark_site_lead(&mut conn, self.1, email.waiting_since).await
        }
    }
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    scene.send(scene.lead("62900000011", None)).await;
    let start = clock::now() + Duration::seconds(1);
    let slow = Slow(scene.pool.clone(), scene.owner.workspace_id());
    let emails = site_lead_emails(scene.pool.clone(), Arc::new(slow));
    emails.handle(start).await.unwrap();

    let mailer = Arc::new(Mailer::default());
    let emails = site_lead_emails(scene.pool.clone(), mailer.clone());
    emails.handle(start + Duration::minutes(15)).await.unwrap();
    assert_eq!(mailer.sent(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_apis_send_one_email(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    scene.send(scene.lead("62900000011", None)).await;
    let mailer = Arc::new(Mailer::default());
    let emails = site_lead_emails(scene.pool.clone(), mailer.clone());
    let now = clock::now() + Duration::seconds(1);
    let (one, other) = tokio::join!(emails.handle(now), emails.handle(now));
    one.unwrap();
    other.unwrap();
    assert_eq!(mailer.sent(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_a_lead_that_was_stored_is_told(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    let waiting = async || -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM customers.site_lead_notices WHERE waiting_since IS NOT NULL",
        )
        .fetch_one(&scene.pool)
        .await
        .unwrap()
    };
    let trapped = ReceiveBrokerLeadRequest {
        trap: Some("x".into()),
        ..scene.lead("62900000011", None)
    };
    scene.send(trapped).await;
    assert_eq!(waiting().await, 0);

    let submission_id = Uuid::now_v7();
    let first = || ReceiveBrokerLeadRequest {
        submission_id,
        ..scene.lead("62900000011", None)
    };
    scene.send(first()).await;
    assert_eq!(waiting().await, 1);
    sqlx::query("UPDATE customers.site_lead_notices SET waiting_since = NULL")
        .execute(&scene.pool)
        .await
        .unwrap();
    scene.send(first()).await;
    assert_eq!(waiting().await, 0);
    assert_eq!(scene.count("leads").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_limits_hold_here_too_and_the_one_of_the_whatsapp_is_silent(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    for index in 0..5 {
        let whatsapp = format!("6290000001{index}");
        scene.send(scene.lead(&whatsapp, None)).await;
    }
    let sixth = scene.lead("62900000019", None);
    let refused = scene.form.receive.handle(sixth).await.unwrap_err();
    assert_eq!(refused.status().as_u16(), 429);
    assert_eq!(scene.count("lead_submissions").await, 5);

    for index in 0..5 {
        let same_person = ReceiveBrokerLeadRequest {
            client: ClientIp::Address([192, 0, 2, 10 + index].into()),
            ..scene.lead("62900000020", None)
        };
        scene.send(same_person).await;
    }
    assert_eq!(scene.count("lead_submissions").await, 5 + 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn who_was_removed_enters_as_a_new_person(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    let removed = insert_contact(&scene.pool, scene.owner.workspace_id(), "Bia Inventada").await;
    sqlx::query("UPDATE customers.contacts SET deleted_at = now()")
        .execute(&scene.pool)
        .await
        .unwrap();
    scene
        .send(scene.lead(removed.data().whatsapp.as_e164(), None))
        .await;
    assert_eq!(scene.count("contacts").await, 2);
    assert_eq!(scene.count("deals").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn without_the_acceptance_nothing_is_stored(pool: PgPool) {
    let scene = scene(pool).await;
    scene.save(settings(0)).await;
    let lead = ReceiveBrokerLeadRequest {
        consent: false,
        ..scene.lead("62900000011", None)
    };
    let refused = scene.form.receive.handle(lead).await.unwrap_err();
    assert_eq!(refused.body().error.field.as_deref(), Some("consent"));
    assert_eq!(scene.count("contacts").await, 0);
}
