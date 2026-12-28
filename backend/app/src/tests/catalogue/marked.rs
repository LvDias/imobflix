use std::sync::Mutex;

use super::super::own_data::download;
use super::super::plain_logs::logs_of;
use super::super::property_owners::{contact, set_owners};
use super::super::*;
use super::scene::{LIST, Scene, raw};

/// In a text, and in an amount.
const MARKS: [&str; 2] = ["xmarcax", "731973197"];

/// Whoever adds a column to these tables marks it below or writes here that it has no mark: an id, a date, a word of a
/// list, a number too small to be told from another one, what the catalogue shows, or bytes that are encrypted.
const WITHOUT_A_MARK: [(&str, &str); 5] = [
    (
        "properties.properties",
        "accepts_exchange accepts_financing action_id anonymized_at available_from bathrooms bedrooms belongs_to \
         built_in captor_member_id category city code_number condominium_fee_cents created_at deleted_at district floor \
         floors furnished guarantees id leaving_since parking_spaces photos_version private_area private_bathroom \
         property_tax_cents property_tax_period purpose registered_by_member_id registry_number registry_number_hash \
         removed_by_member_id rooms sale_price_cents state status suites title_is_manual total_area transferred_at \
         updated_at version workspace_id",
    ),
    (
        "properties.authorizations",
        "action_id anonymized_signers content_type created_at ended_on ends_on exclusive_until fee_percentage id \
         is_exclusive property_id purpose registered_by_member_id sent_at size_bytes starts_on version workspace_id",
    ),
    (
        "properties.photos",
        "action_id attempts batch_id batch_place content_type created_at development_id file_id floor_plan_id id \
         logo_ended logo_started logo_version next_attempt_at position property_id sent_by_member_id sha256 size_bytes status updated_at version_heights \
         version_widths versions_bytes workspace_id",
    ),
    (
        "properties.documents",
        "content_type created_at id kind property_id sent_by_member_id size_bytes workspace_id",
    ),
    (
        "customers.contacts",
        "anonymized_at assignee_member_id birth_date contact_type created_at deleted_at document_type first_contact_on \
         id legal_basis marital_status merged_into_id owner_member_id ownership ownership_reviewed_as_repeated \
         ownership_reviewed_at profiles rg source transferred_at updated_at version workspace_id",
    ),
];

const MARK: &str = "\
    UPDATE properties.properties SET title = 'XmarcaX', condominium_name = 'XmarcaX', zip_code = 'XmarcaX', \
        street = 'XmarcaX', street_number = 'XmarcaX', complement = 'XmarcaX', block = 'XmarcaX', unit = 'XmarcaX', \
        reference_points = '{XmarcaX}', description = 'XmarcaX', private_notes = 'XmarcaX', \
        purpose = 'sale_and_rent', rent_cents = 731973197; \
    UPDATE properties.authorizations SET given_to = 'XmarcaX', file_name = 'XmarcaX', storage_key = 'XmarcaX', \
        fee_cents = 731973197; \
    UPDATE properties.photos SET caption = 'XmarcaX'; \
    INSERT INTO properties.documents (id, workspace_id, property_id, kind, file_name, storage_key, content_type, \
        size_bytes, sent_by_member_id, created_at) SELECT gen_random_uuid(), workspace_id, id, 'other', 'XmarcaX', \
        'XmarcaX', 'application/pdf', 10, gen_random_uuid(), now() FROM properties.properties; \
    UPDATE customers.contacts SET name = 'XmarcaX', whatsapp = 'XmarcaX', email = 'XmarcaX', document_type = 'cpf', \
        document = 'XmarcaX', rg_issuer = 'XmarcaX', profession = 'XmarcaX', zip_code = 'XmarcaX', \
        street = 'XmarcaX', street_number = 'XmarcaX', complement = 'XmarcaX', district = 'XmarcaX', \
        city = 'XmarcaX', state = 'XmarcaX', notes = 'XmarcaX', external_reference = 'XmarcaX'";

fn assert_unmarked(what: &str, text: &str) {
    let text = text.to_lowercase();
    for mark in MARKS {
        if let Some(at) = text.find(mark) {
            let before = &text.as_bytes()[at.saturating_sub(200)..at];
            panic!("{what}: ...{}{mark}", String::from_utf8_lossy(before));
        }
    }
}

