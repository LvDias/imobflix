//! The captor of a broker's own property is told what who manages the agency changes in it.

use super::agency_property_people::{Team, refused};
use super::deal_properties::read;
use super::*;
use shared_kernel::PROPERTY_CAPTOR_TOLD;

const NOTICES: &str = "/api/owner-notices?per_page=100";

#[sqlx::test(migrations = false)]
async fn the_captor_reads_which_property_and_which_parts_and_never_a_value(pool: PgPool) {
    let team = Team::new(&pool).await;
    let own = team.property("captor", team.caio_id, &[]).await;
    let of_agency = team.property("agency", team.caio_id, &[]).await;
    let customer = team.customer(&team.of_caio, "Rui Inventado").await;
    let change = async |session: &str, method: &str, uri: String, mut body: Value| {
        let read = read(&team.router, session, &uri).await;
        body["version"] = read["data"]["version"].clone();
        let path = match method {
            "PUT" => format!("{uri}/status"),
            _ => uri,
        };
        let (status, answer) = team.call(session, method, &path, body).await;
        assert_eq!(status, 200, "{path} {answer}");
    };
    let sale = "UPDATE properties.properties SET purpose = 'sale' WHERE workspace_id = $1";
    let sale = sqlx::query(sale).bind(team.agency);
    sale.execute(&pool).await.unwrap();
    let edit = json!({ "sale_price_cents": 98_765_400, "private_notes": "Segredo Inventado" });
    let of = |id: Uuid| format!("/api/properties/{id}");
    change(&team.of_ana, "PATCH", of(own), edit.clone()).await;
    let reserved = json!({ "status": "reserved" });
    change(&team.of_ana, "PUT", of(own), reserved).await;
    change(&team.of_ana, "PATCH", of(of_agency), edit).await;
    let notes = json!({ "private_notes": "Do próprio Caio" });
    change(&team.of_caio, "PATCH", of(own), notes).await;
    let city = json!({ "city": "Anápolis" });
    change(
        &team.of_ana,
        "PATCH",
        format!("/api/contacts/{customer}"),
        city,
    )
    .await;
    dispatch_all(&pool).await;

    let listed = read(&team.router, &team.of_caio, NOTICES).await;
    assert_eq!(listed["meta"]["total"], 3);
    let mut notices = listed["data"].as_array().unwrap().clone();
    notices.sort_by_key(|notice| notice["kind"].to_string());
    let kinds: Vec<&Value> = notices.iter().map(|notice| &notice["kind"]).collect();
    let expected = [
        "contact_edited",
        "property_edited",
        "property_status_changed",
    ];
    assert_eq!(kinds, expected);
    assert_eq!(notices[0]["about"]["contact_id"], json!(customer));
    assert_eq!(notices[0]["property"], Value::Null);
    let code = read(&team.router, &team.of_caio, &of(own)).await["data"]["code"].clone();
    for (notice, sections) in [
        (&notices[1], json!(["data", "price"])),
        (&notices[2], json!([])),
    ] {
        assert_eq!(notice["about"], Value::Null);
        let about = json!({ "property_id": own, "code": code, "title": "Casa Inventada",
            "is_property_removed": false, "sections": sections });
        assert_eq!(notice["property"], about);
    }
    for session in [&team.of_ana, &team.of_bia] {
        assert_eq!(
            read(&team.router, session, NOTICES).await["data"],
            json!([])
        );
    }

    // Nothing that is kept has a value or the title.
    let kept: String = sqlx::query_scalar(
        "SELECT concat((SELECT string_agg(o.payload::text, ' ') FROM kernel.outbox o \
         WHERE event_type = 'property.captor_told'), (SELECT string_agg(n::text, ' ') \
         FROM customers.owner_notices n WHERE property_id IS NOT NULL))",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(kept.contains(&own.to_string()));
    for hidden in ["98765400", "Segredo", "Casa Inventada", "reserved"] {
        assert!(!kept.contains(hidden), "{kept}");
    }

    // Who no longer sees it whole reads only that there was a notice.
    let given = "UPDATE properties.properties SET captor_member_id = $1 WHERE id = $2";
    let given = sqlx::query(given).bind(team.bia_id).bind(own);
    given.execute(&pool).await.unwrap();
    let listed = read(&team.router, &team.of_caio, NOTICES).await;
    assert_eq!(listed["meta"]["total"], 3);
    let mut hidden = listed["data"].as_array().unwrap().clone();
    hidden.retain(|notice| notice["kind"] != "contact_edited");
    assert_eq!(hidden.len(), 2);
    for notice in hidden {
        assert_eq!(notice["kind"], "property_edited");
        assert_eq!(notice["property"], Value::Null);
        assert!(!notice.to_string().contains(&own.to_string()), "{notice}");
        assert!(!notice.to_string().contains("price"), "{notice}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_customer_and_a_property_are_one_email_of_the_day(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
    let auth = auth_context(app.clone(), emails.clone(), whatsapp);
    let context = customers_context(&app, &auth);
    let team = Team::new(&pool).await;
    let (customer, property) = (Uuid::now_v7(), Uuid::now_v7());
    let notices = "INSERT INTO customers.owner_notices (id, workspace_id, member_id, contact_id, \
                   property_id, kind, occurred_at, actor_member_id) \
                   VALUES ($1, $2, $3, $1, NULL, 'contact_edited', now(), $5), \
                   ($4, $2, $3, NULL, $4, 'property_edited', now(), $5)";
    let notices = sqlx::query(notices)
        .bind(customer)
        .bind(team.agency)
        .bind(team.caio_id)
        .bind(property)
        .bind(team.bia_id);
    notices.execute(&pool).await.unwrap();
    let before = emails.sent().len();
    let mailer = EmailOwnerNoticeMailer {
        pool: app.clone(),
        email_gateway: emails.clone(),
        web_url: "https://imobflix.example".into(),
        has_properties: true,
    };
    let worker = customers::owner_notice_emails(&context, Arc::new(mailer));
    let midnight = shared_kernel::clock::next_business_day_start(shared_kernel::clock::now());
    for hours in [9, 11] {
        let now = midnight + Duration::from_secs(hours * 3600);
        worker.handle(now).await.unwrap();
    }
    let sent = emails.sent().split_off(before);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].subject, "Avisos sobre clientes e imóveis");
    let sentence =
        "há avisos novos sobre clientes que você trouxe, imóveis seus ou pedidos sobre eles.";
    assert!(sent[0].text.contains(sentence), "{}", sent[0].text);
}

#[sqlx::test(migrations = false)]
async fn what_joins_a_notice_already_sent_goes_in_the_email_of_the_next_day(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
    let auth = auth_context(app.clone(), emails.clone(), whatsapp);
    let context = customers_context(&app, &auth);
    let team = Team::new(&pool).await;
    let mailer = EmailOwnerNoticeMailer {
        pool: app.clone(),
        email_gateway: emails.clone(),
        web_url: "https://imobflix.example".into(),
        has_properties: true,
    };
    let worker = customers::owner_notice_emails(&context, Arc::new(mailer));
    let consumer = customers::CaptorToldConsumer::new(app.clone());
    let midnight = shared_kernel::clock::next_business_day_start(shared_kernel::clock::now());
    let property = Uuid::now_v7();
    let tell = async |section: &str, hour: u64| {
        let payload = json!({ "property_id": property, "captor_member_id": team.caio_id,
            "actor_member_id": team.bia_id, "kind": "property_edited", "sections": [section] });
        let mut event = OutboxEvent::new(team.agency, PROPERTY_CAPTOR_TOLD, payload);
        event.occurred_at = midnight + Duration::from_secs(hour * 3600);
        consumer.handle(&event).await.unwrap();
    };
    let before = emails.sent().len();
    let sent_by = async |hour: u64| {
        let now = midnight + Duration::from_secs(hour * 3600);
        worker.handle(now).await.unwrap();
        emails.sent().len() - before
    };

    tell("photos", 8).await;
    assert_eq!(sent_by(9).await, 1);
    tell("price", 18).await;
    let notices = "SELECT count(*) FROM customers.owner_notices WHERE property_id IS NOT NULL";
    let notices: i64 = sqlx::query_scalar(notices).fetch_one(&pool).await.unwrap();
    assert_eq!(notices, 1);
    assert_eq!(sent_by(19).await, 1, "one a day");
    assert_eq!(sent_by(33).await, 2);
    assert_eq!(sent_by(57).await, 2, "nothing new");
}

#[sqlx::test(migrations = false)]
async fn an_individual_account_tells_nobody_of_its_properties(pool: PgPool) {
    let team = Team::new(&pool).await;
    let dani = Person::insert(
        &pool,
        "dani@example.com",
        "+5562900000004",
        "52998224725",
        "owner",
    )
    .await;
    let session = dani.sign_in(&team.router).await;
    let refusal = team.call(&session, "GET", NOTICES, Value::Null).await;
    refused(&refusal, 403, "forbidden");
}