/// Criterion 46, before, during and after a release.
#[sqlx::test(migrations = false)]
async fn nothing_marked_reaches_the_other_account_but_the_address_that_was_released(pool: PgPool) {
    let mut scene = Scene::new(&pool).await;
    let [ana, bruno] = scene.ana_and_bruno().await;
    let property_id = scene.property(&ana, json!({})).await;
    let router = scene.router();
    let owner = json!({ "name": "Rui Inventado", "whatsapp": "62900000008" });
    let owner = contact(&router, &ana.session, owner).await;
    let id = property_id.to_string();
    let version = scene.version(&ana, property_id).await;
    let set = set_owners(&router, &ana.session, &id, (version, &[&owner])).await;
    assert_eq!(set.0, 200, "{}", set.1);
    scene.run(MARK).await;
    for (table, expected) in WITHOUT_A_MARK {
        let sql = format!(
            "SELECT DISTINCT key FROM {table} line, jsonb_each_text(to_jsonb(line)) \
             WHERE coalesce(value, '') !~* '{}'",
            MARKS.join("|")
        );
        let found = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).fetch_all(&pool);
        let mut found: Vec<String> = found.await.unwrap();
        found.sort();
        assert_eq!(found.join(" "), expected, "{table}");
    }
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT id::text FROM properties.properties UNION SELECT id::text FROM properties.photos \
         UNION SELECT id::text FROM properties.authorizations UNION SELECT id::text FROM properties.documents \
         UNION SELECT id::text FROM customers.contacts \
         UNION SELECT unnest(ARRAY[id, user_id, workspace_id])::text FROM auth.members WHERE workspace_id = $1",
    )
    .bind(ana.person.workspace_id)
    .fetch_all(&pool)
    .await
    .unwrap();

    let heard = Mutex::new(String::new());
    let hear = async |method: &str, uri: &str, body: Value| {
        let (status, headers, bytes) = raw(&router, &bruno, (method, uri), &body).await;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let line = format!("{headers:?}\n{text}\n");
        heard.lock().unwrap().push_str(&line);
        (status, text)
    };
    let journey = async {
        let (status, saved) = scene.save(&ana, property_id, None).await;
        assert_eq!(status, 200, "{saved}");
        assert_eq!(saved["data"]["is_shown"], true, "{saved}");
        let offer_id: Uuid = saved["data"]["offer_id"].as_str().unwrap().parse().unwrap();
        let page = format!("/api/catalogue/offers/{offer_id}");
        let cover = scene.cover(&bruno, offer_id).await;
        let look = async || {
            // The number of copies of a day is of another test.
            scene.forget_the_limits().await;
            for uri in [
                LIST,
                "/api/catalogue/places",
                &page,
                &cover,
                "/api/catalogue/requests/sent",
                "/api/catalogue/requests/received",
                "/api/catalogue/notices",
                "/api/audit-records",
                "/api/me",
            ] {
                let (status, answer) = hear("GET", uri, json!({})).await;
                assert_eq!(status, 200, "{uri}: {answer}");
            }
            let copy = download(&router, &bruno.session).await.everything();
            heard.lock().unwrap().push_str(&copy);
        };
        look().await;
        // What is wrong, and what is of the other side.
        let asking = format!("{page}/requests");
        let wrong = json!({ "action_id": "wrong", "reason": "wrong" });
        for (method, uri, body) in [
            ("POST", asking.clone(), json!("wrong")),
            ("POST", asking.clone(), wrong),
            ("GET", "/api/catalogue/offers?state=GO".into(), Value::Null),
            (
                "GET",
                format!("/api/catalogue/desk/{property_id}"),
                Value::Null,
            ),
            ("GET", format!("/api/properties/{property_id}"), Value::Null),
        ] {
            let (status, answer) = hear(method, &uri, body).await;
            assert!((400..500).contains(&status), "{uri}: {answer}");
        }
        let body = json!({ "action_id": Uuid::now_v7(), "reason": "customer" });
        let (status, asked) = hear("POST", &asking, body).await;
        assert_eq!(status, 201, "{asked}");
        let asked: Value = serde_json::from_str(&asked).unwrap();
        let request = asked["data"]["id"].as_str().unwrap();
        let address = format!("/api/catalogue/requests/{request}/address");
        assert_eq!(hear("POST", &address, json!({})).await.0, 404);

        let (status, released) = scene.release(&ana, &asked["data"]).await;
        assert_eq!(status, 200, "{released}");
        look().await;
        // The address was already read when its day is not stored.
        let broken =
            "ALTER TABLE catalogue.address_openings ADD CONSTRAINT broken CHECK (false) NOT VALID";
        scene.run(broken).await;
        assert_eq!(hear("POST", &address, json!({})).await.0, 500);
        let mended = "ALTER TABLE catalogue.address_openings DROP CONSTRAINT broken";
        scene.run(mended).await;
        let opened = scene.open(&bruno, request).await;
        look().await;

        let uri = format!("/api/catalogue/requests/{request}/end");
        let body = json!({ "version": released["data"]["version"] });
        let (status, answer) = call(&router, &ana.session, "POST", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
        assert_eq!(hear("POST", &address, json!({})).await.0, 404);
        look().await;
        dispatch_all(&scene.app).await;
        opened
    };
    let ((status, opened), logs) = logs_of(journey).await;

    // The columns of criterion 25, and only in this answer.
    assert_eq!(status, 200, "{opened}");
    let mut marked = Vec::new();
    for (name, value) in opened["data"].as_object().unwrap() {
        if value == "XmarcaX" {
            marked.push(name.as_str());
        } else {
            assert_unmarked(name, &value.to_string());
        }
    }
    marked.sort_unstable();
    let address = "block complement condominium_name street street_number unit zip_code";
    assert_eq!(marked.join(" "), address);

    let heard = heard.into_inner().unwrap();
    assert_unmarked("the answers", &heard);
    for id in &ids {
        assert!(!heard.contains(id.as_str()), "an id of the captor: {id}");
    }
    assert!(logs.contains("request failed"), "{logs}");
    assert_unmarked("the log", &logs);
    let kept: Vec<String> = sqlx::query_scalar(
        "SELECT to_jsonb(event)::text FROM kernel.outbox event \
         UNION ALL SELECT to_jsonb(record)::text FROM audit.records record",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(kept.len() > 5, "{kept:?}");
    assert_unmarked("the events and the audit", &kept.join("\n"));
    scene.app.close().await;
}
