mod cards;
mod properties;
mod requests;
mod start;

use customers::WaitingMailer;

use super::*;

/// The version of a preview counts only on its day. In the last seconds of one, the next is waited for, so that the
/// departure of the same test is never on another.
async fn preview(router: &Router, session: &str, query: &str) -> Value {
    let now = clock::now();
    let left = (clock::next_business_day_start(now) - now).unsigned_abs();
    if left < Duration::from_secs(30) {
        tokio::time::sleep(left).await;
    }
    let uri = format!("/api/departure-preview{query}");
    let (status, answer) = get_as(router, session, &uri).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    answer["data"].clone()
}

fn names(listed: &Value) -> Vec<&str> {
    let rows = listed.as_array().unwrap().iter();
    rows.map(|row| row["name"].as_str().unwrap()).collect()
}

#[sqlx::test(migrations = false)]
async fn the_preview_says_what_goes_waits_and_stays_and_changes_nothing(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let bia_id = member_of(&pool, &bia).await;
    for (days, accepted_on) in [(60, "2026-12-01"), (90, "2026-12-02")] {
        sqlx::query(
            "INSERT INTO auth.rule_acceptances (id, workspace_id, member_id, workspace_name, \
             text_version, hold_days, accepted_at) \
             VALUES ($1, $2, $3, 'Imobiliária Inventada', 1, $4, $5::timestamptz)",
        )
        .bind(Uuid::now_v7())
        .bind(workspace_id)
        .bind(bia_id)
        .bind(days)
        .bind(accepted_on)
        .execute(&pool)
        .await
        .unwrap();
    }
    let sale = async |contact: Uuid, title: &str| {
        let body = json!({ "contact_id": contact, "property_title": title });
        create(&router, &of_bia, "/api/deals", body).await
    };
    let goes = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    sale(goes, "Casa que vai").await;
    let held = register(&router, &of_bia, "Cliente retido", Some("me")).await;
    let held_sale = sale(held, "Casa retida").await;
    let other_sale = sale(held, "Outra casa").await;
    let proposal = json!({
        "deal_id": held_sale, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z", "text": "x",
    });
    create(&router, &of_bia, "/api/activities", proposal).await;
    let contested = sale(goes, "Casa contestável").await;
    let [new, documentation] = stages_of(&router, &of_ana).await;
    for (session, stage) in [(&of_bia, documentation), (&of_ana, new)] {
        let place = json!({ "stage_id": stage, "place": "first" });
        on_deal(&router, session, contested, "place", place).await;
    }
    let of_agency = register(&router, &of_ana, "Cliente da imobiliária", Some("agency")).await;
    let uri = format!("/api/contacts/{of_agency}");
    let give = with_version(&router, &of_ana, &uri, json!({ "assignee_id": bia_id })).await;
    let (status, answer) = call(&router, &of_ana, "PUT", &format!("{uri}/assignee"), give).await;
    assert_eq!(status, 200, "{answer}");
    let before = snapshot(&pool).await;

    let mine = preview(&router, &of_bia, "").await;
    let amount = |customers: u8, deals: u8| json!({ "customers": customers, "deals": deals });
    assert_eq!(mine["goes"], amount(1, 2));
    assert_eq!(mine["held"], amount(1, 1));
    assert_eq!(mine["stays"], amount(1, 0));
    assert_eq!(mine["hold_days"], 90);
    let until = clock::business_date(clock::now()) + time::Duration::days(90);
    assert_eq!(mine["held_until"], json!(until.to_string()));
    let [waiting, contestable] = [&mine["held_deals"], &mine["contestable_deals"]];
    assert_eq!(waiting.as_array().unwrap().len(), 1);
    assert_eq!(waiting[0]["id"], json!(held_sale));
    assert_eq!(waiting[0]["contact"]["name"], "Cliente retido");
    assert_eq!(waiting[0]["customer_is_mine"], true);
    assert_eq!(
        (&waiting[0]["is_seen"], &contestable[0]["is_seen"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(waiting[0]["reasons"][0]["reason"], "proposal");
    assert_eq!(waiting[0]["reasons"][0]["ended_on"], Value::Null);
    assert_eq!(
        mine["held_customers"],
        json!([{
            "id": held, "name": "Cliente retido", "other_deals_total": 1,
            "other_deals": [{ "id": other_sale, "property_title": "Outra casa" }],
        }])
    );
    assert_eq!(mine["held_customers_total"], 1);
    assert_eq!(mine["contestable_total"], 1);
    assert_eq!(contestable.as_array().unwrap().len(), 1);
    assert_eq!(contestable[0]["id"], json!(contested));
    assert_eq!(contestable[0]["reason"], "left_documentation");
    assert_eq!(
        (&mine["member"], &mine["ownership_reviews"]),
        (&Value::Null, &Value::Null)
    );

    let list = "/api/departure-preview/customers?group=";
    for (query, expected) in [
        ("goes", vec!["Cliente que vai"]),
        ("stays", vec!["Cliente da imobiliária"]),
        ("goes&text=QUE%20VAI", vec!["Cliente que vai"]),
        ("goes&text=retido", vec![]),
        ("goes&page=2&per_page=1", vec![]),
    ] {
        let (status, listed) = get_as(&router, &of_bia, &format!("{list}{query}")).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        assert_eq!(names(&listed["data"]), expected, "{query}");
    }

    let about_bia = format!("?member_id={bia_id}");
    let seen = preview(&router, &of_ana, &about_bia).await;
    assert_eq!(seen["member"]["id"], json!(bia_id));
    assert_eq!(seen["ownership_reviews"]["total"], 2);
    assert_eq!(seen["goes"], mine["goes"]);
    assert_eq!(
        preview(&router, &of_bia, "").await["version"],
        mine["version"]
    );
    assert_eq!(snapshot(&pool).await, before);

    let refused = [
        (&of_ana, String::new(), 403),
        (&of_caio, about_bia, 403),
        (&of_ana, format!("?member_id={}", Uuid::now_v7()), 404),
    ];
    for (session, query, expected) in refused {
        let (status, _) = get_as(&router, session, &format!("/api/departure-preview{query}")).await;
        assert_eq!(status, expected, "{query}");
    }

    let uri = format!("/api/contacts/{goes}");
    let change = with_version(&router, &of_ana, &uri, json!({ "profession": "Inventada" })).await;
    let (status, answer) = call(&router, &of_ana, "PATCH", &uri, change).await;
    assert_eq!(status, 200, "{answer}");
    assert_ne!(
        preview(&router, &of_bia, "").await["version"],
        mine["version"]
    );
}

#[sqlx::test(migrations = false)]
async fn one_customer_shows_the_names_of_what_goes_and_stays_and_never_a_value(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let body = json!({
        "name": "Cliente da Bia", "whatsapp": "62987654321", "ownership": "me", "rg": "1234567",
        "birth_date": "1980-01-10",
    });
    let contact = create(&router, &of_bia, "/api/contacts", body).await;
    let uri = format!("/api/contacts/{contact}");
    for change in [
        json!({ "rg": "7654321" }),
        json!({ "profession": "Inventada" }),
    ] {
        let change = with_version(&router, &of_ana, &uri, change).await;
        let (status, answer) = call(&router, &of_ana, "PATCH", &uri, change).await;
        assert_eq!(status, 200, "{answer}");
    }
    for (session, kind) in [
        (&of_bia, "cpf"),
        (&of_bia, "contract"),
        (&of_ana, "identity"),
    ] {
        let upload = format!("/api/contact-documents?kind={kind}&contact_id={contact}");
        let (status, answer) = attempt(&router, session, "POST", &upload, Value::Null).await;
        assert_eq!(status, 201, "{answer}");
    }

    let uri = format!("/api/departure-preview/customers/{contact}");
    let (status, detail) = get_as(&router, &of_bia, &uri).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let part = |item: &Value| {
        let name = item["field"].as_str().or(item["document"]["kind"].as_str());
        name.unwrap().to_owned()
    };
    let rows = |group: &str| detail["data"][group].as_array().unwrap().clone();
    let going: Vec<_> = rows("goes")
        .iter()
        .map(|item| {
            (
                part(item),
                item["changed_on"].is_string(),
                item["is_my_value"] == true,
            )
        })
        .collect();
    let expected = [
        ("name", false, true),
        ("whatsapp", false, true),
        ("rg", true, true),
        ("birth_date", false, true),
        ("cpf", false, true),
    ];
    assert_eq!(
        going,
        expected.map(|(name, changed, mine)| (name.to_owned(), changed, mine))
    );
    let staying: Vec<_> = rows("stays")
        .iter()
        .map(|item| (part(item), item["reason"].as_str().unwrap().to_owned()))
        .collect();
    let agency = "recorded_by_the_agency";
    let expected = [
        ("profession", agency),
        ("contract", "contract"),
        ("identity", agency),
    ];
    assert_eq!(
        staying,
        expected.map(|(name, reason)| (name.to_owned(), reason.to_owned()))
    );
    // Whole values: a few digits also turn up inside an id.
    for value in [
        "1234567",
        "7654321",
        "Inventada",
        "1980-01-10",
        "10/01/1980",
    ] {
        assert!(!detail.to_string().contains(value), "{value}: {detail}");
    }
    let (status, _) = get_as(&router, &of_ana, &uri).await;
    assert_eq!(status, 403);
}

/// The page promises a term only while the routine that erases by it runs.
#[sqlx::test(migrations = false)]
async fn the_term_of_the_copy_of_the_agency_is_told_only_when_it_is_on(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let plain = router(app.clone());
    let (_, [_, bia, _]) = agency(&pool).await;
    let session = bia.sign_in(&plain).await;
    let contact = register(&plain, &session, "Cliente que vai", Some("me")).await;
    for (packages, originals, days) in [
        (false, false, Value::Null),
        (true, false, Value::Null),
        (false, true, Value::Null),
        (true, true, json!(30)),
    ] {
        let auth = auth_context(app.clone(), Arc::default(), Arc::default());
        let context = CustomersContext {
            departures: customers::DepartureSwitches {
                packages,
                originals,
                waits: false,
            },
            ..customers_context(&app, &auth)
        };
        let router = http::router(
            app.clone(),
            auth,
            context,
            assistant_on(),
            roomy(),
            UploadLimits::default(),
            BodyLimits::default(),
        );
        let router = showing_the_active_account(router);
        for path in ["", &format!("/customers/{contact}")] {
            let shown = preview(&router, &session, path).await;
            assert_eq!(shown.get("agency_copy_days"), Some(&days), "{path} {shown}");
        }
        let shown = preview(&router, &session, "").await;
        assert_eq!(shown["is_delivery_paused"], !packages, "{shown}");
    }
}

/// The day tells who has no individual account, so nobody else reads it.
#[sqlx::test(migrations = false)]
async fn only_who_leaves_without_an_account_reads_until_when_the_documents_wait(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let plain = router(app.clone());
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&plain).await, bia.sign_in(&plain).await];
    let about_bia = format!("?member_id={}", member_of(&pool, &bia).await);
    let kept_until = async |waits: bool, session: &str, query: &str| {
        let auth = auth_context(app.clone(), Arc::default(), Arc::default());
        let context = CustomersContext {
            departures: customers::DepartureSwitches {
                packages: true,
                originals: true,
                waits,
            },
            ..customers_context(&app, &auth)
        };
        let router = http::router(
            app.clone(),
            auth,
            context,
            assistant_on(),
            roomy(),
            UploadLimits::default(),
            BodyLimits::default(),
        );
        let router = showing_the_active_account(router);
        preview(&router, session, query).await["documents_kept_until"].clone()
    };
    assert_eq!(
        kept_until(true, &of_bia, "").await,
        Value::Null,
        "nobody goes"
    );
    register(&plain, &of_bia, "Cliente que vai", Some("me")).await;
    assert_eq!(kept_until(false, &of_bia, "").await, Value::Null);
    let shown = kept_until(true, &of_bia, "").await;
    let last_day = clock::business_date(clock::now()) + time::Duration::days(90);
    assert_eq!(shown, json!(last_day.to_string()));
    assert_eq!(kept_until(true, &of_ana, &about_bia).await, Value::Null);

    let own_id = Uuid::now_v7();
    for sql in [
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         SELECT $1, 'Conta Inventada', 'individual', 'cpf', '11144477735', now(), now() WHERE $2::uuid IS NOT NULL",
        "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'owner', 'individual', now(), now())",
    ] {
        let run = sqlx::query(sql).bind(own_id).bind(bia.user_id);
        run.execute(&pool).await.unwrap();
    }
    assert_eq!(kept_until(true, &of_bia, "").await, Value::Null);
}

#[sqlx::test(migrations = false)]
async fn a_deal_the_broker_cannot_open_is_neither_counted_nor_listed(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let sale = async |contact: Uuid| {
        let body = json!({ "contact_id": contact, "property_title": "Casa" });
        create(&router, &of_bia, "/api/deals", body).await
    };
    let goes = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let held = register(&router, &of_bia, "Cliente retido", Some("me")).await;
    let proposed = sale(held).await;
    let proposal = json!({
        "deal_id": proposed, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z",
        "text": "x",
    });
    create(&router, &of_bia, "/api/activities", proposal).await;
    let mut given = Vec::new();
    for contact in [goes, held] {
        let deal = sale(contact).await;
        let uri = format!("/api/deals/{deal}");
        let body = json!({ "assignee_ids": [caio_id] });
        let body = with_version(&router, &of_ana, &uri, body).await;
        let (status, answer) = call(&router, &of_ana, "PATCH", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
        given.push(deal);
    }

    let mine = preview(&router, &of_bia, "").await;
    assert_eq!(mine["goes"], json!({ "customers": 1, "deals": 0 }));
    assert_eq!(
        (&mine["held_customers"], &mine["held_customers_total"]),
        (&json!([]), &json!(0))
    );
    for deal in &given {
        assert!(!mine.to_string().contains(&deal.to_string()));
    }
    let uri = "/api/departure-preview/customers?group=goes";
    let (_, listed) = get_as(&router, &of_bia, uri).await;
    assert_eq!(listed["data"][0]["deals"], 0);

    let seen = preview(&router, &of_ana, &format!("?member_id={bia_id}")).await;
    assert_eq!(seen["goes"], json!({ "customers": 1, "deals": 1 }));
    let uri = format!("/api/deals/{proposed}");
    let body = json!({ "assignee_ids": [caio_id] });
    let body = with_version(&router, &of_ana, &uri, body).await;
    let (status, answer) = call(&router, &of_ana, "PATCH", &uri, body).await;
    assert_eq!(status, 200, "{answer}");
    let hidden = &preview(&router, &of_bia, "").await["held_deals"][0];
    assert_eq!(
        (&hidden["is_seen"], &hidden["property_title"]),
        (&json!(false), &Value::Null)
    );
    let customer = &seen["held_customers"][0];
    assert_eq!(customer["other_deals_total"], 1);
    assert_eq!(customer["other_deals"][0]["id"], json!(given[1]));
}

/// 101 held customers with another deal each, which the agency took out of Documentação. The first
/// has 21 others, and the customer who goes has 21 closed deals.
const MANY: &str = "INSERT INTO customers.contacts (id, workspace_id, version, contact_type, name, whatsapp, profiles, \
     first_contact_on, legal_basis, ownership, owner_member_id, assignee_member_id, created_at, updated_at) \
     SELECT gen_random_uuid(), c.workspace_id, 1, 'person', 'Retido ' || n, '+5562911111111', '{}', \
     current_date, 'pre_contract', 'broker', $bia, $bia, now(), now() \
     FROM customers.contacts c, generate_series(1, 101) n WHERE c.id = $goes; \
     INSERT INTO customers.deals (id, workspace_id, version, stage_id, position, property_title, \
     external_reference, closing_id, closed_on, created_at, updated_at) \
     SELECT gen_random_uuid(), s.workspace_id, 1, s.id, 1000000 + row_number() OVER (), w.title, w.contact_id::text, \
     CASE WHEN s.kind = 'closed' THEN gen_random_uuid() END, CASE WHEN s.kind = 'closed' THEN current_date END, now(), now() \
     FROM (SELECT id AS contact_id, 'Retida' AS title, 'new' AS kind FROM customers.contacts WHERE name LIKE 'Retido %' \
     UNION ALL SELECT id, 'Outra', 'new' FROM customers.contacts WHERE name LIKE 'Retido %' \
     UNION ALL SELECT id, 'Outra', 'new' FROM customers.contacts, generate_series(1, 20) WHERE name = 'Retido 1' \
     UNION ALL SELECT $goes, 'Fechada', 'closed' FROM generate_series(1, 21)) w \
     JOIN customers.contacts c ON c.id = w.contact_id \
     JOIN customers.stages s ON s.workspace_id = c.workspace_id AND s.kind = w.kind AND s.deleted_at IS NULL; \
     INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
     SELECT workspace_id, id, external_reference::uuid, 'buyer', 0 FROM customers.deals; \
     INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) \
     SELECT workspace_id, id, $bia_user, 0 FROM customers.deals; \
     INSERT INTO customers.hold_facts (id, workspace_id, deal_id, member_id, reason, recorded_at, ended_at, ended_by_member_id) \
     SELECT gen_random_uuid(), workspace_id, id, $bia, CASE property_title WHEN 'Retida' THEN 'proposal' ELSE 'documentation' END, \
     now(), CASE property_title WHEN 'Outra' THEN now() END, CASE property_title WHEN 'Outra' THEN $ana END \
     FROM customers.deals WHERE property_title <> 'Fechada';";

#[sqlx::test(migrations = false)]
async fn every_list_of_the_preview_stops_and_says_the_total(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    stages_of(&router, &of_bia).await;
    let goes = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let [ana_id, bia_id] = [member_of(&pool, &ana).await, member_of(&pool, &bia).await];
    let many = MANY
        .replace("$goes", &format!("'{goes}'::uuid"))
        .replace("$ana", &format!("'{ana_id}'::uuid"))
        .replace("$bia_user", &format!("'{}'::uuid", bia.user_id))
        .replace("$bia", &format!("'{bia_id}'::uuid"));
    sqlx::raw_sql(sqlx::AssertSqlSafe(many))
        .execute(&pool)
        .await
        .unwrap();

    let mine = preview(&router, &of_bia, "").await;
    let shown = |list: &str| mine[list].as_array().unwrap().len();
    assert_eq!(mine["held"], json!({ "customers": 101, "deals": 101 }));
    assert_eq!(mine["goes"], json!({ "customers": 1, "deals": 0 }));
    assert_eq!(shown("held_deals"), 100);
    assert_eq!(
        (shown("held_customers"), &mine["held_customers_total"]),
        (100, &json!(101))
    );
    assert_eq!(
        (shown("contestable_deals"), &mine["contestable_total"]),
        (100, &json!(121))
    );
    let first = &mine["held_customers"][0];
    assert_eq!(first["name"], "Retido 1");
    assert_eq!(first["other_deals"].as_array().unwrap().len(), 20);
    assert_eq!(first["other_deals_total"], 21);

    let uri = "/api/departure-preview/customers?group=goes";
    let (_, listed) = get_as(&router, &of_bia, uri).await;
    let customer = &listed["data"][0];
    assert_eq!(customer["closed_deals"].as_array().unwrap().len(), 20);
    assert_eq!(customer["closed_deals_total"], 21);
}

#[sqlx::test(migrations = false)]
async fn a_membership_that_ended_writes_nothing_and_receives_nothing(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let of_bia = bia.sign_in(&router).await;
    let bia_id = member_of(&pool, &bia).await;
    let brought = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let agencys = register(&router, &of_ana, "Cliente da imobiliária", Some("agency")).await;
    let offered = register(&router, &of_ana, "Cliente oferecido", Some("agency")).await;
    let offered_uri = format!("/api/contacts/{offered}");
    let give = json!({ "assignee_id": bia_id });
    let give = with_version(&router, &of_ana, &offered_uri, give).await;
    let uri = format!("{offered_uri}/assignee");
    let (status, answer) = call(&router, &of_ana, "PUT", &uri, give).await;
    assert_eq!(status, 200, "{answer}");
    let ask = format!("{offered_uri}/ownership-requests");
    let request = create(&router, &of_bia, &ask, json!({ "reason": "Fui eu" })).await;
    let sale = json!({ "contact_id": agencys, "property_title": "Casa" });
    let sale = create(&router, &of_ana, "/api/deals", sale).await;

    // The row of the departure alone: the membership in auth is still active.
    sqlx::query(
        "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
         VALUES ($1, $2, $3, $4, $3, now())",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(bia_id)
    .bind(bia.user_id)
    .execute(&pool)
    .await
    .unwrap();
    let before = snapshot(&pool).await;

    let brought_uri = format!("/api/contacts/{brought}");
    let agencys_uri = format!("/api/contacts/{agencys}");
    let sale_uri = format!("/api/deals/{sale}");
    let own = with_version(&router, &of_bia, &brought_uri, json!({ "profession": "x" })).await;
    let to_bia = json!({ "assignee_id": bia_id });
    let to_bia = with_version(&router, &of_ana, &agencys_uri, to_bia).await;
    let sell = json!({ "assignee_ids": [bia_id] });
    let sell = with_version(&router, &of_ana, &sale_uri, sell).await;
    let accept = with_version(&router, &of_ana, &offered_uri, json!({})).await;
    let task = json!({
        "action": "x", "due_on": "2027-01-10", "assignee_id": bia_id, "contact_id": offered,
    });
    let new = json!({ "name": "Novo", "whatsapp": "62999990000", "ownership": "me" });
    let tries = [
        (&of_bia, "PATCH", brought_uri, own, 403),
        (
            &of_bia,
            "POST",
            "/api/deals".into(),
            json!({ "contact_id": brought }),
            403,
        ),
        (&of_bia, "POST", "/api/contacts".into(), new, 403),
        (
            &of_ana,
            "PUT",
            format!("{agencys_uri}/assignee"),
            to_bia,
            409,
        ),
        (&of_ana, "PATCH", sale_uri, sell, 409),
        (&of_ana, "POST", "/api/follow-ups".into(), task, 409),
        (
            &of_ana,
            "POST",
            format!("/api/ownership-requests/{request}/accept"),
            accept,
            409,
        ),
    ];
    for (session, method, uri, body, expected) in tries {
        let (status, answer) = call(&router, session, method, &uri, body).await;
        assert_eq!(status, expected, "{method} {uri} {answer}");
    }
    assert_eq!(snapshot(&pool).await, before);
    let of_caio = caio.sign_in(&router).await;
    register(&router, &of_caio, "Cliente do Caio", Some("me")).await;
}

#[sqlx::test(migrations = false)]
async fn a_contact_the_agency_changes_keeps_the_last_value_of_who_brought_it(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let body = json!({
        "name": "Primeiro Nome", "whatsapp": "62987654321", "ownership": "me",
        "email": "primeiro@exemplo.com",
    });
    let contact = create(&router, &of_bia, "/api/contacts", body).await;
    let uri = format!("/api/contacts/{contact}");
    let patch = async |session: &str, change: Value| {
        let change = with_version(&router, session, &uri, change).await;
        let (status, answer) = call(&router, session, "PATCH", &uri, change).await;
        assert_eq!(status, 200, "{answer}");
    };
    let kept = async || {
        let export = format!("{uri}/exports");
        let (status, answer) = call(&router, &of_ana, "POST", &export, json!({})).await;
        assert_eq!(status, 200, "{answer}");
        let rows = answer["data"]["kept_values"].as_array().unwrap().iter();
        rows.map(|row| (row["block"].clone(), row["value"].clone()))
            .collect::<Vec<_>>()
    };

    patch(&of_ana, json!({ "name": "Trocado", "email": null })).await;
    patch(
        &of_ana,
        json!({ "name": "Trocado de novo", "email": "outro@exemplo.com" }),
    )
    .await;
    let email = (json!("email"), json!("primeiro@exemplo.com"));
    assert_eq!(
        kept().await,
        [email.clone(), (json!("name"), json!("Primeiro Nome"))]
    );
    patch(&of_bia, json!({ "name": "Corrigido" })).await;
    assert_eq!(kept().await, std::slice::from_ref(&email));
    patch(&of_ana, json!({ "name": "Terceira troca" })).await;
    assert_eq!(kept().await, [email, (json!("name"), json!("Corrigido"))]);
}

async fn leave(
    pool: &PgPool,
    workspace_id: Uuid,
    author: &Person,
    member_id: Uuid,
    version: &str,
) -> Result<(), UseCaseError> {
    let departure = start_leaving(pool, workspace_id, author, member_id, version).await?;
    departure.commit().await?;
    Ok(())
}

/// With everything written and the locks still held.
async fn start_leaving(
    pool: &PgPool,
    workspace_id: Uuid,
    author: &Person,
    member_id: Uuid,
    version: &str,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, UseCaseError> {
    let sees_all: bool =
        sqlx::query_scalar("SELECT role <> 'broker' FROM auth.members WHERE user_id = $1")
            .bind(author.user_id)
            .fetch_one(pool)
            .await
            .unwrap();
    let mut permissions = vec!["customer:read".to_owned()];
    permissions.extend(sees_all.then(|| "customer:read_all".to_owned()));
    let author_id = member_of(pool, author).await;
    let actor =
        Actor::new(author.user_id, workspace_id, permissions, Channel::Web).in_agency(author_id);
    let encryption = Encryption::from_hex(&"01".repeat(32)).unwrap();
    let mut tx = pool.begin().await?;
    crate::departures::depart(&mut tx, &encryption, &actor, member_id, version).await?;
    Ok(tx)
}

fn version(preview: &Value) -> &str {
    preview["version"].as_str().unwrap()
}

/// How many wait to write to a table that someone locked. Read from the queue of the locks: in `pg_stat_activity`, who
/// waits stops showing it for an instant each time it wakes up, as it does after a second to look for a deadlock.
const WAITING_FOR_A_TABLE: &str = "SELECT count(*)::text FROM pg_locks WHERE NOT granted \
    AND locktype = 'relation' AND database = (SELECT oid FROM pg_database WHERE datname = current_database())";

async fn text(pool: &PgPool, sql: &'static str) -> String {
    let found: Option<String> = sqlx::query_scalar(sql).fetch_one(pool).await.unwrap();
    found.unwrap_or_default()
}

#[sqlx::test(migrations = false)]
async fn who_leaves_takes_the_customers_they_brought_and_nothing_else_changes(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let bia_id = member_of(&pool, &bia).await;
    let sale = async |contact: Uuid, title: &str| {
        let body = json!({ "contact_id": contact, "property_title": title });
        create(&router, &of_bia, "/api/deals", body).await
    };
    let goes = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let uri = format!("/api/contacts/{goes}");
    let change = json!({ "name": "Trocado", "profession": "Inventada" });
    let change = with_version(&router, &of_ana, &uri, change).await;
    let (status, answer) = call(&router, &of_ana, "PATCH", &uri, change).await;
    assert_eq!(status, 200, "{answer}");
    let left_sale = sale(goes, "Casa que vai").await;
    let held = register(&router, &of_bia, "Cliente retido", Some("me")).await;
    let held_sale = sale(held, "Casa retida").await;
    let proposal = json!({
        "deal_id": held_sale, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z", "text": "x",
    });
    create(&router, &of_bia, "/api/activities", proposal).await;
    let agencys = register(&router, &of_ana, "Cliente da imobiliária", Some("agency")).await;
    let uri = format!("/api/contacts/{agencys}");
    let give = with_version(&router, &of_ana, &uri, json!({ "assignee_id": bia_id })).await;
    let (status, answer) = call(&router, &of_ana, "PUT", &format!("{uri}/assignee"), give).await;
    assert_eq!(status, 200, "{answer}");
    let task = json!({
        "action": "Ligar", "due_on": "2027-01-10", "assignee_id": bia_id, "contact_id": agencys,
    });
    create(&router, &of_ana, "/api/follow-ups", task).await;
    for (assignee_id, action) in [
        (bia_id, "Visitar"),
        (member_of(&pool, &ana).await, "Cobrar"),
    ] {
        let task = json!({
            "action": action, "due_on": "2027-01-10", "assignee_id": assignee_id, "contact_id": goes,
        });
        create(&router, &of_ana, "/api/follow-ups", task).await;
    }
    let ask = format!("{uri}/ownership-requests");
    create(&router, &of_bia, &ask, json!({ "reason": "Fui eu" })).await;
    let of_colleague = register(&router, &of_caio, "Cliente do Caio", Some("me")).await;

    let mine = preview(&router, &of_bia, "").await;
    let before = snapshot(&pool).await;
    let caio_id = member_of(&pool, &caio).await;
    let ana_id = member_of(&pool, &ana).await;
    let refused = [
        (&bia, bia_id, "stale", "Conflict"),
        (&caio, bia_id, version(&mine), "Forbidden"),
        (&bia, ana_id, version(&mine), "Forbidden"),
        (&ana, ana_id, version(&mine), "Forbidden"),
        (&ana, Uuid::now_v7(), version(&mine), "NotFound"),
    ];
    for (author, member_id, version, expected) in refused {
        let error = leave(&app, workspace_id, author, member_id, version)
            .await
            .unwrap_err();
        assert!(format!("{error:?}").starts_with(expected), "{error:?}");
    }
    assert_eq!(snapshot(&pool).await, before);
    assert_eq!(member_of(&pool, &caio).await, caio_id);

    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    let again = leave(&app, workspace_id, &ana, bia_id, version(&mine)).await;
    assert!(matches!(again, Err(UseCaseError::NotFound("member"))));

    let left = "SELECT string_agg(name, ', ' ORDER BY name) FROM customers.contacts WHERE transferred_at IS NOT NULL";
    assert_eq!(text(&pool, left).await, "Trocado");
    for (contact, expected) in [
        (goes, 404),
        (held, 200),
        (agencys, 200),
        (of_colleague, 200),
    ] {
        let (status, _) = get_as(&router, &of_ana, &format!("/api/contacts/{contact}")).await;
        assert_eq!(status, expected);
    }
    for (deal, expected) in [(left_sale, 404), (held_sale, 200)] {
        let (status, _) = get_as(&router, &of_ana, &format!("/api/deals/{deal}")).await;
        assert_eq!(status, expected);
    }
    let lists = "SELECT string_agg(row, '; ' ORDER BY row) FROM ( \
        SELECT 'contact ' || c.name || ' ' || (l.left_at IS NOT NULL) AS row \
        FROM customers.departure_contacts l JOIN customers.contacts c ON c.id = l.contact_id \
        UNION ALL SELECT 'deal ' || d.property_title || ' ' || l.status || ' ' || l.held_by_proposal \
        FROM customers.departure_deals l JOIN customers.deals d ON d.id = l.deal_id \
        UNION ALL SELECT 'follow-up ' || f.action \
        FROM customers.departure_follow_ups l JOIN customers.follow_ups f ON f.id = l.follow_up_id \
        UNION ALL SELECT 'field ' || c.name || ' ' || l.block || ' ' || (l.value IS NOT NULL) \
        FROM customers.departure_fields l JOIN customers.contacts c ON c.id = l.contact_id) rows";
    let expected = [
        "contact Cliente retido false",
        "contact Trocado true",
        "deal Casa que vai left false",
        "deal Casa retida held true",
        "field Cliente retido name true",
        "field Cliente retido whatsapp true",
        "field Trocado name true",
        "field Trocado whatsapp false",
        "follow-up Visitar",
    ];
    assert_eq!(text(&pool, lists).await, expected.join("; "));
    let nobody = "SELECT concat_ws(' ', \
        (SELECT count(*) FROM customers.contacts WHERE assignee_member_id IS NOT NULL AND name <> 'Cliente do Caio'), \
        (SELECT count(*) FROM customers.deal_assignees), \
        (SELECT count(*) FROM customers.follow_ups WHERE assignee_id IS NOT NULL AND action <> 'Cobrar'), \
        (SELECT count(*) FROM customers.ownership_requests WHERE status = 'open'), \
        (SELECT count(*) FROM customers.owner_notices WHERE previous_value IS NOT NULL))";
    assert_eq!(text(&pool, nobody).await, "0 0 0 0 0");
    let audit = "SELECT string_agg(payload::text, ' ') FROM kernel.outbox WHERE payload::text LIKE '%departure%'";
    let audit = text(&pool, audit).await;
    for id in [goes, held] {
        assert!(audit.contains(&id.to_string()), "{audit}");
    }
    for value in ["Trocado", "Cliente que vai", "Cliente retido", "987654321"] {
        assert!(!audit.contains(value), "{value}");
    }

    let notices = "SELECT count(*)::text FROM customers.owner_notices";
    let told = text(&pool, notices).await;
    let uri = format!("/api/contacts/{held}");
    let change = with_version(
        &router,
        &of_ana,
        &uri,
        json!({ "name": "Retido e trocado" }),
    )
    .await;
    let (status, answer) = call(&router, &of_ana, "PATCH", &uri, change).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(text(&pool, notices).await, told);
}

/// Bia attends two customers of Caio, one of the agency and a deal that stays, and brought one customer.
#[sqlx::test(migrations = false)]
async fn each_owner_is_told_of_the_customers_who_lost_who_attended_them(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let mut of_caio_ids = [
        register(&router, &of_caio, "Um do Caio", Some("me")).await,
        register(&router, &of_caio, "Outro do Caio", Some("me")).await,
    ];
    of_caio_ids.sort_unstable();
    let house = register(&router, &of_ana, "Cliente da casa", Some("agency")).await;
    let own = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let deal = json!({ "contact_id": house });
    let deal = create(&router, &of_ana, "/api/deals", deal).await;
    sqlx::query("UPDATE customers.contacts SET assignee_member_id = $1")
        .bind(bia_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) \
         VALUES ($1, $2, $3, 9)",
    )
    .bind(workspace_id)
    .bind(deal)
    .bind(bia.user_id)
    .execute(&pool)
    .await
    .unwrap();
    let versions = async || -> Vec<(Uuid, i64, bool, bool)> {
        sqlx::query_as(
            "SELECT id, version, assignee_member_id IS NULL, transferred_at IS NOT NULL \
             FROM customers.contacts ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = versions().await;
    let mine = preview(&router, &of_bia, "").await;
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();

    let told: Vec<(Uuid, Uuid, String, Uuid)> = sqlx::query_as(
        "SELECT contact_id, member_id, kind, actor_member_id FROM customers.owner_notices \
         ORDER BY contact_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let expected = of_caio_ids.map(|id| (id, caio_id, "contact_assigned".to_owned(), bia_id));
    assert_eq!(told, expected);
    let written: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws(' ', kind, coalesce(contact_id::text, '-'), coalesce(deal_id::text, '-'), author_id, \
         details->'user'->>'user_id') FROM customers.activities \
         WHERE kind IN ('contact_assigned', 'assignee_removed') ORDER BY kind DESC, contact_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let user = bia.user_id;
    let [one, other] = of_caio_ids.map(|id| format!("contact_assigned {id} - {user}"));
    let removed = format!("assignee_removed - {deal} {user} {user}");
    assert_eq!(written, [one, other, removed]);
    let after: Vec<_> = before
        .into_iter()
        .map(|(id, version, ..)| (id, version + 1, true, id == own))
        .collect();
    assert_eq!(versions().await, after);
}

#[sqlx::test(migrations = false)]
async fn a_customer_who_left_is_named_only_in_a_closed_deal_and_to_who_sees_all(pool: PgPool) {
    const GONE: &str = "Pessoa que foi";
    const NEUTRAL: &str = "Cliente que saiu da imobiliária";
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let gone = json!({
        "name": GONE, "whatsapp": "62900000009", "ownership": "me", "rg": "1234567",
        "document": { "type": "cpf", "value": "52998224725" },
        "zip_code": "74000000", "street": "Rua das Flores", "number": "10",
        "district": "Centro", "city": "Goiânia", "state": "GO",
    });
    let gone = create(&router, &of_bia, "/api/contacts", gone).await;
    let change = async |session: &str, deal: Uuid, body: Value| {
        let uri = format!("/api/deals/{deal}");
        let body = with_version(&router, session, &uri, body).await;
        let (status, answer) = call(&router, session, "PATCH", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
    };

    let closed = json!({ "contact_id": gone, "property_title": "Casa vendida" });
    let closed = create(&router, &of_bia, "/api/deals", closed).await;
    change(
        &of_bia,
        closed,
        json!({ "assignee_ids": [bia_id, caio_id] }),
    )
    .await;
    let close = json!({
        "property_title": "Casa vendida", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-12-20",
    });
    on_deal(&router, &of_bia, closed, "close", close).await;

    let stays = register(&router, &of_ana, "Cliente da casa", Some("agency")).await;
    let open = json!({ "contact_id": stays, "property_title": "Casa em andamento" });
    let open = create(&router, &of_ana, "/api/deals", open).await;
    let parties =
        json!([{ "contact_id": stays, "role": "buyer" }, { "contact_id": gone, "role": "seller" }]);
    change(
        &of_ana,
        open,
        json!({ "assignee_ids": [caio_id], "parties": parties }),
    )
    .await;
    let task = json!({
        "action": "Ligar", "due_on": "2027-01-10", "assignee_id": caio_id, "contact_id": gone, "deal_id": open,
    });
    create(&router, &of_ana, "/api/follow-ups", task).await;
    let mut leads = Vec::new();
    for deal in [closed, open] {
        let id = Uuid::now_v7();
        leads.push(id);
        sqlx::query(
            "WITH form AS (INSERT INTO customers.activities (id, workspace_id, contact_id, deal_id, kind, body, \
             details, occurred_at, created_at, updated_at) VALUES ($1, $2, $3, $4, 'site_form', 'Recado de quem foi', \
             '{\"form\": {\"form_name\": \"Contato\"}}', now(), now(), now())), file AS (INSERT INTO customers.contact_documents (id, workspace_id, contact_id, deal_id, kind, \
             file_name, storage_key, content_type, size_bytes, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'cpf', 'cpf.pdf', 'contact-documents/' || $1::text, 'application/pdf', 1, now(), now())) \
             INSERT INTO customers.leads (id, workspace_id, contact_id, deal_id, intent, message, received_at, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, 'buy', 'Recado de quem foi', now(), now(), now())",
        )
        .bind(id)
        .bind(workspace_id)
        .bind(gone)
        .bind(deal)
        .execute(&pool)
        .await
        .unwrap();
    }

    sqlx::query("UPDATE customers.deals SET possible_duplicate = true")
        .execute(&pool)
        .await
        .unwrap();

    let mine = preview(&router, &of_bia, "").await;
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    let left = "SELECT name FROM customers.contacts WHERE transferred_at IS NOT NULL";
    assert_eq!(text(&pool, left).await, GONE);

    let uri = format!("/api/contacts/{stays}/timeline");
    let (status, other) = get_as(&router, &of_ana, &uri).await;
    assert_eq!(status, 200, "{other}");
    let other = other.to_string();
    assert!(
        other.contains("Contato") && !other.contains("Recado"),
        "{other}"
    );

    for (person, session, sees_all) in [(&ana, &of_ana, true), (&caio, &of_caio, false)] {
        for (deal, is_named) in [(closed, sees_all), (open, false)] {
            let (status, detail) = get_as(&router, session, &format!("/api/deals/{deal}")).await;
            assert_eq!(status, 200, "{detail}");
            let is_marked = sees_all && deal == open;
            assert_eq!(detail["data"]["possible_duplicate"], is_marked);
            let parties = detail["data"]["parties"].as_array().unwrap();
            let party = parties
                .iter()
                .find(|party| party["contact_id"] == json!(gone))
                .unwrap();
            let shown = if is_named { GONE } else { NEUTRAL };
            assert_eq!(
                (&party["name"], &party["whatsapp"], &party["access"]),
                (&json!(shown), &Value::Null, &json!("deal"))
            );
            assert_eq!(detail.to_string().contains("Recado de quem foi"), is_named);
            for uri in [
                format!("/api/deals/{deal}/timeline"),
                format!("/api/contact-documents?deal_id={deal}"),
            ] {
                let (status, read) = get_as(&router, session, &uri).await;
                assert_eq!(status, 200, "{uri} {read}");
                assert!(is_named || !read.to_string().contains(GONE), "{uri} {read}");
                if uri.contains("timeline") {
                    let read = read.to_string();
                    assert!(read.contains("Contato"), "{read}");
                    assert_eq!(read.contains("Recado de quem foi"), is_named, "{read}");
                }
                if uri.contains("documents") {
                    let files = read["data"].as_array().unwrap();
                    assert_eq!(files.len(), usize::from(is_named), "{uri} {read}");
                }
            }
        }

        for lead in &leads {
            let body = json!({ "version": 1, "message": "x" });
            let uri = format!("/api/leads/{lead}");
            let (status, _) = call(&router, session, "PATCH", &uri, body).await;
            assert_eq!(status, 404);
        }

        let (_, board) = get_as(&router, session, "/api/deals").await;
        let cards = board["data"].as_array().unwrap();
        let card = cards.iter().find(|card| card["id"] == json!(closed));
        let shown = if sees_all { GONE } else { NEUTRAL };
        assert_eq!(card.unwrap()["customer"]["name"], shown);
        let (_, found) = get_as(&router, session, "/api/deals?customer=pessoa").await;
        let found: Vec<&Value> = found["data"]
            .as_array()
            .unwrap()
            .iter()
            .map(|card| &card["id"])
            .collect();
        let expected = [json!(closed)];
        let expected: Vec<&Value> = expected.iter().filter(|_| sees_all).collect();
        assert_eq!(found, expected);

        let (_, tasks) = get_as(&router, session, "/api/follow-ups").await;
        let who = &tasks["data"][0]["contact"];
        assert_eq!(who["name"], NEUTRAL, "{tasks}");
        assert_eq!(who["access"], "deal", "{tasks}");

        let mut permissions = vec!["customer:read".to_owned()];
        permissions.extend(sees_all.then(|| "customer:read_all".to_owned()));
        let actor = Actor::new(person.user_id, workspace_id, permissions, Channel::Web)
            .in_agency(member_of(&pool, person).await);
        let names = customers::deal_names(&app, &actor, &[closed])
            .await
            .unwrap();
        assert_eq!(names[0].buyer_name.as_deref(), sees_all.then_some(GONE));
    }
}

#[sqlx::test(migrations = false)]
async fn who_leaves_has_the_same_days_to_answer_about_a_removed_customer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let removed = register(&router, &of_bia, "Cliente removido", Some("me")).await;
    let current = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let uri = format!("/api/contacts/{removed}");
    let (status, answer) = call(&router, &of_bia, "DELETE", &uri, Value::Null).await;
    assert_eq!(status, 200, "{answer}");
    let fields: [(&str, &[u8]); 2] = [
        ("reason", b"A pessoa pediu"),
        ("current_password", PASSWORD.as_bytes()),
    ];
    for contact in [removed, current] {
        let (status, answer) =
            erasure_requests::ask_to_erase(&router, &of_ana, contact, &fields).await;
        assert_eq!(status, 201, "{answer}");
    }

    let mine = preview(&router, &of_bia, "").await;
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    let days: Vec<i32> = sqlx::query_scalar(
        "SELECT contest_until - (now() AT TIME ZONE 'America/Sao_Paulo')::date \
         FROM customers.erasure_requests",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(days, [10, 10]);
}

#[sqlx::test(migrations = false)]
async fn a_customer_removed_before_the_departure_is_anonymized_without_a_request(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let removed = register(&router, &of_bia, "Removido", Some("me")).await;
    let asked = register(&router, &of_bia, "Com pedido", Some("me")).await;
    let contested = register(&router, &of_bia, "Contestado", Some("me")).await;
    let of_item = json!({
        "name": "Com item", "whatsapp": "62900000008", "ownership": "me", "profession": "Inventada",
    });
    let of_item = create(&router, &of_bia, "/api/contacts", of_item).await;
    let sold = json!({
        "name": "Comprou", "whatsapp": "62900000009", "ownership": "me", "rg": "1234567",
        "document": { "type": "cpf", "value": "52998224725" },
        "zip_code": "74000000", "street": "Rua das Flores", "number": "10",
        "district": "Centro", "city": "Goiânia", "state": "GO",
    });
    let sold = create(&router, &of_bia, "/api/contacts", sold).await;
    let deal = json!({ "contact_id": sold, "property_title": "Casa vendida" });
    let deal = create(&router, &of_bia, "/api/deals", deal).await;
    let close = json!({
        "property_title": "Casa vendida", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-12-20",
    });
    on_deal(&router, &of_bia, deal, "close", close).await;
    sqlx::query("UPDATE customers.contacts SET deleted_at = now() WHERE id = ANY ($1)")
        .bind([removed, asked, contested, of_item, sold])
        .execute(&pool)
        .await
        .unwrap();
    let fields: [(&str, &[u8]); 2] = [
        ("reason", b"A pessoa pediu"),
        ("current_password", PASSWORD.as_bytes()),
    ];
    let ask = async |contact: Uuid| {
        erasure_requests::ask_to_erase(&router, &of_ana, contact, &fields).await
    };
    assert_eq!(ask(asked).await.0, 201);
    let (status, answer) = ask(contested).await;
    assert_eq!(status, 201, "{answer}");
    let uri = format!("/api/erasure-requests/{}/contest", id_of(&answer));
    let contest = json!({ "reason": "Ela não pediu", "is_attached": false });
    let (status, answer) = call(&router, &of_bia, "POST", &uri, contest).await;
    assert_eq!(status, 204, "{answer}");
    let item: [(&str, &[u8]); 3] = [fields[0], fields[1], ("block", b"profession")];
    let (status, answer) = erasure_requests::ask_to_erase(&router, &of_ana, of_item, &item).await;
    assert_eq!(status, 201, "{answer}");
    let anonymize = async |contact: Uuid, name: &str| {
        let uri = format!("/api/contacts/{contact}/anonymize");
        let (status, answer) = call(&router, &of_ana, "POST", &uri, json!({ "name": name })).await;
        (status, answer["error"]["code"].clone())
    };
    let refused = (409, json!("refused"));
    assert_eq!(anonymize(removed, "Removido").await, refused);

    let mine = preview(&router, &of_bia, "").await;
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    let departure = "SELECT id::text FROM customers.departures";
    let uri = format!("/api/departures/{}/requests", text(&pool, departure).await);
    let of_bia = bia.sign_in(&router).await;
    let (_, page) = get_as(&router, &of_bia, &uri).await;
    let page = page["data"].as_array().unwrap();
    assert_eq!(
        page.len(),
        2,
        "the contested one follows the agency: {page:?}"
    );
    for row in page {
        assert_eq!([&row["was_removed"], &row["is_held"]], [true, false]);
    }
    let (_, listed) = get_as(&router, &of_ana, "/api/contacts/removed").await;
    for (contact, expected) in [
        (removed, false),
        (sold, false),
        (asked, true),
        (of_item, true),
    ] {
        let rows = listed["data"].as_array().unwrap();
        let row = rows.iter().find(|row| row["id"] == json!(contact));
        assert_eq!(row.unwrap()["takes_a_request"], expected);
    }
    let (status, answer) = ask(removed).await;
    assert_eq!(status, 409);
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.contains("não precisa de pedido"), "{answer}");

    let (status, answer) = ask(of_item).await;
    assert_eq!(status, 409);
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.contains("Espere o prazo dele"), "{answer}");

    for (contact, name) in [
        (asked, "Com pedido"),
        (contested, "Contestado"),
        (of_item, "Com item"),
    ] {
        assert_eq!(anonymize(contact, name).await, refused);
    }
    assert_eq!(
        anonymize(sold, "Comprou").await,
        (409, json!("retention_period"))
    );
    assert_eq!(anonymize(removed, "Outro nome").await.0, 422);
    assert_eq!(anonymize(removed, "Removido").await.0, 204);

    // Nobody of the requests has to be in the account for the routine to end them.
    // Who left was told by nobody here, so the term goes to its last day, the 15th.
    for _ in 0..2 {
        erasure_requests::days_later(&app, 16).await;
    }
    let names = "SELECT string_agg(name, ', ' ORDER BY name) FROM customers.contacts WHERE deleted_at IS NOT NULL";
    assert_eq!(
        text(&pool, names).await,
        "Com item, Comprou, Contestado, Pessoa removida, Pessoa removida"
    );
    for (contact, name) in [(contested, "Contestado"), (of_item, "Com item")] {
        assert_eq!(anonymize(contact, name).await.0, 204);
    }
}

/// Three customers of Bia with a proposal in progress, one who goes, and Bia out of the agency.
/// With the sessions of the owner and of a colleague.
async fn held_customers(
    pool: &PgPool,
    router: &Router,
    app: &PgPool,
) -> ([Uuid; 3], Uuid, [String; 2]) {
    let (workspace_id, [ana, bia, caio]) = agency(pool).await;
    let [of_ana, of_bia] = [ana.sign_in(router).await, bia.sign_in(router).await];
    let mut held = Vec::new();
    for name in ["Retido Um", "Retido Dois", "Retido Três"] {
        let contact = json!({
            "name": name, "whatsapp": "62987654321", "ownership": "me", "profession": "Inventada",
        });
        let contact = create(router, &of_bia, "/api/contacts", contact).await;
        let deal = json!({ "contact_id": contact, "property_title": "Casa retida" });
        let deal = create(router, &of_bia, "/api/deals", deal).await;
        let proposal = json!({
            "deal_id": deal, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z", "text": "x",
        });
        create(router, &of_bia, "/api/activities", proposal).await;
        held.push(contact);
    }
    let bia_id = member_of(pool, &bia).await;
    sqlx::query(
        "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, sender_member_id, kind, \
         file_name, storage_key, content_type, size_bytes, created_at, updated_at) \
         SELECT gen_random_uuid(), workspace_id, id, $1, 'cpf', 'cpf.pdf', 'contact-documents/' || id, \
         'application/pdf', 1, now(), now() FROM customers.contacts WHERE id = ANY ($2)",
    )
    .bind(bia_id)
    .bind(&held)
    .execute(pool)
    .await
    .unwrap();
    let goes = register(router, &of_bia, "Cliente que vai", Some("me")).await;
    let password: (&str, &[u8]) = ("current_password", PASSWORD.as_bytes());
    let reason: (&str, &[u8]) = ("reason", b"A pessoa pediu");
    let block: (&str, &[u8]) = ("block", b"profession");
    for (contact, fields) in [
        (held[0], vec![reason, password]),
        (held[1], vec![reason, password, block]),
    ] {
        let (status, answer) =
            erasure_requests::ask_to_erase(router, &of_ana, contact, &fields).await;
        assert_eq!(status, 201, "{answer}");
    }
    let mine = preview(router, &of_bia, "").await;
    leave(app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    let of_caio = caio.sign_in(router).await;
    (held.try_into().unwrap(), goes, [of_ana, of_caio])
}

#[sqlx::test(migrations = false)]
async fn a_request_to_erase_a_held_customer_also_erases_what_would_go(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ([whole, block, _], _, _) = held_customers(&pool, &router, &app).await;
    let listed = async |contact: Uuid| -> (String, i64) {
        sqlx::query_as(
            "SELECT coalesce((SELECT string_agg(block, ' ' ORDER BY block) FROM customers.departure_fields \
             WHERE contact_id = $1), ''), (SELECT count(*) FROM customers.departure_files WHERE contact_id = $1)",
        )
        .bind(contact)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let all = ("name profession whatsapp".to_owned(), 1);
    assert_eq!(
        [listed(whole).await, listed(block).await],
        [all.clone(), all]
    );
    let lists = "SELECT concat_ws(' ', (SELECT count(*) FROM customers.departure_contacts), \
        (SELECT count(*) FROM customers.departure_deals))";
    let before = text(&pool, lists).await;

    erasure_requests::days_later(&app, 15).await;
    assert_eq!(text(&pool, lists).await, before);
    assert_eq!(listed(whole).await.1, 1, "the last day still counts");
    erasure_requests::days_later(&app, 16).await;
    assert_eq!(listed(whole).await, (String::new(), 0));
    assert_eq!(listed(block).await, ("name whatsapp".into(), 1));
    assert_eq!(text(&pool, lists).await, before);
    let names = "SELECT string_agg(name, ', ' ORDER BY name) FROM customers.contacts WHERE transferred_at IS NULL";
    let names = text(&pool, names).await;
    assert_eq!(names, "Pessoa removida, Retido Dois, Retido Três");
}

#[sqlx::test(migrations = false)]
async fn a_request_to_erase_is_opened_about_who_is_held_and_not_about_who_left(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ([_, _, held], goes, [of_ana, _]) = held_customers(&pool, &router, &app).await;
    let password: (&str, &[u8]) = ("current_password", PASSWORD.as_bytes());
    let reason: (&str, &[u8]) = ("reason", b"A pessoa pediu");
    let block: (&str, &[u8]) = ("block", b"profession");
    let before = snapshot(&pool).await;
    for fields in [vec![reason, password], vec![reason, password, block]] {
        let (status, _) = erasure_requests::ask_to_erase(&router, &of_ana, goes, &fields).await;
        assert_eq!(status, 404);
    }
    let uri = format!("/api/contacts/{held}/anonymize");
    let name = json!({ "name": "Retido Três" });
    let (status, answer) = call(&router, &of_ana, "POST", &uri, name).await;
    assert_eq!(
        (status, &answer["error"]["code"]),
        (409, &json!("refused")),
        "{answer}"
    );
    assert_eq!(snapshot(&pool).await, before);

    let (status, answer) =
        erasure_requests::ask_to_erase(&router, &of_ana, held, &[reason, password]).await;
    assert_eq!(status, 201, "{answer}");
    let days = "SELECT concat_ws(' ', o.contest_until - (now() AT TIME ZONE 'America/Sao_Paulo')::date, \
         r.answer_until = o.contest_until, r.waits_for_hold) FROM customers.erasure_requests o \
         JOIN customers.departure_requests r ON r.erasure_request_id = o.id ORDER BY o.created_at DESC LIMIT 1";
    assert_eq!(text(&pool, days).await, "10 t f");
}

#[sqlx::test(migrations = false)]
async fn the_export_of_a_held_customer_has_the_old_value_once_and_not_the_departure(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ([_, _, held], goes, [of_ana, _]) = held_customers(&pool, &router, &app).await;
    let uri = format!("/api/contacts/{held}");
    let exported = async || {
        let exports = format!("{uri}/exports");
        let (status, export) = call(&router, &of_ana, "POST", &exports, Value::Null).await;
        assert_eq!(status, 200, "{export}");
        assert!(!export.to_string().contains("departure"), "{export}");
        // Left out when empty.
        let kept = export["data"]["kept_values"].as_array().cloned();
        kept.unwrap_or_default()
    };
    assert!(exported().await.is_empty());

    let change = with_version(&router, &of_ana, &uri, json!({ "profession": "Outra" })).await;
    let (status, answer) = call(&router, &of_ana, "PATCH", &uri, change).await;
    assert_eq!(status, 200, "{answer}");
    let once = async || {
        let kept = exported().await;
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(kept[0]["block"], "profession");
        assert!(kept[0]["value"].to_string().contains("Inventada"));
    };
    once().await;
    // What the routine does 30 days after the change.
    sqlx::query("UPDATE customers.contact_data_facts SET kept_value = NULL")
        .execute(&pool)
        .await
        .unwrap();
    once().await;

    let exports = format!("/api/contacts/{goes}/exports");
    let (status, _) = call(&router, &of_ana, "POST", &exports, Value::Null).await;
    assert_eq!(status, 404);
}

#[sqlx::test(migrations = false)]
async fn a_held_customer_is_never_merged_and_who_left_is_as_nobody(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ([_, _, held], goes, [of_ana, of_caio]) = held_customers(&pool, &router, &app).await;
    let other = register(&router, &of_ana, "Outro cadastro", Some("agency")).await;
    let of_colleague = register(&router, &of_caio, "Cliente do Caio", Some("me")).await;
    let ask = async |session: &str, action: &str, kept: Uuid, removed: Uuid| {
        let mut versions = [1, 1];
        for (version, id) in versions.iter_mut().zip([kept, removed]) {
            let (_, read) = get_as(&router, session, &format!("/api/contacts/{id}")).await;
            *version = read["data"]["version"].as_i64().unwrap_or(1);
        }
        let body =
            json!({ "version": versions[0], "other_id": removed, "other_version": versions[1] });
        let uri = format!("/api/contacts/{kept}/{action}");
        call(&router, session, "POST", &uri, body).await
    };
    let refuses = async |session: &str, action: &str, pair: [Uuid; 2], message: &str| {
        for [kept, removed] in [pair, [pair[1], pair[0]]] {
            let (status, answer) = ask(session, action, kept, removed).await;
            assert_eq!(
                (
                    status,
                    &answer["error"]["code"],
                    &answer["error"]["message"]
                ),
                (409, &json!("refused"), &json!(message)),
                "{action}"
            );
        }
    };
    let actions = ["merge", "merge-comparison"];
    let before = snapshot(&pool).await;
    for action in actions {
        let message = "Este cliente está em um negócio retido e não pode ser unido.";
        refuses(&of_ana, action, [held, other], message).await;
        let nobody = ask(&of_ana, action, other, Uuid::now_v7()).await;
        assert_eq!(nobody.0, 404);
        assert_eq!(ask(&of_ana, action, other, goes).await, nobody);
        assert_eq!(ask(&of_ana, action, goes, other).await, nobody);
        for (kept, removed) in [(of_colleague, held), (held, of_colleague)] {
            assert_eq!(ask(&of_caio, action, kept, removed).await, nobody);
        }
    }
    assert_eq!(snapshot(&pool).await, before);

    // Who sees the two, but not the whole agency, is not told about the held deal.
    sqlx::query(
        "UPDATE customers.contacts SET assignee_member_id = \
         (SELECT owner_member_id FROM customers.contacts WHERE id = $2) WHERE id = $1",
    )
    .bind(held)
    .bind(of_colleague)
    .execute(&pool)
    .await
    .unwrap();
    let (status, _) = get_as(&router, &of_caio, &format!("/api/contacts/{held}")).await;
    assert_eq!(status, 200);
    let before = snapshot(&pool).await;
    for action in actions {
        let message = "Este cliente não pode ser unido agora.";
        refuses(&of_caio, action, [of_colleague, held], message).await;
    }
    assert_eq!(snapshot(&pool).await, before);
}

/// A deal of `broker` closed after `manager` asked to erase: the customer, the request and the "yes".
async fn open_question(router: &Router, broker: &str, manager: &str) -> (Uuid, Uuid, Value) {
    let contact = closing_questions::complete(router, broker, "52998224725").await;
    let sale = closing_questions::sale_of(router, broker, contact).await;
    let request = closing_questions::ask(router, manager, contact).await;
    closing_questions::close(router, broker, sale).await;
    let ids = closing_questions::unanswered(&closing_questions::read(router, manager).await);
    assert_eq!(ids.len(), 1);
    let yes = json!({ "keeps_data": true, "closing_ids": ids });
    (contact, request, yes)
}

/// Both need the customer and the members: the one who answers is first in line for the customer.
#[sqlx::test(migrations = false)]
async fn a_departure_and_an_answer_at_the_same_time_never_stop_each_other(pool: PgPool) {
    leave_while_answering(pool, false).await;
}

/// The request stays with who brought the customer when it was opened.
#[sqlx::test(migrations = false)]
async fn nor_when_the_customer_of_the_request_is_no_longer_theirs(pool: PgPool) {
    leave_while_answering(pool, true).await;
}

async fn leave_while_answering(pool: PgPool, is_handed_over: bool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let (contact, request, yes) = open_question(&router, &of_bia, &of_ana).await;
    if is_handed_over {
        sqlx::query(
            "UPDATE customers.contacts SET ownership = 'agency', owner_member_id = NULL, \
             assignee_member_id = $2 WHERE id = $1",
        )
        .bind(contact)
        .bind(member_of(&pool, &caio).await)
        .execute(&pool)
        .await
        .unwrap();
    }
    let mine = preview(&router, &of_bia, "").await;

    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
        .bind(contact)
        .execute(&mut *held)
        .await
        .unwrap();
    let left = async {
        wait_for_locks(&pool, 1).await;
        leave(&app, workspace_id, &bia, bia_id, version(&mine)).await
    };
    let release = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let answering = closing_questions::answer(&router, &of_ana, request, yes);
    let (answered, left, ()) = tokio::join!(answering, left, release);
    assert_eq!(answered.0, 204, "{}", answered.1);
    left.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_last_person_who_can_answer_never_leaves_before_the_answer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let of_ana = ana.sign_in(&router).await;
    let [bia_id, caio_id] = [member_of(&pool, &bia).await, member_of(&pool, &caio).await];
    let promote = async |member: Uuid| {
        let uri = format!("/api/members/{member}");
        let (status, answer) = call(&router, &of_ana, "PATCH", &uri, new_role("admin")).await;
        assert_eq!(status, 200, "{answer}");
    };
    promote(caio_id).await;
    let of_caio = caio.sign_in(&router).await;
    open_question(&router, &of_ana, &of_caio).await;
    let of_leaver = preview(&router, &of_caio, "").await;
    for author in [&caio, &ana] {
        let refused = leave(&app, workspace_id, author, caio_id, version(&of_leaver)).await;
        assert!(
            matches!(refused, Err(UseCaseError::Refused(_))),
            "{refused:?}"
        );
    }

    promote(bia_id).await;
    let of_bia = bia.sign_in(&router).await;
    let previews = [
        preview(&router, &of_bia, "").await,
        preview(&router, &of_caio, "").await,
    ];
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM auth.members FOR UPDATE")
        .execute(&mut *held)
        .await
        .unwrap();
    let release = async {
        wait_for_locks(&pool, 2).await;
        held.commit().await.unwrap();
    };
    let (first, second, ()) = tokio::join!(
        leave(&app, workspace_id, &bia, bia_id, version(&previews[0])),
        leave(&app, workspace_id, &caio, caio_id, version(&previews[1])),
        release
    );
    let refused = [&first, &second].map(|left| matches!(left, Err(UseCaseError::Refused(_))));
    let has_left = [&first, &second].map(|left| left.is_ok());
    assert_ne!(refused[0], refused[1], "{first:?} {second:?}");
    assert_eq!(has_left, refused.map(|refused| !refused));
}

#[sqlx::test(migrations = false)]
async fn a_lead_is_not_changed_while_its_customer_leaves(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (workspace_id, [_, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let contact = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let deal = json!({ "contact_id": contact });
    let deal = create(&router, &of_bia, "/api/deals", deal).await;
    let lead = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO customers.leads (id, workspace_id, contact_id, deal_id, intent, message, \
         received_at, created_at, updated_at) VALUES ($1, $2, $3, $4, 'buy', 'Antes', now(), now(), now())",
    )
    .bind(lead)
    .bind(workspace_id)
    .bind(contact)
    .bind(deal)
    .execute(&pool)
    .await
    .unwrap();

    let mut leaving = pool.begin().await.unwrap();
    sqlx::query("UPDATE customers.contacts SET transferred_at = now() WHERE id = $1")
        .bind(contact)
        .execute(&mut *leaving)
        .await
        .unwrap();
    let release = async {
        wait_for_a_lock(&pool).await;
        leaving.commit().await.unwrap();
    };
    let uri = format!("/api/leads/{lead}");
    let body = json!({ "version": 1, "message": "Depois" });
    let ((status, answer), ()) = tokio::join!(call(&router, &of_bia, "PATCH", &uri, body), release);
    assert_eq!(status, 404, "{answer}");
    assert_eq!(
        text(
            &pool,
            "SELECT string_agg(message, ', ') FROM customers.leads"
        )
        .await,
        "Antes"
    );
}

#[sqlx::test(migrations = false)]
async fn a_broker_who_tries_to_end_a_colleague_waits_for_nothing(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [_, bia, caio]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let bia_id = member_of(&pool, &bia).await;
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let mine = preview(&router, &of_bia, "").await;
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
        .bind(contact)
        .execute(&mut *held)
        .await
        .unwrap();
    let tried = leave(&app, workspace_id, &caio, bia_id, version(&mine));
    let refused = tokio::time::timeout(Duration::from_secs(10), tried).await;
    assert!(
        matches!(refused, Ok(Err(UseCaseError::Forbidden))),
        "{refused:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn who_leaves_has_their_pending_invitations_cancelled_and_nobody_elses(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let router = router_with(
        app.clone(),
        emails.clone(),
        Arc::new(InMemoryWhatsAppGateway::default()),
    );
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    sqlx::query("UPDATE auth.workspaces SET hold_days = 90 WHERE id = $1")
        .bind(workspace_id)
        .execute(&pool)
        .await
        .unwrap();
    let bia_id = member_of(&pool, &bia).await;
    let of_ana = ana.sign_in(&router).await;
    let uri = format!("/api/members/{bia_id}");
    let (status, answer) = call(&router, &of_ana, "PATCH", &uri, new_role("admin")).await;
    assert_eq!(status, 200, "{answer}");
    let of_bia = bia.sign_in(&router).await;
    let davi = "davi@example.com";
    let davi = Person::insert(&pool, davi, "+5562900000004", "52998224725", "owner").await;
    let eva = "eva@example.com";
    let eva = Person::insert(&pool, eva, "+5562900000005", "11144477735", "owner").await;
    let invite = async |session: &str, person: &Person| {
        let body = json!({ "email": person.email, "role": "broker" });
        let id = create(&router, session, "/api/invitations", body).await;
        let sent = emails.sent().pop().unwrap();
        assert_eq!(sent.to, person.email);
        let link = sent.text.split_once("#token=").unwrap().1;
        (id, link.split_whitespace().next().unwrap().to_owned())
    };
    let by_bia = invite(&of_bia, &davi).await;
    let by_ana = invite(&of_ana, &eva).await;

    let mine = preview(&router, &of_bia, "").await;
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();

    let cancelled: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM auth.invitations WHERE deleted_at IS NOT NULL")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(cancelled, [by_bia.0]);
    dispatch_all(&pool).await;
    let audited: Vec<(Uuid, Uuid, Value)> = sqlx::query_as(
        "SELECT entity_id, actor_id, changes FROM audit.records \
         WHERE entity = 'invitation' AND action = 'deleted'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(audited.len(), 1, "{audited:?}");
    let (invitation, author, changes) = &audited[0];
    assert_eq!((*invitation, *author), (by_bia.0, bia.user_id));
    assert_eq!(changes["role"], "broker");
    assert!(!changes.to_string().contains(davi.email), "{changes}");

    let accept = async |person: &Person, (id, token): &(Uuid, String)| {
        let session = person.sign_in(&router).await;
        let cookies = format!("{session}; __Host-invitation={token}");
        let rule = json!({ "accepted": true, "text_version": 1, "hold_days": 90 });
        let body = json!({ "invitation_id": id, "rule": rule });
        call(
            &router,
            &cookies,
            "POST",
            "/api/opened-invitation/accept",
            body,
        )
        .await
    };
    let (status, answer) = accept(&davi, &by_bia).await;
    assert_eq!(status, 404, "{answer}");
    let (status, answer) = accept(&eva, &by_ana).await;
    assert_eq!(status, 200, "{answer}");
    let joined: Vec<Uuid> = sqlx::query_scalar(
        "SELECT user_id FROM auth.members \
         WHERE workspace_id = $1 AND user_id = ANY($2) AND deleted_at IS NULL",
    )
    .bind(workspace_id)
    .bind(vec![davi.user_id, eva.user_id])
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(joined, [eva.user_id]);
}

#[sqlx::test(migrations = false)]
async fn a_package_has_only_what_the_broker_may_take(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = with_proposals(&app);
    let (workspace_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let goes = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let erased = register(&router, &of_bia, "Cliente apagado", Some("me")).await;
    let agencys = register(&router, &of_ana, "Cliente da imobiliária", Some("agency")).await;
    let uri = format!("/api/contacts/{goes}");
    for (session, change) in [
        (&of_bia, json!({ "profession": "Profissao-Bia" })),
        (&of_ana, json!({ "notes": "Observacao-Ana" })),
    ] {
        let change = with_version(&router, session, &uri, change).await;
        let (status, answer) = call(&router, session, "PATCH", &uri, change).await;
        assert_eq!(status, 200, "{answer}");
    }
    let sale = async |title: &str| {
        let body = json!({ "contact_id": goes, "property_title": title });
        create(&router, &of_bia, "/api/deals", body).await
    };
    let [lost_by_ana, lost_by_bia, told_by_ana, told_by_bia, shared] = [
        sale("Casa-Um").await,
        sale("Casa-Dois").await,
        sale("Casa-Tres").await,
        sale("Casa-Quatro").await,
        sale("Casa-Mista").await,
    ];
    sqlx::query(
        "INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
         VALUES ($1, $2, $3, 'seller', 1)",
    )
    .bind(workspace_id)
    .bind(shared)
    .bind(agencys)
    .execute(&pool)
    .await
    .unwrap();
    for (session, deal, text) in [
        (&of_bia, lost_by_ana, "Nota-Bia"),
        (&of_ana, lost_by_ana, "Nota-Ana"),
        (&of_bia, shared, "Nota-Mista"),
    ] {
        let note = json!({
            "deal_id": deal, "kind": "note", "occurred_at": "2026-12-20T12:00:00Z", "text": text,
        });
        create(&router, session, "/api/activities", note).await;
    }
    // In a deal that Bia lost herself, her proposal would still hold the customer.
    let of_bias = proposed(&router, &of_bia, lost_by_ana, "Proposta-Bia").await;
    answer(&router, &of_bia, of_bias, "accepted").await;
    let of_anas = proposed(&router, &of_ana, lost_by_ana, "Proposta-Ana").await;
    answer(&router, &of_ana, of_anas, "refused").await;
    let of_anas = proposed(&router, &of_ana, lost_by_ana, "Proposta-Ana").await;
    answer(&router, &of_bia, of_anas, "withdrawn").await;
    for (session, deal, reason, text) in [
        (&of_ana, lost_by_ana, "credit_denied", None),
        (&of_bia, lost_by_bia, "gave_up", None),
        (&of_ana, told_by_ana, "other", Some("Motivo-Ana")),
        (&of_bia, told_by_bia, "other", Some("Motivo-Bia")),
    ] {
        let lose = json!({ "reason": reason, "text": text });
        on_deal(&router, session, deal, "lose", lose).await;
    }

    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let context = customers_context(&app, &auth);
    let storage = context.storage.clone();
    let documents = [("rg.pdf", bia_id), ("sumiu.pdf", bia_id)];
    for (name, sender) in documents {
        sqlx::query(
            "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, \
             storage_key, content_type, size_bytes, sender_member_id, created_at, updated_at) \
             VALUES ($1, $2, $3, 'identity', $4, 'contact-documents/' || $4, 'application/pdf', 2, $5, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(workspace_id)
        .bind(goes)
        .bind(name)
        .bind(sender)
        .execute(&pool)
        .await
        .unwrap();
    }
    let origin = "contact-documents/rg.pdf";
    let kept = storage.put(workspace_id, origin, b"rg".to_vec(), "application/pdf");
    kept.await.unwrap();

    let mine = preview(&router, &of_bia, "").await;
    leave(&app, workspace_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() WHERE id = $1",
    )
    .bind(erased)
    .execute(&pool)
    .await
    .unwrap();
    let copies = customers::departure_copies(&context);
    for _ in 0..2 {
        copies.handle(clock::now()).await.unwrap();
    }

    let encryption = Encryption::from_hex(&"01".repeat(32)).unwrap();
    let packages: Vec<(Uuid, Uuid, Uuid, Vec<u8>)> = sqlx::query_as(
        "SELECT id, contact_id, departure_id, content FROM customers.departure_packages",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let [(package, contact, departure, content)] = &packages[..] else {
        panic!("{} packages", packages.len());
    };
    assert_eq!(*contact, goes);
    let context_of = format!("customers.departure_package:{package}");
    let mut whole = encryption.decrypt(&context_of, content).unwrap();
    let fields: Vec<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT block, value FROM customers.departure_package_fields ORDER BY block",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let blocks: Vec<&str> = fields.iter().map(|(block, _)| block.as_str()).collect();
    assert_eq!(blocks, ["name", "profession", "whatsapp"]);
    for (block, value) in &fields {
        let context_of = format!("{context_of}:{block}");
        whole += &encryption.decrypt(&context_of, value).unwrap();
    }
    let deals: Vec<(Uuid, Vec<u8>)> =
        sqlx::query_as("SELECT deal_id, content FROM customers.departure_package_deals")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(deals.len(), 5);
    let mut dated = Vec::new();
    for (deal, content) in &deals {
        let context_of = format!("customers.departure_package_deal:{departure}:{deal}");
        let content = encryption.decrypt(&context_of, content).unwrap();
        let read: Value = serde_json::from_str(&content).unwrap();
        assert_eq!(read["lost_on"].is_null(), read["loss_reason"].is_null());
        if !read["lost_on"].is_null() {
            dated.push(read["property_title"].as_str().unwrap().to_string());
        }
        whole += &content;
    }
    dated.sort();
    assert_eq!(dated, ["Casa-Dois", "Casa-Quatro"]);
    for goes in [
        "Cliente que vai",
        "Profissao-Bia",
        "Casa-Um",
        "Casa-Mista",
        "Nota-Bia",
        "gave_up",
        "Motivo-Bia",
        "Proposta-Bia",
        r#""valid_until":"2099-01-10","status":"accepted""#,
    ] {
        assert!(whole.contains(goes), "{goes}: {whole}");
    }
    let [ana_id, agencys] = [ana.user_id, agencys].map(|id| id.to_string());
    for stays in [
        "Observacao-Ana",
        "Nota-Ana",
        "Nota-Mista",
        "credit_denied",
        "Motivo-Ana",
        "Proposta-Ana",
        r#""refused""#,
        r#""withdrawn""#,
        "Cliente apagado",
        "Cliente da imobiliária",
        &ana_id,
        &agencys,
    ] {
        assert!(!whole.contains(stays), "{stays}: {whole}");
    }
    // The own proposal and its answer. Of a colleague's, the answer has only its kind and day.
    let amounts = r#""amount_cents":7654321"#;
    assert_eq!(whole.matches(amounts).count(), 2, "{whole}");
    let answers = r#""kind":"proposal_answered""#;
    assert_eq!(whole.matches(answers).count(), 2, "{whole}");

    let files: Vec<(Uuid, Vec<u8>, Option<String>)> =
        sqlx::query_as("SELECT id, details, storage_key FROM customers.departure_package_files")
            .fetch_all(&pool)
            .await
            .unwrap();
    let mut copied = Vec::new();
    for (id, details, key) in files {
        let context_of = format!("customers.departure_package_file:{id}");
        let details = encryption.decrypt(&context_of, &details).unwrap();
        let details: Value = serde_json::from_str(&details).unwrap();
        copied.push((details["file_name"].as_str().unwrap().to_string(), key));
    }
    copied.sort();
    assert_eq!(copied[1], ("sumiu.pdf".into(), None));
    let in_use = copied[0].1.clone().unwrap();
    assert_eq!(copied[0].0, "rg.pdf");

    let unused = format!("departure-packages/{}.pdf", Uuid::now_v7());
    let left = storage.put(*departure, &unused, b"x".to_vec(), "application/pdf");
    left.await.unwrap();
    let leftovers = customers::departure_leftovers(&context);
    let hours = time::Duration::hours;
    for (after, expected) in [(hours(11), true), (hours(13), false)] {
        leftovers.handle(clock::now() + after).await.unwrap();
        let read = storage.read(*departure, &unused).await.unwrap();
        assert_eq!(read.is_some(), expected);
    }
    let read = storage.read(*departure, &in_use).await.unwrap();
    assert_eq!(read, Some(b"rg".to_vec()));
    let read = storage.read(workspace_id, origin).await.unwrap();
    assert_eq!(read, Some(b"rg".to_vec()));
}

#[sqlx::test(migrations = false)]
async fn a_customer_who_left_arrives_once_and_whole_in_the_individual_account(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = with_proposals(&app);
    let (agency_id, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, &bia).await;
    let patch = async |session: &str, id: Uuid, change: Value| {
        let uri = format!("/api/contacts/{id}");
        let change = with_version(&router, session, &uri, change).await;
        let (status, answer) = call(&router, session, "PATCH", &uri, change).await;
        assert_eq!(status, 200, "{answer}");
    };
    let buyer = register(&router, &of_bia, "Compradora Inventada", Some("me")).await;
    let partner = register(&router, &of_bia, "Parceiro Inventado", Some("me")).await;
    patch(&of_bia, buyer, json!({ "rg": "1234567" })).await;
    let cpf = json!({ "document": { "type": "cpf", "value": "52998224725" } });
    patch(&of_bia, partner, cpf.clone()).await;
    patch(&of_ana, buyer, json!({ "whatsapp": "62911112222" })).await;
    let sale = async |title: &str| {
        let body = json!({ "contact_id": buyer, "property_title": title });
        create(&router, &of_bia, "/api/deals", body).await
    };
    let [both, lost] = [sale("Casa-Dupla").await, sale("Casa-Perdida").await];
    for sql in [
        "INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) \
         VALUES ($1, $2, $3, 'co_buyer', 1)",
        "UPDATE customers.deals SET stage_id = (SELECT id FROM customers.stages WHERE workspace_id = $1 \
         AND kind = 'open' ORDER BY position LIMIT 1) WHERE id = $2 AND $3::uuid IS NOT NULL",
    ] {
        let run = sqlx::query(sql).bind(agency_id).bind(both).bind(partner);
        run.execute(&pool).await.unwrap();
    }
    let of_bias = proposed(&router, &of_bia, lost, "Proposta-Bia").await;
    answer(&router, &of_bia, of_bias, "accepted").await;
    let lose = json!({ "reason": "credit_denied", "text": null });
    on_deal(&router, &of_ana, lost, "lose", lose).await;

    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let context = customers_context(&app, &auth);
    for name in ["rg.pdf", "sumiu.pdf"] {
        sqlx::query(
            "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, \
             storage_key, content_type, size_bytes, sender_member_id, created_at, updated_at) \
             VALUES ($1, $2, $3, 'identity', $4, 'contact-documents/' || $4, 'application/pdf', 2, $5, now(), now())",
        )
        .bind(Uuid::now_v7())
        .bind(agency_id)
        .bind(buyer)
        .bind(name)
        .bind(bia_id)
        .execute(&pool)
        .await
        .unwrap();
    }
    let kept = context.storage.put(
        agency_id,
        "contact-documents/rg.pdf",
        b"rg".to_vec(),
        "application/pdf",
    );
    kept.await.unwrap();
    let since = "UPDATE customers.deals SET simple_stage_since = '2026-12-01 12:00Z'";
    sqlx::query(since).execute(&pool).await.unwrap();
    let mine = preview(&router, &of_bia, "").await;
    leave(&app, agency_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    let copies = customers::departure_copies(&context);
    copies.handle(clock::now()).await.unwrap();
    let arrivals = customers::departure_arrivals(&context);
    arrivals.handle(clock::now()).await.unwrap();
    let count = async |sql: &str| -> i64 {
        let query = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_string()));
        query.fetch_one(&pool).await.unwrap()
    };
    let waiting = "SELECT count(*) FROM customers.departure_packages WHERE content IS NOT NULL";
    assert_eq!(count(waiting).await, 2, "without an account, they wait");

    let own_id = Uuid::now_v7();
    for sql in [
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         SELECT $1, 'Conta Inventada', 'individual', 'cpf', '11144477735', now(), now() WHERE $2::uuid IS NOT NULL",
        "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'owner', 'individual', now(), now())",
    ] {
        let run = sqlx::query(sql).bind(own_id).bind(bia.user_id);
        run.execute(&pool).await.unwrap();
    }
    let of_bia = bia.sign_in(&router).await;
    let already_there = register(&router, &of_bia, "Quem já estava", None).await;
    patch(&of_bia, already_there, cpf).await;
    let (one, other) = tokio::join!(arrivals.handle(clock::now()), arrivals.handle(clock::now()));
    one.unwrap();
    other.unwrap();
    arrivals.handle(clock::now()).await.unwrap();

    let arrived: Vec<(Uuid, String, Option<Uuid>, Vec<String>)> = sqlx::query_as(
        "SELECT c.id, c.name, a.repeated_document_of, a.missing_files FROM customers.arrivals a \
         JOIN customers.contacts c ON c.id = a.contact_id WHERE a.workspace_id = $1 ORDER BY c.name",
    )
    .bind(own_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let [(buyer_there, _, None, missing), (_, name, Some(same), _)] = &arrived[..] else {
        panic!("{arrived:?}");
    };
    assert_eq!(
        (name.as_str(), *same),
        ("Parceiro Inventado", already_there)
    );
    assert_eq!(*missing, ["sumiu.pdf"]);
    let with_cpf = "SELECT count(*) FROM customers.contacts WHERE document = '52998224725'";
    assert_eq!(
        count(with_cpf).await,
        2,
        "the one of the agency and the one already there"
    );
    let deals: Vec<(Uuid, String, String, Option<String>, i64)> = sqlx::query_as(
        "SELECT d.id, d.property_title, s.kind, d.loss_reason, (SELECT count(*) FROM customers.deal_parties p \
         WHERE p.deal_id = d.id) FROM customers.deals d JOIN customers.stages s ON s.id = d.stage_id \
         WHERE d.workspace_id = $1 ORDER BY d.property_title",
    )
    .bind(own_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let read = deals.iter().map(|(_, title, kind, reason, people)| {
        (title.as_str(), kind.as_str(), reason.as_deref(), *people)
    });
    let read: Vec<_> = read.collect();
    assert_eq!(
        read,
        [
            ("Casa-Dupla", "open", None, 2),
            ("Casa-Perdida", "lost", None, 1)
        ]
    );
    let dated = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM customers.deals WHERE workspace_id = $1 \
         AND simple_stage_since = '2026-12-01 12:00Z'",
    );
    assert_eq!(dated.bind(own_id).fetch_one(&pool).await.unwrap(), 2);
    for uri in [
        format!("/api/contacts/{buyer_there}"),
        format!("/api/contacts/{buyer_there}/timeline"),
        format!("/api/deals/{}", deals[0].0),
        format!("/api/deals/{}", deals[1].0),
        format!("/api/deals/{}/timeline", deals[1].0),
    ] {
        let (status, answer) = get_as(&router, &of_bia, &uri).await;
        assert_eq!(status, StatusCode::OK, "{uri} {answer}");
        assert!(!answer.to_string().contains("credit_denied"), "{answer}");
    }
    let uri = format!("/api/deals/{}/timeline?type=proposal", deals[1].0);
    let (_, brought) = get_as(&router, &of_bia, &uri).await;
    assert_eq!(brought["data"][0]["text"], "Proposta-Bia", "{brought}");
    assert_eq!(brought["data"][0]["proposal"]["status"], "accepted");
    let partner_there = arrived[1].0;
    let card = async |id: Uuid| -> Value {
        let (status, answer) =
            get_as(&router, &of_bia, &format!("/api/contacts/{id}/arrival")).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert!(
            !answer.to_string().contains(&agency_id.to_string()),
            "{answer}"
        );
        answer["data"].clone()
    };
    let of_buyer = card(*buyer_there).await;
    assert_eq!(of_buyer["changes"][0]["block"], "whatsapp", "{of_buyer}");
    assert_eq!(of_buyer["missing_files"], json!(["sumiu.pdf"]));
    assert_eq!(of_buyer["missing_files_count"], 1);
    let in_history: Vec<String> = sqlx::query_scalar(
        "SELECT body FROM customers.activities WHERE contact_id = $1 AND body LIKE '%arquivo%'",
    )
    .bind(*buyer_there)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(in_history, ["Um arquivo não foi encontrado"]);
    assert_eq!(of_buyer["same_document_as"], Value::Null);
    let of_partner = card(partner_there).await;
    assert_eq!(
        of_partner["same_document_as"],
        json!({ "id": already_there, "name": "Quem já estava" })
    );
    assert_eq!(card(already_there).await, Value::Null);
    let pending = async || {
        let (_, answer) = get_as(&router, &of_bia, "/api/contacts?arrival=pending").await;
        answer["meta"]["total"].as_u64().unwrap()
    };
    assert_eq!(pending().await, 2);
    for (step, left) in [("told", 2), ("told", 2), ("reviewed", 1)] {
        let uri = format!("/api/contacts/{partner_there}/arrival/{step}");
        let (status, answer) = call(&router, &of_bia, "POST", &uri, Value::Null).await;
        assert_eq!(status, 204, "{answer}");
        assert_eq!(pending().await, left);
    }

    let encryption = Encryption::from_hex(&"01".repeat(32)).unwrap();
    let rg_of = async |id: Uuid| -> Vec<u8> {
        let query = sqlx::query_scalar("SELECT rg FROM customers.contacts WHERE id = $1").bind(id);
        query.fetch_one(&pool).await.unwrap()
    };
    let context_of = format!("customers.rg:{buyer_there}");
    let there = encryption.decrypt(&context_of, &rg_of(*buyer_there).await);
    assert_eq!(there.unwrap(), "1234567");
    assert!(
        encryption
            .decrypt(&context_of, &rg_of(buyer).await)
            .is_err()
    );
    let key: String = sqlx::query_scalar(
        "SELECT storage_key FROM customers.contact_documents WHERE workspace_id = $1",
    )
    .bind(own_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let file = context.storage.read(own_id, &key).await.unwrap();
    assert_eq!(file, Some(b"rg".to_vec()));

    for emptied in [
        "SELECT count(*) FROM customers.departure_package_fields",
        "SELECT count(*) FROM customers.departure_package_files",
        "SELECT count(*) FROM customers.departure_package_deals WHERE content IS NOT NULL",
        waiting,
    ] {
        assert_eq!(count(emptied).await, 0, "{emptied}");
    }
    let events: Vec<String> = sqlx::query_scalar(
        "SELECT payload::text FROM kernel.outbox WHERE payload::text LIKE '%\"arrival\"%'",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(events.len(), 2, "{events:?}");
    let agency_id = agency_id.to_string();
    for private in [agency_id.as_str(), "Inventad", "1234567"] {
        assert!(
            !events.iter().any(|event| event.contains(private)),
            "{events:?}"
        );
    }

    // A restore of a backup from before the arrival, where the individual account has nobody.
    for sql in [
        "DELETE FROM customers.arrivals WHERE package_id = (SELECT id FROM customers.departure_packages WHERE contact_id = $1)",
        "DELETE FROM customers.departure_packages WHERE contact_id = $1",
    ] {
        sqlx::query(sql).bind(buyer).execute(&pool).await.unwrap();
    }
    copies.handle(clock::now()).await.unwrap();
    arrivals.handle(clock::now()).await.unwrap();
    let numbers: Vec<String> = sqlx::query_scalar(
        "SELECT whatsapp FROM customers.contacts WHERE workspace_id = $1 AND name = 'Compradora Inventada'",
    )
    .bind(own_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        numbers, ["+5562987654321"; 2],
        "never the one of the agency"
    );
}

#[sqlx::test(migrations = false)]
async fn who_waits_without_an_account_is_told_without_names_and_keeps_all_after_creating_one(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (agency_id, [_, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let bia_id = member_of(&pool, &bia).await;
    let ana = register(&router, &of_bia, "Cliente Inventada", Some("me")).await;
    let departure_id = Uuid::now_v7();
    for sql in [
        "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
         SELECT $1, $2, $3, $4, $3, now() - interval '83 days' WHERE $5 IS NOT NULL",
        "INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) \
         SELECT $2, $1, $5, now() - interval '83 days' WHERE num_nonnulls($3, $4) = 2",
        "INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, content, checked_at) \
         SELECT $1, $2, $1, $5, '\\x01', now() WHERE num_nonnulls($3, $4) = 2",
        "INSERT INTO customers.departure_package_fields (workspace_id, package_id, block, value) \
         SELECT $2, $1, block, '\\x01' FROM unnest(ARRAY['name', 'rg']) block WHERE num_nonnulls($3, $4, $5) = 3",
    ] {
        sqlx::query(sql)
            .bind(departure_id)
            .bind(agency_id)
            .bind(bia_id)
            .bind(bia.user_id)
            .bind(ana)
            .execute(&pool)
            .await
            .unwrap();
    }
    let emails = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(app.clone(), emails.clone(), Arc::default());
    let mailer = EmailWaitingMailer {
        pool: app.clone(),
        email_gateway: emails.clone(),
        web_url: "https://imobflix.example".into(),
        alert_email: Some("alerta@example.com".into()),
    };
    let waits = customers::departure_waits(&customers_context(&app, &auth), Arc::new(mailer));
    let day = |days: u64| {
        let midnight = clock::next_business_day_start(clock::now());
        midnight + Duration::from_secs((days * 24 + 9) * 3600)
    };
    waits.handle(day(0)).await.unwrap();
    let sent = emails.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, bia.email);
    assert!(sent[0].takes_replies);
    let text = &sent[0].text;
    assert!(
        text.contains("1 cliente que você trouxe espera por você"),
        "{text}"
    );
    assert!(
        text.contains("https://imobflix.example/criar-conta?tipo=individual\n"),
        "{text}"
    );
    for hidden in ["Cliente Inventada", "Imobiliária Inventada"] {
        assert!(!text.contains(hidden), "{text}");
    }

    let erased = async || -> bool {
        sqlx::query_scalar(
            "SELECT documents_erased_on IS NOT NULL FROM customers.departure_packages",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let own_id = Uuid::now_v7();
    for sql in [
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         SELECT $1, 'Conta Inventada', 'individual', 'cpf', '11144477735', now(), now() WHERE $2::uuid IS NOT NULL",
        "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'owner', 'individual', now(), now())",
    ] {
        let run = sqlx::query(sql).bind(own_id).bind(bia.user_id);
        run.execute(&pool).await.unwrap();
    }
    waits.handle(day(40)).await.unwrap();
    assert!(!erased().await, "the arrival is still being tried");
    sqlx::query("DELETE FROM auth.members WHERE workspace_id = $1")
        .bind(own_id)
        .execute(&pool)
        .await
        .unwrap();
    waits.handle(day(40)).await.unwrap();
    assert!(erased().await);
    assert_eq!(emails.sent().len(), 1);

    emails.refuse(true);
    let waiting = customers::WaitingEmail {
        id: Uuid::now_v7(),
        user_id: Uuid::now_v7(),
        customers: 2,
        has_properties: false,
        last_day: clock::business_date(clock::now()),
    };
    let mailer = EmailWaitingMailer {
        pool: app.clone(),
        email_gateway: emails.clone(),
        web_url: String::new(),
        alert_email: None,
    };
    assert!(mailer.send(&waiting).await.is_err(), "nobody has this id");
    assert!(mailer.alert(1).await.is_err(), "there is no address");
}

#[sqlx::test(migrations = false)]
async fn who_left_is_told_of_every_customer_who_waits_and_again_when_a_held_one_leaves(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (agency_id, [_, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let bia_id = member_of(&pool, &bia).await;
    let first = register(&router, &of_bia, "Cliente Inventada", Some("me")).await;
    register(&router, &of_bia, "Outro Inventado", Some("me")).await;
    let mine = preview(&router, &of_bia, "").await;
    leave(&app, agency_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    // Neither has a document. One was still held in the agency.
    let left = "UPDATE customers.departure_contacts SET left_at = $2 WHERE contact_id = $1";
    let held = sqlx::query(left)
        .bind(first)
        .bind(None::<time::OffsetDateTime>);
    held.execute(&pool).await.unwrap();

    let emails = Arc::new(InMemoryEmailGateway::default());
    let auth = auth_context(app.clone(), emails.clone(), Arc::default());
    let mailer = EmailWaitingMailer {
        pool: app.clone(),
        email_gateway: emails.clone(),
        web_url: "https://imobflix.example".into(),
        alert_email: None,
    };
    let notices = customers::departure_notices(&customers_context(&app, &auth), Arc::new(mailer));
    let now = clock::now();
    emails.refuse(true);
    notices.handle(now).await.unwrap();
    emails.refuse(false);
    notices.handle(now).await.unwrap();
    assert_eq!(emails.sent().len(), 0, "not time to try again");
    let later = now + Duration::from_secs(3600);
    let (one, other) = tokio::join!(notices.handle(later), notices.handle(later));
    one.unwrap();
    other.unwrap();
    let sent = emails.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, bia.email);
    assert_eq!(sent[0].subject, "Sua saída da imobiliária: falta um passo");
    assert_eq!(
        sent[0].text,
        "Você saiu de uma imobiliária, e 1 cliente que você trouxe espera por você no Imobflix.\n\n\
         Para receber, crie a sua conta individual. É grátis:\nhttps://imobflix.example/criar-conta?tipo=individual\n\n\
         O Imobflix nunca pede sua senha ou código por e-mail.\n"
    );

    // Accepted by the provider, and the answer was lost.
    sqlx::query("UPDATE customers.departures SET told_at = NULL, next_tell_at = NULL")
        .execute(&pool)
        .await
        .unwrap();
    notices.handle(later).await.unwrap();
    let sent = emails.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!((sent[1].id, &sent[1].text), (sent[0].id, &sent[0].text));

    // The same day, during that round and after it counted.
    let released = later - Duration::from_secs(60);
    let release = sqlx::query(left).bind(first).bind(released);
    release.execute(&pool).await.unwrap();
    for _ in 0..2 {
        let next = later + Duration::from_secs(3600);
        notices.handle(next).await.unwrap();
    }
    let sent = emails.sent();
    assert_eq!(sent.len(), 3);
    assert!(sent[2].text.contains("2 clientes que você trouxe esperam"));
    assert_ne!(sent[2].id, sent[1].id);
}

fn with_proposals(app: &PgPool) -> Router {
    let config = AuthConfig {
        proposals_enabled: true,
        ..auth_config()
    };
    crate::tests::properties::configured(app, config)
}

async fn proposed(router: &Router, session: &str, deal: Uuid, text: &str) -> Uuid {
    let body = json!({
        "deal_id": deal, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z", "text": text,
        "amount_cents": 7_654_321, "proposal": { "made_by": "buyer", "valid_until": "2099-01-10" },
    });
    create(router, session, "/api/activities", body).await
}

async fn answer(router: &Router, session: &str, proposal: Uuid, status: &str) {
    let body = json!({ "action_id": Uuid::now_v7(), "version": 1, "status": status });
    let uri = format!("/api/activities/{proposal}/answer");
    let (status, answer) = call(router, session, "POST", &uri, body).await;
    assert_eq!(status, 200, "{answer}");
}

/// Bia out of the agency, with a proposal of hers in each deal. Returns the session of the owner.
async fn leave_holding(
    pool: &PgPool,
    (router, app): (&Router, &PgPool),
    (workspace_id, [ana, bia, _]): (Uuid, &[Person; 3]),
    sales: &[Uuid],
) -> String {
    let [of_ana, of_bia] = [ana.sign_in(router).await, bia.sign_in(router).await];
    for sale in sales {
        let proposal = json!({
            "deal_id": sale, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z", "text": "x",
        });
        create(router, &of_bia, "/api/activities", proposal).await;
    }
    let mine = preview(router, &of_bia, "").await;
    let bia_id = member_of(pool, bia).await;
    leave(app, workspace_id, bia, bia_id, version(&mine))
        .await
        .unwrap();
    of_ana
}

#[sqlx::test(migrations = false)]
async fn the_departure_records_the_deals_of_a_commission_and_of_a_contest(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = with_proposals(&app);
    let (workspace_id, people) = agency(&pool).await;
    let [ana, bia, caio] = &people;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let [bia_id, caio_id] = [member_of(&pool, bia).await, member_of(&pool, caio).await];
    let sale = async |contact: Uuid, title: &str| {
        let body = json!({ "contact_id": contact, "property_title": title });
        create(&router, &of_bia, "/api/deals", body).await
    };
    let hand_to_caio = async |deal: Uuid| {
        let uri = format!("/api/deals/{deal}");
        let body = json!({ "assignee_ids": [caio_id] });
        let body = with_version(&router, &of_ana, &uri, body).await;
        let (status, answer) = call(&router, &of_ana, "PATCH", &uri, body).await;
        assert_eq!(status, 200, "{answer}");
    };
    let goes = register(&router, &of_bia, "Cliente que vai", Some("me")).await;
    let held = register(&router, &of_bia, "Cliente retido", Some("me")).await;
    let agencys = register(&router, &of_ana, "Cliente da imobiliária", Some("agency")).await;
    let uri = format!("/api/contacts/{agencys}");
    let give = with_version(&router, &of_ana, &uri, json!({ "assignee_id": bia_id })).await;
    let (status, given) = call(&router, &of_ana, "PUT", &format!("{uri}/assignee"), give).await;
    assert_eq!(status, 200, "{given}");

    sale(goes, "Casa 1 que vai").await;
    let contestable = sale(goes, "Casa 2 contestável").await;
    let lost = sale(goes, "Casa 3 perdida por quem sai").await;
    let of_caio = sale(goes, "Casa 4 do Caio").await;
    sale(agencys, "Casa 5 da imobiliária").await;
    let waiting = sale(held, "Casa 6 retida").await;
    let with_a_state = sale(held, "Casa 7 retida").await;
    let [new, documentation] = stages_of(&router, &of_ana).await;
    for (session, stage) in [(&of_bia, documentation), (&of_ana, new)] {
        let place = json!({ "stage_id": stage, "place": "first" });
        on_deal(&router, session, contestable, "place", place).await;
    }
    on_deal(
        &router,
        &of_bia,
        lost,
        "lose",
        json!({ "reason": "gave_up" }),
    )
    .await;
    let proposal = json!({
        "deal_id": waiting, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z", "text": "x",
    });
    create(&router, &of_bia, "/api/activities", proposal).await;
    // Neither the state nor who gave it changes the hold.
    let refused = proposed(&router, &of_bia, with_a_state, "x").await;
    answer(&router, &of_ana, refused, "refused").await;
    for deal in [of_caio, waiting, with_a_state] {
        hand_to_caio(deal).await;
    }
    leave_holding(&pool, (&router, &app), (workspace_id, &people), &[]).await;

    let recorded = "SELECT string_agg(concat_ws(' ', left(property_title, 6), takes_commission, was_seen, \
        contestable_as), ', ' ORDER BY property_title) FROM customers.departure_settlements";
    let expected = [
        "Casa 1 t t",
        "Casa 2 t t left_documentation",
        "Casa 5 t t",
        "Casa 6 t f",
        "Casa 7 t f",
    ];
    assert_eq!(text(&pool, recorded).await, expected.join(", "));
}

const HOLDS: &str = "SELECT string_agg(d.property_title || ' ' || l.status || ' ' || coalesce(l.ended_as, '-') || ' ' \
    || (d.transferred_at IS NOT NULL), ', ' ORDER BY d.property_title) \
    FROM customers.departure_deals l JOIN customers.deals d ON d.id = l.deal_id";
const WHO_LEFT: &str = "SELECT string_agg(c.name || ' ' || (l.left_at IS NOT NULL) || ' ' || (c.transferred_at IS NOT NULL), \
    ', ' ORDER BY c.name) FROM customers.departure_contacts l JOIN customers.contacts c ON c.id = l.contact_id";

#[sqlx::test(migrations = false)]
async fn a_held_customer_leaves_with_the_last_deal_and_the_one_of_the_agency_never(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let [of_ana, of_bia] = [
        people[0].sign_in(&router).await,
        people[1].sign_in(&router).await,
    ];
    let sale = async |session: &str, contact: Uuid, title: &str| {
        let body = json!({ "contact_id": contact, "property_title": title });
        create(&router, session, "/api/deals", body).await
    };
    let held = register(&router, &of_bia, "Cliente retido", Some("me")).await;
    let agencys = register(&router, &of_ana, "Cliente da imobiliária", Some("agency")).await;
    let bia_id = member_of(&pool, &people[1]).await;
    let uri = format!("/api/contacts/{agencys}");
    let give = with_version(&router, &of_ana, &uri, json!({ "assignee_id": bia_id })).await;
    let (status, answer) = call(&router, &of_ana, "PUT", &format!("{uri}/assignee"), give).await;
    assert_eq!(status, 200, "{answer}");
    let one = sale(&of_bia, held, "Casa um").await;
    let two = sale(&of_bia, held, "Casa dois").await;
    let other = sale(&of_bia, agencys, "Casa da imobiliária").await;
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &[one, two, other]).await;

    let [_, documentation] = stages_of(&router, &of_ana).await;
    let place = json!({ "stage_id": documentation, "place": "first" });
    on_deal(&router, &of_ana, one, "place", place).await;
    let hold_of = async |deal: Uuid| {
        let (_, read) = get_as(&router, &of_ana, &format!("/api/deals/{deal}")).await;
        let hold = &read["data"]["hold"];
        json!([
            hold["customer_leaves"],
            hold["deal_leaves"],
            hold["leaving_contact_ids"]
        ])
    };
    for (deal, deal_leaves) in [(one, true), (two, true), (other, false)] {
        assert_eq!(hold_of(deal).await, json!([false, deal_leaves, []]));
    }
    let until = clock::business_date(clock::now()) + time::Duration::days(90);
    let until = json!(until.to_string());
    let (_, record) = get_as(&router, &of_ana, &format!("/api/contacts/{held}")).await;
    let expected = json!({ "until": until, "broker_name": "Pessoa Inventada" });
    assert_eq!(record["data"]["hold"], expected);
    let (_, record) = get_as(&router, &of_ana, &format!("/api/contacts/{agencys}")).await;
    assert_eq!(record["data"]["hold"], Value::Null);
    let (_, listed) = get_as(&router, &of_ana, "/api/deals").await;
    let cards = listed["data"].as_array().unwrap();
    assert_eq!(cards.len(), 3);
    assert!(cards.iter().all(|card| card["held_until"] == until));
    assert!(cards.iter().all(|card| card.get("contact_role").is_none()));
    let (_, listed) = get_as(&router, &of_ana, &format!("/api/deals?contact_id={held}")).await;
    assert_eq!(listed["meta"]["total"], 2, "{listed}");
    for card in listed["data"].as_array().unwrap() {
        assert_eq!(card["held_until"], until);
        let uri = format!("/api/deals/{}", card["id"].as_str().unwrap());
        let (_, read) = get_as(&router, &of_ana, &uri).await;
        assert_eq!(card["contact_role"], "buyer", "{card}");
        assert_eq!(card["contact_role"], read["data"]["parties"][0]["role"]);
    }
    let lose = json!({ "reason": "gave_up" });
    let confirmed = json!({ "reason": "gave_up", "confirms_deal_leaves": true });
    let read_before = format!("/api/deals/{two}");
    let read_before = with_version(&router, &of_ana, &read_before, confirmed.clone()).await;
    let field = json!("confirms_deal_leaves");
    let uri = format!("/api/deals/{one}");
    let before = snapshot(&pool).await;
    let body = with_version(&router, &of_ana, &uri, lose.clone()).await;
    for action in ["lose", "release"] {
        let uri = format!("{uri}/{action}");
        let (status, answer) = call(&router, &of_ana, "POST", &uri, body.clone()).await;
        let refused = (status, &answer["error"]["field"]);
        assert_eq!(refused, (422, &field), "{answer}");
    }
    assert_eq!(snapshot(&pool).await, before);
    on_deal(&router, &of_ana, one, "lose", confirmed.clone()).await;
    on_deal(&router, &of_ana, other, "lose", lose.clone()).await;
    let expected =
        "Casa da imobiliária stayed lost false, Casa dois held - false, Casa um left lost true";
    assert_eq!(text(&pool, HOLDS).await, expected);
    assert_eq!(text(&pool, WHO_LEFT).await, "Cliente retido false false");
    assert_eq!(hold_of(two).await, json!([true, true, [held]]));
    assert_eq!(hold_of(other).await, json!([null, null, null]));
    for (path, id, expected) in [
        ("contacts", held, 200),
        ("contacts", agencys, 200),
        ("deals", one, 404),
        ("deals", other, 200),
    ] {
        let (status, _) = get_as(&router, &of_ana, &format!("/api/{path}/{id}")).await;
        assert_eq!(status, expected, "{path} {id}");
    }

    let uri = format!("/api/deals/{two}");
    let before = snapshot(&pool).await;
    // The page of the second one was read before the first one ended.
    let only_the_customer = json!({ "reason": "gave_up", "confirms_customer_leaves": true });
    let only_the_customer = with_version(&router, &of_ana, &uri, only_the_customer).await;
    assert_eq!(read_before["version"], only_the_customer["version"]);
    for (body, field) in [
        (read_before, "confirms_customer_leaves"),
        (only_the_customer, "confirms_deal_leaves"),
    ] {
        let (status, answer) = call(&router, &of_ana, "POST", &format!("{uri}/lose"), body).await;
        let refused = (status, &answer["error"]["field"]);
        assert_eq!(refused, (422, &json!(field)), "{answer}");
    }
    assert_eq!(snapshot(&pool).await, before);
    let both = json!({
        "reason": "gave_up", "confirms_deal_leaves": true, "confirms_customer_leaves": true,
    });
    on_deal(&router, &of_ana, two, "lose", both).await;
    assert_eq!(text(&pool, WHO_LEFT).await, "Cliente retido true true");
    let (status, _) = get_as(&router, &of_ana, &format!("/api/contacts/{held}")).await;
    assert_eq!(status, 404);
    let audit = "SELECT string_agg(payload::text, ' ') FROM kernel.outbox \
        WHERE payload::text LIKE '%departure%' AND payload::text LIKE '%\"left\"%'";
    let audit = text(&pool, audit).await;
    for id in [held, one, two] {
        assert!(audit.contains(&id.to_string()), "{audit}");
    }
    assert!(!audit.contains(&other.to_string()), "{audit}");
}

#[sqlx::test(migrations = false)]
async fn closing_takes_a_customer_and_never_the_deal(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let [ana, bia, _] = &people;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let bia_id = member_of(&pool, bia).await;
    let brought = closing_questions::complete(&router, &of_bia, "52998224725").await;
    let agencys = closing_questions::complete(&router, &of_bia, "11144477735").await;
    let turned = "UPDATE customers.contacts SET ownership = 'agency', owner_member_id = NULL WHERE id = $1 \
        AND assignee_member_id = $2";
    let turned = sqlx::query(turned).bind(agencys).bind(bia_id);
    assert_eq!(turned.execute(&pool).await.unwrap().rows_affected(), 1);
    let sale = async |main: Uuid, other: Uuid| {
        let deal = closing_questions::sale_of(&router, &of_bia, main).await;
        let uri = format!("/api/deals/{deal}");
        let parties = json!({ "parties": [
            { "contact_id": main, "role": "buyer" }, { "contact_id": other, "role": "co_buyer" },
        ] });
        let parties = with_version(&router, &of_bia, &uri, parties).await;
        let (status, answer) = call(&router, &of_bia, "PATCH", &uri, parties).await;
        assert_eq!(status, 200, "{answer}");
        deal
    };
    let of_agency = sale(agencys, brought).await;
    let of_broker = sale(brought, agencys).await;
    let account = (workspace_id, &people);
    let sales = [of_agency, of_broker];
    leave_holding(&pool, (&router, &app), account, &sales).await;
    let deal = async |deal: Uuid| {
        let (status, read) = get_as(&router, &of_ana, &format!("/api/deals/{deal}")).await;
        assert_eq!(status, StatusCode::OK, "{read}");
        read["data"].clone()
    };
    let hold = async |id: Uuid| {
        let hold = deal(id).await["hold"].clone();
        json!([
            hold["customer_leaves"],
            hold["deal_leaves"],
            hold["leaving_contact_ids"]
        ])
    };
    assert_eq!(hold(of_broker).await, json!([false, true, []]));

    let body = json!({
        "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-01-10",
    });
    on_deal(&router, &of_ana, of_broker, "close", body.clone()).await;
    assert_eq!(hold(of_agency).await, json!([true, false, [brought]]));
    let uri = format!("/api/deals/{of_agency}");
    let lose = with_version(&router, &of_ana, &uri, json!({ "reason": "gave_up" })).await;
    let (status, answer) = call(&router, &of_ana, "POST", &format!("{uri}/lose"), lose).await;
    let field = &answer["error"]["field"];
    assert_eq!(
        (status, field),
        (422, &json!("confirms_customer_leaves")),
        "{answer}"
    );
    let confirmed = json!({ "reason": "gave_up", "confirms_customer_leaves": true });
    on_deal(&router, &of_ana, of_agency, "lose", confirmed).await;

    assert_eq!(text(&pool, WHO_LEFT).await, "Cliente true true");
    let today = json!(clock::business_date(clock::now()).to_string());
    for id in sales {
        for party in deal(id).await["parties"].as_array().unwrap() {
            let left = party["contact_id"] == json!(brought);
            let expected = if left { &today } else { &Value::Null };
            assert_eq!(&party["left_on"], expected, "{party}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn nobody_leaves_without_the_acceptance_that_gives_the_term(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, [_, bia, caio]) = agency(&pool).await;
    let of_bia = bia.sign_in(&router).await;
    let of_caio = caio.sign_in(&router).await;
    let held = register(&router, &of_bia, "Cliente retido", Some("me")).await;
    let sale = closing_questions::sale_of(&router, &of_bia, held).await;
    let proposal = json!({
        "deal_id": sale, "kind": "proposal", "occurred_at": "2026-12-20T12:00:00Z", "text": "x",
    });
    create(&router, &of_bia, "/api/activities", proposal).await;
    sqlx::query("DELETE FROM auth.rule_acceptances")
        .execute(&pool)
        .await
        .unwrap();

    let mine = preview(&router, &of_bia, "").await;
    assert_eq!(
        (&mine["hold_days"], &mine["held_until"]),
        (&Value::Null, &Value::Null)
    );
    let before = snapshot(&pool).await;
    let bia_id = member_of(&pool, &bia).await;
    let others = preview(&router, &of_caio, "").await;
    let caio_id = member_of(&pool, &caio).await;
    for (person, member_id, preview) in [(&bia, bia_id, &mine), (&caio, caio_id, &others)] {
        let refused = leave(&app, workspace_id, person, member_id, version(preview)).await;
        assert!(
            matches!(refused, Err(UseCaseError::Refused(_))),
            "{refused:?}"
        );
    }
    assert_eq!(snapshot(&pool).await, before);
    let departures = "SELECT count(*)::text FROM customers.departures";
    assert_eq!(text(&pool, departures).await, "0");
}

#[sqlx::test(migrations = false)]
async fn a_hold_ends_the_day_after_the_term_and_a_deal_closed_in_time_stays(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_bia = people[1].sign_in(&router).await;
    let mut sales = Vec::new();
    for number in ["52998224725", "11144477735"] {
        let contact = closing_questions::complete(&router, &of_bia, number).await;
        sales.push(closing_questions::sale_of(&router, &of_bia, contact).await);
    }
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &sales).await;
    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let holds = customers::departure_holds(&customers_context(&app, &auth));
    let on_day = |days: u64| clock::now() + Duration::from_secs(days * 24 * 3600);
    let statuses = "SELECT string_agg(status || ' ' || coalesce(ended_as, '-'), ', ' ORDER BY status) \
        FROM customers.departure_deals";

    holds.handle(on_day(90)).await.unwrap();
    assert_eq!(text(&pool, statuses).await, "held -, held -");
    let [in_time, late] = sales[..] else {
        panic!("two deals");
    };
    let last_day = async |sale: Uuid, days: i32| {
        sqlx::query("UPDATE customers.departure_deals SET held_until = (now() AT TIME ZONE 'America/Sao_Paulo')::date + $2 WHERE deal_id = $1")
            .bind(sale)
            .bind(days)
            .execute(&pool)
            .await
            .unwrap();
    };
    last_day(in_time, 0).await;
    let mut body = json!({
        "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-01-10",
    });
    let uri = format!("/api/deals/{in_time}");
    let unread = with_version(&router, &of_ana, &uri, body.clone()).await;
    let (status, answer) = call(&router, &of_ana, "POST", &format!("{uri}/close"), unread).await;
    let field = json!("confirms_customer_leaves");
    assert_eq!(
        (status, &answer["error"]["field"]),
        (422, &field),
        "{answer}"
    );
    assert_eq!(text(&pool, statuses).await, "held -, held -");
    body["confirms_customer_leaves"] = json!(true);
    on_deal(&router, &of_ana, in_time, "close", body.clone()).await;
    last_day(late, -1).await;
    let uri = format!("/api/deals/{late}");
    let body = with_version(&router, &of_ana, &uri, body).await;
    let (status, answer) = call(&router, &of_ana, "POST", &format!("{uri}/close"), body).await;
    assert_eq!(status, 409, "{answer}");

    let (one, other) = tokio::join!(holds.handle(clock::now()), holds.handle(clock::now()));
    one.unwrap();
    other.unwrap();
    assert_eq!(text(&pool, statuses).await, "closed closed, left expired");
    let left =
        "SELECT count(*) FILTER (WHERE transferred_at IS NOT NULL)::text FROM customers.contacts";
    assert_eq!(text(&pool, left).await, "2");
    let told = "SELECT count(*)::text FROM kernel.outbox WHERE payload::text LIKE '%departure%' \
        AND payload::text LIKE '%\"left\"%'";
    assert_eq!(text(&pool, told).await, "2");
    for (sale, expected) in [(in_time, 200), (late, 404)] {
        let (status, _) = get_as(&router, &of_ana, &format!("/api/deals/{sale}")).await;
        assert_eq!(status, expected);
    }

    let [stage, _] = stages_of(&router, &of_ana).await;
    let reopen = json!({ "stage_id": stage, "reason": "Voltou atrás" });
    on_deal(&router, &of_ana, in_time, "reopen", reopen).await;
    holds.handle(on_day(200)).await.unwrap();
    assert_eq!(text(&pool, statuses).await, "closed closed, left expired");
    let (status, _) = get_as(&router, &of_ana, &format!("/api/deals/{in_time}")).await;
    assert_eq!(status, 200);
}

fn closed_in_time() -> Value {
    json!({
        "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-01-10",
        "confirms_customer_leaves": true,
    })
}

async fn hold_until(pool: &PgPool, departure: Uuid, deal: Uuid, days: i32) {
    let changed = sqlx::query(
        "UPDATE customers.departure_deals SET held_until = (now() AT TIME ZONE 'America/Sao_Paulo')::date + $3 \
         WHERE departure_id = $1 AND deal_id = $2",
    )
    .bind(departure)
    .bind(deal)
    .bind(days)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(changed.rows_affected(), 1);
}

/// While both wait, only one is past the lock of the customer. Without it, both would reach the
/// outbox, each with the other deal still held, and the customer would never leave.
#[sqlx::test(migrations = false)]
async fn a_customer_leaves_when_their_two_deals_end_at_the_same_time(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_bia = people[1].sign_in(&router).await;
    let held = register(&router, &of_bia, "Cliente retido", Some("me")).await;
    let one = closing_questions::sale_of(&router, &of_bia, held).await;
    let other = closing_questions::sale_of(&router, &of_bia, held).await;
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &[one, other]).await;
    let release = async |deal: Uuid| {
        let uri = format!("/api/deals/{deal}");
        let body = json!({ "confirms_customer_leaves": true, "confirms_deal_leaves": true });
        let body = with_version(&router, &of_ana, &uri, body).await;
        call(&router, &of_ana, "POST", &format!("{uri}/release"), body).await
    };

    let mut outbox = pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE kernel.outbox IN SHARE MODE")
        .execute(&mut *outbox)
        .await
        .unwrap();
    let unlock = async {
        wait_for_locks(&pool, 2).await;
        let writing = text(&pool, WAITING_FOR_A_TABLE).await;
        outbox.commit().await.unwrap();
        writing
    };
    let (first, second, writing) = tokio::join!(release(one), release(other), unlock);
    assert_eq!([first.0, second.0], [204, 204], "{} {}", first.1, second.1);
    assert_eq!(writing, "1");
    assert_eq!(text(&pool, WHO_LEFT).await, "Cliente retido true true");
}

/// Both wait for the customer, and the first in line decides.
#[sqlx::test(migrations = false)]
async fn a_closing_and_the_end_of_the_term_at_the_same_instant_have_one_result(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_bia = people[1].sign_in(&router).await;
    let mut held = Vec::new();
    for number in ["52998224725", "11144477735"] {
        let contact = closing_questions::complete(&router, &of_bia, number).await;
        let sale = closing_questions::sale_of(&router, &of_bia, contact).await;
        held.push((contact, sale));
    }
    let sales = [held[0].1, held[1].1];
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &sales).await;
    let departure = "SELECT id::text FROM customers.departures";
    let departure = text(&pool, departure).await.parse().unwrap();
    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let holds = customers::departure_holds(&customers_context(&app, &auth));
    let tomorrow = clock::now() + Duration::from_secs(24 * 3600);

    for ((contact, sale), closes_first) in held.into_iter().zip([true, false]) {
        hold_until(&pool, departure, sale, 0).await;
        let uri = format!("/api/deals/{sale}");
        let body = with_version(&router, &of_ana, &uri, closed_in_time()).await;
        let mut customer = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM customers.contacts WHERE id = $1 FOR UPDATE")
            .bind(contact)
            .execute(&mut *customer)
            .await
            .unwrap();
        let close = async {
            wait_for_locks(&pool, i64::from(!closes_first)).await;
            call(&router, &of_ana, "POST", &format!("{uri}/close"), body).await
        };
        let expire = async {
            wait_for_locks(&pool, i64::from(closes_first)).await;
            holds.handle(tomorrow).await
        };
        let unlock = async {
            wait_for_locks(&pool, 2).await;
            customer.commit().await.unwrap();
        };
        let ((status, answer), expired, ()) = tokio::join!(close, expire, unlock);
        expired.unwrap();
        let expected = if closes_first {
            (200, "closed closed f")
        } else {
            (409, "left expired t")
        };
        assert_eq!(status, expected.0, "{answer}");
        let ended: String = sqlx::query_scalar(
            "SELECT concat_ws(' ', h.status, h.ended_as, d.transferred_at IS NOT NULL) \
             FROM customers.departure_deals h JOIN customers.deals d ON d.id = h.deal_id WHERE h.deal_id = $1",
        )
        .bind(sale)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(ended, expected.1);
    }
    assert_eq!(
        text(&pool, WHO_LEFT).await,
        "Cliente true true, Cliente true true"
    );
}

#[sqlx::test(migrations = false)]
async fn a_deal_held_by_two_departures_ends_with_the_one_it_follows(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let [_, bia, caio] = &people;
    let of_bia = bia.sign_in(&router).await;
    let bia_id = member_of(&pool, bia).await;
    let mut sales = Vec::new();
    for number in ["52998224725", "11144477735", "39053344705"] {
        let contact = closing_questions::complete(&router, &of_bia, number).await;
        if sales.len() == 2 {
            let turned = "UPDATE customers.contacts SET ownership = 'agency', owner_member_id = NULL \
                WHERE id = $1 AND assignee_member_id = $2";
            let turned = sqlx::query(turned).bind(contact).bind(bia_id);
            assert_eq!(turned.execute(&pool).await.unwrap().rows_affected(), 1);
        }
        sales.push(closing_questions::sale_of(&router, &of_bia, contact).await);
    }
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &sales).await;
    let [stays, goes, of_agency] = sales[..] else {
        panic!("three deals");
    };
    let of_bia: Uuid = text(&pool, "SELECT id::text FROM customers.departures")
        .await
        .parse()
        .unwrap();
    let of_caio = Uuid::now_v7();
    for sql in [
        "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at, hold_days) \
         SELECT $1, workspace_id, $2, $3, $2, left_at, 30 FROM customers.departures WHERE num_nonnulls($4, $5) = 2",
        "INSERT INTO customers.departure_deals (workspace_id, departure_id, deal_id, status, was_seen, held_by_proposal, \
         held_by_documentation, held_until, follows_the_broker) SELECT workspace_id, $1, deal_id, 'held', true, true, false, \
         held_until, false FROM customers.departure_deals WHERE deal_id IN ($4, $5) AND num_nonnulls($2, $3) = 2",
    ] {
        sqlx::query(sql)
            .bind(of_caio)
            .bind(member_of(&pool, caio).await)
            .bind(caio.user_id)
            .bind(stays)
            .bind(goes)
            .execute(&pool)
            .await
            .unwrap();
    }
    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let holds = customers::departure_holds(&customers_context(&app, &auth));
    for (departure, deal) in [(of_caio, stays), (of_bia, goes), (of_bia, of_agency)] {
        hold_until(&pool, departure, deal, -1).await;
    }

    // The routine did not run yet, and the deal of the agency has no last day to close.
    on_deal(&router, &of_ana, of_agency, "close", closed_in_time()).await;
    holds.handle(clock::now()).await.unwrap();
    for (deal, by_bia, by_caio, status) in [
        (stays, "held -", "stayed expired", 200),
        (goes, "left expired", "stayed expired", 404),
        (of_agency, "closed closed", "", 200),
    ] {
        for (departure, expected) in [(of_bia, by_bia), (of_caio, by_caio)] {
            let ended: Option<String> = sqlx::query_scalar(
                "SELECT status || ' ' || coalesce(ended_as, '-') FROM customers.departure_deals \
                 WHERE departure_id = $1 AND deal_id = $2",
            )
            .bind(departure)
            .bind(deal)
            .fetch_optional(&pool)
            .await
            .unwrap();
            assert_eq!(ended.unwrap_or_default(), expected);
        }
        let (read, _) = get_as(&router, &of_ana, &format!("/api/deals/{deal}")).await;
        assert_eq!(read, status);
    }
    let left = "SELECT count(*)::text FROM customers.contacts WHERE transferred_at IS NOT NULL";
    assert_eq!(text(&pool, left).await, "1");
}

#[sqlx::test(migrations = false)]
async fn nothing_of_a_held_customer_is_removed_emptied_or_handed_over(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let [of_ana, of_bia] = [
        people[0].sign_in(&router).await,
        people[1].sign_in(&router).await,
    ];
    let bia_id = member_of(&pool, &people[1]).await;
    let held = closing_questions::complete(&router, &of_bia, "52998224725").await;
    let another_number = json!({
        "name": "Cliente da imobiliária", "whatsapp": "62987654322", "ownership": "agency",
    });
    let agencys = create(&router, &of_ana, "/api/contacts", another_number).await;
    let uri = format!("/api/contacts/{agencys}");
    let give = with_version(&router, &of_ana, &uri, json!({ "assignee_id": bia_id })).await;
    let (status, answer) = call(&router, &of_ana, "PUT", &format!("{uri}/assignee"), give).await;
    assert_eq!(status, 200, "{answer}");
    let sale = closing_questions::sale_of(&router, &of_bia, held).await;
    let of_agency = closing_questions::sale_of(&router, &of_bia, agencys).await;
    let file = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO customers.contact_documents (id, workspace_id, contact_id, sender_member_id, kind, \
         file_name, storage_key, content_type, size_bytes, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, 'cpf', 'cpf.pdf', 'contact-documents/x', 'application/pdf', 1, now(), now())",
    )
    .bind(file)
    .bind(workspace_id)
    .bind(held)
    .bind(bia_id)
    .execute(&pool)
    .await
    .unwrap();
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &[sale, of_agency]).await;

    let contact = format!("/api/contacts/{held}");
    let before = snapshot(&pool).await;
    let empty = with_version(&router, &of_ana, &contact, json!({ "rg": null })).await;
    let ask = json!({ "reason": "Ficou com a imobiliária" });
    let joined = format!("/api/deals/{of_agency}");
    let parties = json!({ "parties": [
        { "contact_id": agencys, "role": "buyer" }, { "contact_id": held, "role": "co_buyer" },
    ] });
    let parties = with_version(&router, &of_ana, &joined, parties).await;
    let refused = [
        ("DELETE", contact.clone(), Value::Null),
        ("DELETE", format!("/api/deals/{sale}"), Value::Null),
        ("DELETE", format!("/api/deals/{of_agency}"), Value::Null),
        (
            "DELETE",
            format!("/api/contact-documents/{file}"),
            Value::Null,
        ),
        ("PATCH", contact.clone(), empty),
        ("POST", "/api/deals".into(), json!({ "contact_id": held })),
        ("PATCH", joined, parties),
        ("POST", format!("{contact}/ownership-requests"), ask),
    ];
    for (method, uri, body) in refused {
        let (status, answer) = call(&router, &of_ana, method, &uri, body).await;
        let code = &answer["error"]["code"];
        assert_eq!(
            (status, code),
            (409, &json!("refused")),
            "{method} {uri} {answer}"
        );
    }
    assert_eq!(snapshot(&pool).await, before);
    let another = json!({ "contact_id": agencys });
    create(&router, &of_ana, "/api/deals", another).await;

    let (_, record) = get_as(&router, &of_ana, &contact).await;
    let whatsapp = record["data"]["whatsapp"].as_str().unwrap();
    let form = site_forms::create_form(&router, &of_ana).await;
    let sent = site_forms::visitor(whatsapp);
    let visit = site_forms::Visit::new(form["key"].as_str().unwrap(), sent);
    assert_eq!(visit.send(&router).await.status, 202);
    let who = "SELECT string_agg(c.ownership || ' ' || (p.contact_id = l.contact_id), ', ') \
        FROM customers.contacts c JOIN customers.deal_parties p ON p.contact_id = c.id \
        CROSS JOIN customers.departure_contacts l WHERE c.name = 'Visitante Secreto'";
    assert_eq!(text(&pool, who).await, "agency false");

    let lose = json!({ "reason": "gave_up" });
    on_deal(&router, &of_ana, of_agency, "lose", lose).await;
    let (status, answer) = call(
        &router,
        &of_ana,
        "DELETE",
        &format!("/api/deals/{of_agency}"),
        Value::Null,
    )
    .await;
    assert_eq!(status, 200, "{answer}");
}

#[sqlx::test(migrations = false)]
async fn owner_and_admin_release_a_held_deal_and_only_that(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_bia = people[1].sign_in(&router).await;
    let held = register(&router, &of_bia, "Cliente retido", Some("me")).await;
    let sale = closing_questions::sale_of(&router, &of_bia, held).await;
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &[sale]).await;
    let of_caio = people[2].sign_in(&router).await;
    let own = register(&router, &of_caio, "Cliente do Caio", Some("me")).await;
    let own_sale = closing_questions::sale_of(&router, &of_caio, own).await;

    let release = async |session: &str, deal: Uuid, version: i64, confirms: bool| {
        let uri = format!("/api/deals/{deal}/release");
        let body = json!({
            "version": version, "confirms_customer_leaves": confirms, "confirms_deal_leaves": true,
        });
        call(&router, session, "POST", &uri, body).await
    };
    let (_, read) = get_as(&router, &of_ana, &format!("/api/deals/{sale}")).await;
    let version = read["data"]["version"].as_i64().unwrap();
    let before = snapshot(&pool).await;
    let holds = text(&pool, HOLDS).await;
    for (session, deal, version, confirms, expected) in [
        (&of_caio, sale, version, true, 403),
        (&of_ana, own_sale, 1, true, 409),
        (&of_ana, Uuid::now_v7(), 1, true, 404),
        (&of_ana, sale, version + 1, true, 409),
        (&of_ana, sale, version, false, 422),
    ] {
        let (status, answer) = release(session, deal, version, confirms).await;
        assert_eq!(status, expected, "{answer}");
    }
    assert_eq!(snapshot(&pool).await, before);
    assert_eq!(text(&pool, HOLDS).await, holds);

    let (one, other) = tokio::join!(
        release(&of_ana, sale, version, true),
        release(&of_ana, sale, version, true)
    );
    let mut statuses = [one.0, other.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [204, 404]);
    let expected = "Casa Inventada left released true";
    assert_eq!(text(&pool, HOLDS).await, expected);
    assert_eq!(text(&pool, WHO_LEFT).await, "Cliente retido true true");
    let audit =
        "SELECT count(*)::text FROM kernel.outbox WHERE payload::text LIKE '%\"released\"%'";
    assert_eq!(text(&pool, audit).await, "1");
}

fn settled(read: &Value, deal: Uuid) -> &Value {
    let mut deals = read["deals"].as_array().unwrap().iter();
    deals.find(|one| one["deal_id"] == json!(deal)).unwrap()
}

#[sqlx::test(migrations = false)]
async fn who_left_and_the_agency_answer_each_other_and_nobody_else_reads_it(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let [ana, bia, caio] = &people;
    let before = bia.sign_in(&router).await;
    let goes = register(&router, &before, "Paula Inventada Que Vai", Some("me")).await;
    let held = register(&router, &before, "Rui Inventado Retido", Some("me")).await;
    let gone = closing_questions::sale_of(&router, &before, goes).await;
    let lost = closing_questions::sale_of(&router, &before, goes).await;
    let waiting = closing_questions::sale_of(&router, &before, held).await;
    let unseen = closing_questions::sale_of(&router, &before, held).await;
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &[waiting, unseen]).await;
    let changes = "UPDATE customers.departure_settlements SET was_seen = deal_id <> $1, \
        takes_commission = deal_id <> $2, contestable_as = CASE WHEN deal_id = $2 THEN 'lost' END, \
        contestable_on = CASE WHEN deal_id = $2 THEN current_date END";
    let changed = sqlx::query(changes).bind(unseen).bind(lost);
    assert_eq!(changed.execute(&pool).await.unwrap().rows_affected(), 4);

    let [of_bia, of_caio] = [bia.sign_in(&router).await, caio.sign_in(&router).await];
    let id = text(&pool, "SELECT id::text FROM customers.departures").await;
    let mine = format!("/api/departures/{id}");
    let theirs = format!("/api/member-departures/{id}");
    for sql in [
        "INSERT INTO auth.rule_acceptances (id, workspace_id, member_id, workspace_name, text_version, hold_days, \
         accepted_at) SELECT gen_random_uuid(), workspace_id, member_id, 'Nome Antigo', 1, 90, '2025-01-01' \
         FROM customers.departures WHERE workspace_id = $1",
        "UPDATE auth.workspaces SET name = 'Nome Novo' WHERE id = $1",
    ] {
        let sql = sqlx::query(sql).bind(workspace_id);
        assert_eq!(sql.execute(&pool).await.unwrap().rows_affected(), 1);
    }
    let (status, listed) = get_as(&router, &of_bia, "/api/departures").await;
    assert_eq!(status, 200, "{listed}");
    let one = &listed["data"][0];
    assert_eq!(listed["meta"]["total"], 1);
    assert_eq!(one["agency_name"], "Imobiliária Inventada");
    assert_eq!(
        json!([
            one["held_deals"],
            one["without_commission"],
            one["hold_days"],
            one["was_removed"]
        ]),
        json!([2, 3, 90, false])
    );

    let (_, read) = get_as(&router, &of_bia, &mine).await;
    for (deal, property, customer, state, has_left) in [
        (
            waiting,
            json!("Casa Inventada"),
            "Rui R.",
            json!("in_progress"),
            false,
        ),
        (unseen, Value::Null, "Rui R.", json!("in_progress"), false),
        (gone, json!("Casa Inventada"), "Paula V.", Value::Null, true),
    ] {
        let shown = settled(&read, deal);
        assert_eq!(shown["property_title"], property, "{shown}");
        assert_eq!(shown["customer_name"], customer, "{shown}");
        assert_eq!(shown["hold"]["state"], state, "{shown}");
        assert_eq!(shown["has_left"], has_left, "{shown}");
        assert!(shown.get("in_agency").is_none(), "{shown}");
    }
    let (status, read) = get_as(&router, &of_ana, &theirs).await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(settled(&read, unseen)["property_title"], "Casa Inventada");
    assert_eq!(
        settled(&read, unseen)["customer_name"],
        "Rui Inventado Retido"
    );
    assert_eq!(settled(&read, unseen)["in_agency"]["can_open"], true);
    assert_eq!(settled(&read, gone)["customer_name"], Value::Null);
    assert_eq!(settled(&read, gone)["in_agency"]["can_open"], false);

    let post = async |session: &str, side: &str, deal: Uuid, what: &str, body: Value| {
        let uri = format!("{side}/deals/{deal}/{what}");
        let (status, answer) = call(&router, session, "POST", &uri, body).await;
        (status, answer["error"]["field"].clone())
    };
    let amount = |cents: i64| json!({ "commission": { "amount_cents": cents } });
    let newest = async |deal: Uuid| {
        let (_, read) = get_as(&router, &of_bia, &mine).await;
        settled(&read, deal)["commission"].clone()
    };
    let ok = (204, Value::Null);
    let refused = (409, Value::Null);
    let invalid = |field: &str| (422, json!(field));

    for wrong in [amount(0), json!({ "commission": { "percentage": "101" } })] {
        let answer = post(&of_ana, &theirs, gone, "commission", wrong).await;
        assert_eq!(answer, invalid("commission"));
    }
    assert_eq!(
        post(&of_ana, &theirs, lost, "commission", amount(1)).await,
        refused
    );
    assert_eq!(
        post(&of_ana, &theirs, gone, "commission", amount(100)).await,
        ok
    );
    let answer = |id: &Value, answer: &str| json!({ "commission_id": id, "answer": answer });
    let first = newest(gone).await["id"].clone();
    let disagrees = answer(&first, "disagreed");
    assert_eq!(
        post(&of_bia, &mine, gone, "commission-answer", disagrees).await,
        ok
    );
    assert_eq!(
        post(&of_ana, &theirs, gone, "commission", amount(200)).await,
        refused,
        "the page showed none"
    );
    let percentage = json!({ "commission": { "percentage": "2.6" }, "replaces_id": first });
    assert_eq!(
        post(&of_ana, &theirs, gone, "commission", percentage).await,
        ok
    );
    let second = newest(gone).await;
    assert_eq!(
        second["value"],
        json!({ "amount_cents": null, "percentage": "2.6000" })
    );
    assert_eq!(second["answer"], Value::Null);
    for (body, expected) in [
        (answer(&first, "accepted"), &refused),
        (answer(&second["id"], "accepted"), &ok),
        (answer(&second["id"], "disagreed"), &refused),
    ] {
        assert_eq!(
            &post(&of_bia, &mine, gone, "commission-answer", body).await,
            expected
        );
    }
    assert_eq!(newest(gone).await["answer"], "accepted");
    assert_eq!(
        post(&of_ana, &theirs, gone, "commission", amount(5)).await,
        refused
    );

    let asks = |reason: &str| json!({ "reason": reason, "commission": { "amount_cents": 700 } });
    let says = |reason: &str| json!({ "reason": reason });
    for (deal, body, expected) in [
        (waiting, says("  "), invalid("reason")),
        (waiting, asks("Motivo"), invalid("commission")),
        (lost, says("Motivo"), invalid("commission")),
        (gone, says("Motivo"), refused.clone()),
        (waiting, says("Motivo da retenção"), ok.clone()),
        (waiting, says("De novo"), refused.clone()),
        (lost, asks("Motivo da perda"), ok.clone()),
    ] {
        assert_eq!(post(&of_bia, &mine, deal, "contest", body).await, expected);
    }
    let (_, read) = get_as(&router, &of_ana, &theirs).await;
    assert_eq!(read["data"]["contests_to_answer"], 2);
    assert_eq!(
        settled(&read, waiting)["contest"]["reason"],
        "Motivo da retenção"
    );
    assert_eq!(
        settled(&read, lost)["contest"]["asked"]["amount_cents"],
        700
    );
    let replies = |answer: &str| json!({ "answer": answer });
    for (deal, answer, expected) in [
        (waiting, "accepted", invalid("answer")),
        (lost, "kept", invalid("answer")),
        (unseen, "kept", refused.clone()),
        (waiting, "kept", ok.clone()),
        (lost, "refused", ok.clone()),
        (lost, "accepted", refused.clone()),
    ] {
        let answer = post(&of_ana, &theirs, deal, "contest-answer", replies(answer)).await;
        assert_eq!(answer, expected);
    }

    let records = "SELECT (SELECT count(*) FROM customers.departure_commissions)::text || ' ' || \
        (SELECT count(*) FROM customers.departure_contests)::text";
    let audit = "SELECT string_agg(payload::text, ' ' ORDER BY id) FROM kernel.outbox WHERE payload::text LIKE '%departure_id%'";
    let written = text(&pool, audit).await;
    assert!(
        !written.contains("Motivo da") && !written.contains("percentage"),
        "{written}"
    );
    let kept = (text(&pool, records).await, written);
    // From here Ana is the owner of another agency.
    let another = Uuid::now_v7();
    for sql in [
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         SELECT $1, 'Outra Inventada', 'agency', 'cnpj', '11444777000161', now(), now() WHERE $2 IS NOT NULL",
        "UPDATE auth.members SET workspace_id = $1 WHERE user_id = $2",
    ] {
        let moved = sqlx::query(sql).bind(another).bind(ana.user_id);
        assert_eq!(moved.execute(&pool).await.unwrap().rows_affected(), 1);
    }
    let of_ana = ana.sign_in(&router).await;
    for (session, side, expected) in [
        (&of_ana, &theirs, 404),
        (&of_ana, &mine, 404),
        (&of_caio, &theirs, 403),
        (&of_caio, &mine, 404),
        (&of_bia, &theirs, 403),
    ] {
        assert_eq!(get_as(&router, session, side).await.0, expected, "{side}");
        let writes = if side == &mine {
            [
                ("commission-answer", answer(&first, "accepted")),
                ("contest", says("x")),
            ]
        } else {
            [
                ("commission", amount(1)),
                ("contest-answer", replies("kept")),
            ]
        };
        for (what, body) in writes {
            let (status, _) = post(session, side, unseen, what, body).await;
            assert_eq!(status, expected, "{side} {what}");
        }
    }
    for session in [&of_ana, &of_caio] {
        let (_, listed) = get_as(&router, session, "/api/departures").await;
        assert_eq!(listed["meta"]["total"], 0);
    }
    let (_, listed) = get_as(&router, &of_ana, "/api/member-departures").await;
    assert_eq!(listed["meta"]["total"], 0);
    assert_eq!((text(&pool, records).await, text(&pool, audit).await), kept);
}

#[sqlx::test(migrations = false)]
async fn the_record_of_a_departure_names_nobody_new_and_keeps_no_word_of_the_erased(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_bia = people[1].sign_in(&router).await;
    let held = register(&router, &of_bia, "Rui Inventado Retido", Some("me")).await;
    let sale = closing_questions::sale_of(&router, &of_bia, held).await;
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &[sale]).await;
    let other = register(&router, &of_ana, "Pessoa Que Chegou Depois", Some("agency")).await;
    let of_bia = people[1].sign_in(&router).await;
    let id = text(&pool, "SELECT id::text FROM customers.departures").await;
    let mine = format!("/api/departures/{id}");
    let run = async |sql: &'static str, id: Uuid| {
        let changed = sqlx::query(sql).bind(id).execute(&pool).await.unwrap();
        assert_eq!(changed.rows_affected(), 1);
    };
    let name = async || {
        let (_, read) = get_as(&router, &of_bia, &mine).await;
        settled(&read, sale)["customer_name"].clone()
    };

    assert_eq!(name().await, "Rui R.");
    run("UPDATE customers.deal_parties SET contact_id = $1", other).await;
    assert_eq!(name().await, Value::Null);
    run("UPDATE customers.deal_parties SET contact_id = $1", held).await;
    let erase =
        "UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() WHERE id = $1";
    run(erase, held).await;
    assert_eq!(name().await, Value::Null);
    let uri = format!("{mine}/deals/{sale}/contest");
    let contest = json!({ "reason": "Rui pediu para ficar" });
    let (status, answer) = call(&router, &of_bia, "POST", &uri, contest.clone()).await;
    assert_eq!(status, 204, "{answer}");
    let kept =
        "SELECT count(*)::text || coalesce(max(reason), ' none') FROM customers.departure_contests";
    assert_eq!(text(&pool, kept).await, "1 none");

    // The term of the original is not a request: the words are for the agency to answer.
    run(
        "DELETE FROM customers.departure_contests WHERE deal_id = $1",
        sale,
    )
    .await;
    let term = "UPDATE customers.departure_contacts SET left_at = now(), original_erased_at = now() \
                WHERE contact_id = $1";
    run(term, held).await;
    let (status, answer) = call(&router, &of_bia, "POST", &uri, contest).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(text(&pool, kept).await, "1Rui pediu para ficar");
}

/// The erasure marks the merged record too, so the person taken out of the deal counts as erased.
#[sqlx::test(migrations = false)]
async fn a_contest_keeps_no_word_of_who_was_taken_out_merged_and_then_erased(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_bia = people[1].sign_in(&router).await;
    let held = register(&router, &of_bia, "Rui Inventado", Some("me")).await;
    let sale = closing_questions::sale_of(&router, &of_bia, held).await;
    let account = (workspace_id, &people);
    let of_ana = leave_holding(&pool, (&router, &app), account, &[sale]).await;
    let taken_out = register(&router, &of_ana, "Vera Repetida", Some("agency")).await;
    let stays = register(&router, &of_ana, "Vera Inventada", Some("agency")).await;
    for sql in [
        "INSERT INTO customers.activities (id, workspace_id, deal_id, contact_id, kind, details, occurred_at, \
         created_at, updated_at) SELECT gen_random_uuid(), workspace_id, $1, $2, 'party_removed', \
         '{\"role\":{\"role\":\"seller\"}}', now(), now(), now() FROM customers.contacts WHERE id = $3",
        "UPDATE customers.contacts SET merged_into_id = $3, deleted_at = now() WHERE id = $2 AND $1 IS NOT NULL",
    ] {
        let sql = sqlx::query(sql).bind(sale).bind(taken_out).bind(stays);
        assert_eq!(sql.execute(&pool).await.unwrap().rows_affected(), 1);
    }
    let uri = format!("/api/contacts/{stays}/anonymize");
    let name = json!({ "name": "Vera Inventada" });
    let (status, answer) = call(&router, &of_ana, "POST", &uri, name).await;
    assert_eq!(status, 204, "{answer}");

    let of_bia = people[1].sign_in(&router).await;
    let id = text(&pool, "SELECT id::text FROM customers.departures").await;
    let uri = format!("/api/departures/{id}/deals/{sale}/contest");
    let contest = json!({ "reason": "Vera pediu para ficar" });
    let (status, answer) = call(&router, &of_bia, "POST", &uri, contest).await;
    assert_eq!(status, 204, "{answer}");
    let kept =
        "SELECT count(*)::text || coalesce(max(reason), ' none') FROM customers.departure_contests";
    assert_eq!(text(&pool, kept).await, "1 none");
}

/// The person out of the agency, with one deal held for each name, and the pages of both sides.
struct Settling {
    app: PgPool,
    people: [Person; 3],
    router: Router,
    of_ana: String,
    of_bia: String,
    sales: Vec<Uuid>,
    mine: String,
    theirs: String,
}

async fn settling(pool: &PgPool, names: &[&str]) -> Settling {
    let app = app_role_pool(pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(pool).await;
    let of_bia = people[1].sign_in(&router).await;
    let mut sales = Vec::new();
    for name in names {
        let held = register(&router, &of_bia, name, Some("me")).await;
        sales.push(closing_questions::sale_of(&router, &of_bia, held).await);
    }
    let account = (workspace_id, &people);
    let of_ana = leave_holding(pool, (&router, &app), account, &sales).await;
    let of_bia = people[1].sign_in(&router).await;
    let id = text(pool, "SELECT id::text FROM customers.departures").await;
    Settling {
        app,
        people,
        router,
        of_ana,
        of_bia,
        sales,
        mine: format!("/api/departures/{id}"),
        theirs: format!("/api/member-departures/{id}"),
    }
}

impl Settling {
    async fn record(&self, sale: Uuid, cents: i64, replaces: &Value) -> (u16, Value) {
        let uri = format!("{}/deals/{sale}/commission", self.theirs);
        let body = json!({ "commission": { "amount_cents": cents }, "replaces_id": replaces });
        call(&self.router, &self.of_ana, "POST", &uri, body).await
    }

    async fn accept(&self, sale: Uuid, id: &Value) -> (u16, Value) {
        let uri = format!("{}/deals/{sale}/commission-answer", self.mine);
        let body = json!({ "commission_id": id, "answer": "accepted" });
        call(&self.router, &self.of_bia, "POST", &uri, body).await
    }

    async fn contest(&self, sale: Uuid) -> (u16, Value) {
        let uri = format!("{}/deals/{sale}/contest", self.mine);
        let body = json!({ "reason": "Vera pediu para ficar" });
        call(&self.router, &self.of_bia, "POST", &uri, body).await
    }

    async fn keep(&self, sale: Uuid) -> (u16, Value) {
        let uri = format!("{}/deals/{sale}/contest-answer", self.theirs);
        let body = json!({ "answer": "kept" });
        call(&self.router, &self.of_ana, "POST", &uri, body).await
    }

    async fn release(&self, sale: Uuid) -> (u16, Value) {
        let uri = format!("/api/deals/{sale}");
        let body = json!({ "confirms_customer_leaves": true, "confirms_deal_leaves": true });
        let body = with_version(&self.router, &self.of_ana, &uri, body).await;
        let uri = format!("{uri}/release");
        call(&self.router, &self.of_ana, "POST", &uri, body).await
    }

    async fn disagree(&self, sale: Uuid) -> (u16, Value) {
        let uri = format!("{}/deals/{sale}/commission-answer", self.mine);
        let body = json!({ "commission_id": self.newest(sale).await, "answer": "disagreed" });
        call(&self.router, &self.of_bia, "POST", &uri, body).await
    }

    async fn newest(&self, sale: Uuid) -> Value {
        let (_, read) = get_as(&self.router, &self.of_bia, &self.mine).await;
        settled(&read, sale)["commission"]["id"].clone()
    }

    async fn ask_for_a_commission(&self, sale: Uuid) -> (u16, Value) {
        let uri = format!("{}/deals/{sale}/contest", self.mine);
        let body = json!({ "reason": "Eu trouxe", "commission": { "amount_cents": 700 } });
        call(&self.router, &self.of_bia, "POST", &uri, body).await
    }

    async fn refuse(&self, sale: Uuid) -> (u16, Value) {
        let uri = format!("{}/deals/{sale}/contest-answer", self.theirs);
        let body = json!({ "answer": "refused" });
        call(&self.router, &self.of_ana, "POST", &uri, body).await
    }

    /// What the start page says is what the rows of the departures add up to, and each row what its page puts first.
    async fn deals_waiting(&self) -> i64 {
        let (status, listed) = get_as(&self.router, &self.of_ana, "/api/member-departures").await;
        assert_eq!(status, 200, "{listed}");
        let rows = listed["data"].as_array().unwrap().iter();
        let total: i64 = rows
            .map(|row| row["deals_to_answer"].as_i64().unwrap())
            .sum();
        for row in listed["data"].as_array().unwrap() {
            let uri = format!("/api/member-departures/{}", row["id"].as_str().unwrap());
            let (_, read) = get_as(&self.router, &self.of_ana, &uri).await;
            let deals = read["deals"].as_array().unwrap().iter();
            let wait: Vec<_> = deals
                .map(|deal| deal["in_agency"]["waits_for_agency"].as_bool().unwrap())
                .collect();
            let first = wait.iter().take_while(|waits| **waits).count();
            assert_eq!(first, wait.iter().filter(|waits| **waits).count());
            assert_eq!(row["deals_to_answer"], first);
        }
        let (_, notices) = get_as(&self.router, &self.of_ana, "/api/owner-notices").await;
        assert_eq!(notices["waiting_in_departures"]["deals_to_answer"], total);
        total
    }

    async fn to_answer(&self) -> Value {
        let (_, read) = get_as(&self.router, &self.of_ana, &self.theirs).await;
        read["data"]["contests_to_answer"].clone()
    }
}

/// The first one writes and stops before its commit, and the second has to wait for it.
async fn one_behind_the_other<A, B>(
    pool: &PgPool,
    first: impl Future<Output = A>,
    second: impl Future<Output = B>,
) -> (A, B) {
    one_behind_the_other_at(pool, "kernel.outbox", first, second).await
}

/// `table` is the last one the first writes to.
async fn one_behind_the_other_at<A, B>(
    pool: &PgPool,
    table: &str,
    first: impl Future<Output = A>,
    second: impl Future<Output = B>,
) -> (A, B) {
    let mut last = pool.begin().await.unwrap();
    let lock = format!("LOCK TABLE {table} IN SHARE MODE");
    sqlx::query(sqlx::AssertSqlSafe(lock))
        .execute(&mut *last)
        .await
        .unwrap();
    let second = async {
        wait_for_a_lock(pool).await;
        second.await
    };
    let unlock = async {
        wait_for_locks(pool, 2).await;
        let writing = text(pool, WAITING_FOR_A_TABLE).await;
        last.commit().await.unwrap();
        writing
    };
    let (first, second, writing) = tokio::join!(first, second, unlock);
    assert_eq!(writing, "1", "the second one did not wait for the first");
    (first, second)
}

#[sqlx::test(migrations = false)]
async fn a_new_commission_and_the_acceptance_of_the_old_one_never_both_count(pool: PgPool) {
    let settling = settling(&pool, &["Cliente Um", "Cliente Dois"]).await;
    for (sale, records_first) in settling.sales.iter().copied().zip([true, false]) {
        assert_eq!(settling.record(sale, 100, &Value::Null).await.0, 204);
        let (_, read) = get_as(&settling.router, &settling.of_bia, &settling.mine).await;
        let id = &settled(&read, sale)["commission"]["id"];
        let (record, accept) = (settling.record(sale, 200, id), settling.accept(sale, id));
        let (first, second) = if records_first {
            one_behind_the_other(&pool, record, accept).await
        } else {
            one_behind_the_other(&pool, accept, record).await
        };
        assert_eq!((first.0, second.0), (204, 409), "{} {}", first.1, second.1);
        let (_, read) = get_as(&settling.router, &settling.of_bia, &settling.mine).await;
        let newest = &settled(&read, sale)["commission"];
        let expected = if records_first {
            json!([200, null])
        } else {
            json!([100, "accepted"])
        };
        assert_eq!(
            json!([newest["value"]["amount_cents"], newest["answer"]]),
            expected
        );
    }
}

#[sqlx::test(migrations = false)]
async fn two_people_do_not_overwrite_the_commission_of_each_other(pool: PgPool) {
    let settling = settling(&pool, &["Cliente Um"]).await;
    let sale = settling.sales[0];
    let read = async || {
        let (_, read) = get_as(&settling.router, &settling.of_bia, &settling.mine).await;
        settled(&read, sale)["commission"].clone()
    };
    let mut shown = Value::Null;
    for (cents, other) in [(100, 200), (300, 400)] {
        let first = settling.record(sale, cents, &shown);
        let second = settling.record(sale, other, &shown);
        let (first, second) = one_behind_the_other(&pool, first, second).await;
        assert_eq!((first.0, second.0), (204, 409), "{} {}", first.1, second.1);
        let message = "Esta comissão mudou. Confira antes de salvar.";
        assert_eq!(second.1["error"]["message"], message);
        let newest = read().await;
        assert_eq!(newest["value"]["amount_cents"], cents);
        shown = newest["id"].clone();
    }
}

#[sqlx::test(migrations = false)]
async fn a_hold_that_ended_is_neither_contested_nor_answered(pool: PgPool) {
    let names = [
        "Cliente Um",
        "Cliente Dois",
        "Cliente Três",
        "Cliente Quatro",
    ];
    let settling = settling(&pool, &names).await;
    let [contested, released, both, answered] = settling.sales[..] else {
        panic!("{:?}", settling.sales);
    };
    let ended = "A retenção deste negócio já terminou.";
    let refused = |(status, answer): (u16, Value)| {
        assert_eq!(
            (status, &answer["error"]["message"]),
            (409, &json!(ended)),
            "{answer}"
        );
    };

    assert_eq!(settling.contest(contested).await.0, 204);
    assert_eq!(settling.to_answer().await, 1);
    for sale in [contested, released] {
        let (status, answer) = settling.release(sale).await;
        assert_eq!(status, 204, "{answer}");
    }
    assert_eq!(settling.to_answer().await, 0);
    refused(settling.keep(contested).await);
    refused(settling.contest(released).await);

    let (first, second) =
        one_behind_the_other(&pool, settling.contest(both), settling.release(both)).await;
    assert_eq!((first.0, second.0), (204, 204), "{} {}", first.1, second.1);
    assert_eq!(settling.to_answer().await, 0);

    // No customer is locked to answer: only the hold itself makes it wait.
    assert_eq!(settling.contest(answered).await.0, 204);
    let (first, second) =
        one_behind_the_other(&pool, settling.release(answered), settling.keep(answered)).await;
    assert_eq!(first.0, 204, "{}", first.1);
    refused(second);
    let kept = "SELECT count(*)::text || ' ' || count(answer) FROM customers.departure_contests";
    assert_eq!(text(&pool, kept).await, "3 0");
}

#[sqlx::test(migrations = false)]
async fn a_deal_waits_for_the_agency_until_it_does_what_is_missing(pool: PgPool) {
    let names = [
        "Cliente Um",
        "Cliente Dois",
        "Cliente Três",
        "Cliente Quatro",
        "Cliente Cinco",
        "Cliente Seis",
    ];
    let settling = settling(&pool, &names).await;
    let [kept, ended, disagreed, held, both, lost] = settling.sales[..] else {
        panic!("{:?}", settling.sales);
    };
    let done = |(status, answer): (u16, Value)| assert_eq!(status, 204, "{answer}");
    let none = Value::Null;
    // Every one is held, without a commission.
    assert_eq!(settling.deals_waiting().await, 0);

    // The contest of a hold that runs, with every notice seen.
    let notice = "INSERT INTO customers.owner_notices (id, workspace_id, member_id, contact_id, kind, occurred_at) \
        SELECT gen_random_uuid(), m.workspace_id, m.id, c.id, 'customer_request', now() FROM auth.members m \
        JOIN customers.contacts c ON c.workspace_id = m.workspace_id WHERE m.user_id = $1 LIMIT 1";
    let notice = sqlx::query(notice).bind(settling.people[0].user_id);
    assert_eq!(notice.execute(&pool).await.unwrap().rows_affected(), 1);
    done(settling.contest(kept).await);
    assert_eq!(settling.deals_waiting().await, 1);
    let unseen = "/api/owner-notices?unseen=true";
    let (_, listed) = get_as(&settling.router, &settling.of_ana, unseen).await;
    let ids = json!({ "ids": [listed["data"][0]["id"]] });
    let uri = "/api/owner-notices/seen";
    done(call(&settling.router, &settling.of_ana, "POST", uri, ids).await);
    let (_, listed) = get_as(&settling.router, &settling.of_ana, unseen).await;
    assert_eq!(listed["meta"]["total"], 0);
    assert_eq!(settling.deals_waiting().await, 1);
    done(settling.keep(kept).await);
    assert_eq!(settling.deals_waiting().await, 0);

    // After the hold ends, its contest does not wait: the commission does.
    done(settling.contest(ended).await);
    done(settling.release(ended).await);
    assert_eq!(settling.deals_waiting().await, 1);
    done(settling.record(ended, 100, &none).await);
    assert_eq!(settling.deals_waiting().await, 0);

    // It is the turn of who left, and then of the agency again.
    done(settling.release(disagreed).await);
    done(settling.record(disagreed, 100, &none).await);
    assert_eq!(settling.deals_waiting().await, 0);
    done(settling.disagree(disagreed).await);
    assert_eq!(settling.deals_waiting().await, 1);
    let shown = settling.newest(disagreed).await;
    done(settling.record(disagreed, 200, &shown).await);
    assert_eq!(settling.deals_waiting().await, 0);
    let shown = settling.newest(disagreed).await;
    done(settling.accept(disagreed, &shown).await);
    assert_eq!(settling.deals_waiting().await, 0);

    // While the hold runs, the commission does not wait.
    done(settling.record(held, 100, &none).await);
    done(settling.disagree(held).await);
    assert_eq!(settling.deals_waiting().await, 0);
    done(settling.release(held).await);
    assert_eq!(settling.deals_waiting().await, 1);
    let shown = settling.newest(held).await;
    done(settling.record(held, 200, &shown).await);
    assert_eq!(settling.deals_waiting().await, 0);

    // A contest that asks for a commission waits with a hold or without one, and a deal counts once.
    let contestable = "UPDATE customers.departure_settlements SET contestable_as = 'lost', \
        contestable_on = current_date, takes_commission = deal_id = $1 WHERE deal_id IN ($1, $2)";
    let contestable = sqlx::query(contestable).bind(both).bind(lost);
    assert_eq!(contestable.execute(&pool).await.unwrap().rows_affected(), 2);
    done(settling.ask_for_a_commission(both).await);
    assert_eq!(settling.deals_waiting().await, 1);
    done(settling.release(both).await);
    assert_eq!(settling.deals_waiting().await, 1);
    done(settling.record(both, 100, &none).await);
    assert_eq!(settling.deals_waiting().await, 1);
    done(settling.refuse(both).await);
    assert_eq!(settling.deals_waiting().await, 0);
    done(settling.release(lost).await);
    assert_eq!(settling.deals_waiting().await, 0);
    done(settling.ask_for_a_commission(lost).await);
    assert_eq!(settling.deals_waiting().await, 1);

    // By its title it would be out of a page of 500.
    let others = "INSERT INTO customers.departure_settlements (workspace_id, departure_id, deal_id, property_title, \
        was_seen, takes_commission, contestable_as, contestable_on) SELECT workspace_id, id, gen_random_uuid(), 'A', \
        true, false, 'lost', current_date FROM customers.departures, generate_series(1, 500)";
    let others = sqlx::query(others).execute(&pool).await.unwrap();
    assert_eq!(others.rows_affected(), 500);
    assert_eq!(settling.deals_waiting().await, 1);

    // One more departure, which adds its own.
    let caio = &settling.people[2];
    let of_caio = caio.sign_in(&settling.router).await;
    let goes = register(&settling.router, &of_caio, "Cliente do Caio", Some("me")).await;
    closing_questions::sale_of(&settling.router, &of_caio, goes).await;
    let mine = preview(&settling.router, &of_caio, "").await;
    let caio_id = member_of(&pool, caio).await;
    leave(
        &settling.app,
        caio.workspace_id,
        caio,
        caio_id,
        version(&mine),
    )
    .await
    .unwrap();
    assert_eq!(settling.deals_waiting().await, 2);
    done(settling.refuse(lost).await);
    assert_eq!(settling.deals_waiting().await, 1);

    let dora = Person::insert(
        &pool,
        "dora@example.com",
        "+5562900000004",
        "11144477735",
        "owner",
    )
    .await;
    let another = Uuid::now_v7();
    for sql in [
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         SELECT $1, 'Outra Inventada', 'agency', 'cnpj', '11444777000161', now(), now() WHERE $2 IS NOT NULL",
        "UPDATE auth.members SET workspace_id = $1, kind = 'agency' WHERE user_id = $2",
    ] {
        let moved = sqlx::query(sql).bind(another).bind(dora.user_id);
        assert_eq!(moved.execute(&pool).await.unwrap().rows_affected(), 1);
    }
    let of_dora = dora.sign_in(&settling.router).await;
    let (_, notices) = get_as(&settling.router, &of_dora, "/api/owner-notices").await;
    assert_eq!(notices["waiting_in_departures"]["deals_to_answer"], 0);
}

/// Each departure settles its own commission, also of a deal that two people attended.
#[sqlx::test(migrations = false)]
async fn a_deal_of_two_departures_waits_once_in_each(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let [ana, bia, caio] = &people;
    let of_ana = ana.sign_in(&router).await;
    let [bia_id, caio_id] = [member_of(&pool, bia).await, member_of(&pool, caio).await];
    let agencys = register(&router, &of_ana, "Cliente da imobiliária", Some("agency")).await;
    let sale = closing_questions::sale_of(&router, &of_ana, agencys).await;
    let uri = format!("/api/deals/{sale}");
    let share = json!({ "assignee_ids": [bia_id, caio_id] });
    let share = with_version(&router, &of_ana, &uri, share).await;
    let (status, answer) = call(&router, &of_ana, "PATCH", &uri, share).await;
    assert_eq!(status, 200, "{answer}");
    for (person, member_id) in [(bia, bia_id), (caio, caio_id)] {
        let session = person.sign_in(&router).await;
        let mine = preview(&router, &session, "").await;
        leave(&app, workspace_id, person, member_id, version(&mine))
            .await
            .unwrap();
    }

    // The newest departure first: Caio, and then Bia.
    let (_, listed) = get_as(&router, &of_ana, "/api/member-departures").await;
    let [of_caio, of_bia] = [0, 1].map(|row| listed["data"][row]["id"].as_str().unwrap());
    let mut settling = Settling {
        of_bia: bia.sign_in(&router).await,
        mine: format!("/api/departures/{of_bia}"),
        theirs: format!("/api/member-departures/{of_bia}"),
        sales: vec![sale],
        app,
        router,
        of_ana,
        people,
    };
    let waits = async |settling: &Settling, expected: [i64; 2]| {
        assert_eq!(settling.deals_waiting().await, expected.iter().sum::<i64>());
        let uri = "/api/member-departures";
        let (_, listed) = get_as(&settling.router, &settling.of_ana, uri).await;
        let rows = listed["data"].as_array().unwrap();
        let rows = [of_caio, of_bia].map(|id| {
            let row = rows.iter().find(|row| row["id"] == id).unwrap();
            row["deals_to_answer"].as_i64().unwrap()
        });
        assert_eq!(rows, expected);
    };
    let done = |(status, answer): (u16, Value)| assert_eq!(status, 204, "{answer}");
    waits(&settling, [1, 1]).await;
    done(settling.record(sale, 100, &Value::Null).await);
    waits(&settling, [1, 0]).await;
    done(settling.disagree(sale).await);
    waits(&settling, [1, 1]).await;

    settling.theirs = format!("/api/member-departures/{of_caio}");
    done(settling.record(sale, 300, &Value::Null).await);
    waits(&settling, [0, 1]).await;
}

/// Hers is the oldest of 21, and a page has 20.
#[sqlx::test(migrations = false)]
async fn a_departure_that_waits_for_the_agency_comes_before_the_newer_ones(pool: PgPool) {
    let settling = settling(&pool, &["Cliente Um"]).await;
    let sale = settling.sales[0];
    let newer = "INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at) \
        SELECT gen_random_uuid(), workspace_id, gen_random_uuid(), gen_random_uuid(), ended_by_member_id, \
        left_at + n * interval '1 minute' FROM customers.departures, generate_series(1, 20) n";
    let newer = sqlx::query(newer).execute(&pool).await.unwrap();
    assert_eq!(newer.rows_affected(), 20);
    let by_date =
        "SELECT string_agg(id::text, ',' ORDER BY left_at DESC) FROM customers.departures";
    let by_date = text(&pool, by_date).await;
    let by_date: Vec<_> = by_date.split(',').collect();
    let pages = async || {
        let mut ids = Vec::new();
        for (page, rows) in [(1, 20), (2, 1)] {
            let uri = format!("/api/member-departures?page={page}&per_page=20");
            let (status, listed) = get_as(&settling.router, &settling.of_ana, &uri).await;
            assert_eq!(status, 200, "{listed}");
            assert_eq!(listed["meta"]["total"], 21);
            let listed = listed["data"].as_array().unwrap();
            assert_eq!(listed.len(), rows);
            ids.extend(
                listed
                    .iter()
                    .map(|row| row["id"].as_str().unwrap().to_owned()),
            );
        }
        ids
    };

    assert_eq!(pages().await, by_date);
    let (status, answer) = settling.contest(sale).await;
    assert_eq!(status, 204, "{answer}");
    // Hers first, and the others still by date.
    assert_eq!(pages().await, [&by_date[20..], &by_date[..20]].concat());
    let (status, answer) = settling.keep(sale).await;
    assert_eq!(status, 204, "{answer}");
    assert_eq!(pages().await, by_date);
}

#[sqlx::test(migrations = false)]
async fn a_release_in_progress_makes_a_contest_wait_and_be_refused(pool: PgPool) {
    let settling = settling(&pool, &["Cliente Um"]).await;
    let sale = settling.sales[0];
    let (released, contested) =
        one_behind_the_other(&pool, settling.release(sale), settling.contest(sale)).await;
    assert_eq!(
        (released.0, contested.0),
        (204, 409),
        "{} {}",
        released.1,
        contested.1
    );
    let contests = "SELECT count(*)::text FROM customers.departure_contests";
    assert_eq!(text(&pool, contests).await, "0");
}

#[sqlx::test(migrations = false)]
async fn the_reason_of_a_contest_never_outlives_the_person_it_may_name(pool: PgPool) {
    let settling = settling(&pool, &["Cliente Um", "Cliente Dois"]).await;
    let (router, of_ana) = (&settling.router, &settling.of_ana);
    for (sale, contests_first) in settling.sales.iter().copied().zip([true, false]) {
        let name = if contests_first {
            "Vera Um"
        } else {
            "Vera Dois"
        };
        let vera = register(router, of_ana, name, Some("agency")).await;
        let taken_out = "INSERT INTO customers.activities (id, workspace_id, deal_id, contact_id, kind, details, \
            occurred_at, created_at, updated_at) SELECT gen_random_uuid(), workspace_id, $1, id, 'party_removed', \
            '{\"role\":{\"role\":\"seller\"}}', now(), now(), now() FROM customers.contacts WHERE id = $2";
        let taken_out = sqlx::query(taken_out).bind(sale).bind(vera);
        assert_eq!(taken_out.execute(&pool).await.unwrap().rows_affected(), 1);
        // Every search for who was in a deal counts on it: no line of the history is ever removed.
        let line = "SELECT id::text FROM customers.activities WHERE kind = 'party_removed' \
            ORDER BY created_at DESC LIMIT 1";
        let line = format!("/api/activities/{}", text(&pool, line).await);
        assert_eq!(
            call(router, of_ana, "DELETE", &line, Value::Null).await.0,
            404
        );
        let uri = format!("/api/contacts/{vera}/anonymize");
        let erase = call(router, of_ana, "POST", &uri, json!({ "name": name }));
        let contest = settling.contest(sale);
        let (first, second) = if contests_first {
            one_behind_the_other(&pool, contest, erase).await
        } else {
            one_behind_the_other(&pool, erase, contest).await
        };
        assert_eq!((first.0, second.0), (204, 204), "{} {}", first.1, second.1);
    }
    let kept = "SELECT count(*)::text || ' ' || count(reason) FROM customers.departure_contests";
    assert_eq!(text(&pool, kept).await, "2 0");
}

#[sqlx::test(migrations = false)]
async fn the_departures_of_an_agency_are_read_in_pages_from_the_newest(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let (workspace_id, people) = agency(&pool).await;
    let of_ana = leave_holding(&pool, (&router, &app), (workspace_id, &people), &[]).await;
    let caio = &people[2];
    let mine = preview(&router, &caio.sign_in(&router).await, "").await;
    let caio_id = member_of(&pool, caio).await;
    let left = leave(&app, workspace_id, caio, caio_id, version(&mine)).await;
    left.unwrap();
    let newest = text(
        &pool,
        "SELECT string_agg(id::text, ' ' ORDER BY left_at DESC) FROM customers.departures",
    )
    .await;
    let mut listed = Vec::new();
    for page in 1..=3 {
        let uri = format!("/api/member-departures?per_page=1&page={page}");
        let (status, read) = get_as(&router, &of_ana, &uri).await;
        assert_eq!(status, 200, "{read}");
        assert_eq!(read["meta"]["total"], 2);
        let rows = read["data"].as_array().unwrap().iter();
        listed.push(
            rows.map(|row| row["id"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(listed.concat().join(" "), newest);
    assert_eq!(listed.iter().map(Vec::len).collect::<Vec<_>>(), [1, 1, 0]);
}

#[sqlx::test(migrations = false)]
async fn a_hold_says_that_someone_already_out_of_the_deal_leaves_too(pool: PgPool) {
    let settling = settling(&pool, &["Cliente Fora", "Cliente Dentro"]).await;
    let [of_who_is_out, sale] = settling.sales[..] else {
        panic!("{:?}", settling.sales);
    };
    let hold_of = async |deal: Uuid| {
        let uri = format!("/api/deals/{deal}");
        let (_, read) = get_as(&settling.router, &settling.of_ana, &uri).await;
        let hold = &read["data"]["hold"];
        let named = hold["leaving_contact_ids"].as_array().unwrap().len();
        json!([hold["customer_leaves"], named, hold["leaves_outside_deal"]])
    };
    assert_eq!(hold_of(sale).await, json!([true, 1, false]));

    let agencys = register(
        &settling.router,
        &settling.of_ana,
        "Cliente da imobiliária",
        Some("agency"),
    )
    .await;
    let taken_out =
        sqlx::query("UPDATE customers.deal_parties SET contact_id = $2 WHERE deal_id = $1")
            .bind(of_who_is_out)
            .bind(agencys)
            .execute(&pool)
            .await
            .unwrap();
    assert_eq!(taken_out.rows_affected(), 1);
    assert_eq!(hold_of(sale).await, json!([true, 1, true]));
    assert_eq!(hold_of(of_who_is_out).await, json!([true, 0, true]));

    let (status, answer) = settling.release(sale).await;
    assert_eq!(status, 204, "{answer}");
    let left = "SELECT count(*)::text FROM customers.departure_contacts WHERE left_at IS NOT NULL";
    assert_eq!(text(&pool, left).await, "2");
}

/// The individual account never had rentals, and the switch is already off when they arrive.
#[sqlx::test(migrations = false)]
async fn a_rental_deal_that_leaves_arrives_in_the_rental_funnel(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let config = AuthConfig {
        rent_funnel_enabled: true,
        ..auth_config()
    };
    let on = crate::tests::properties::configured(&app, config);
    let (agency_id, [_, bia, _]) = agency(&pool).await;
    let of_bia = bia.sign_in(&on).await;
    let bia_id = member_of(&pool, &bia).await;
    let tenant = register(&on, &of_bia, "Inquilina Inventada", Some("me")).await;
    let (_, stages) = get_as(&on, &of_bia, "/api/stages").await;
    let analysis = &stages["data"][11];
    assert_eq!(analysis["name"], "Análise cadastral");
    let rental = json!({ "contact_id": tenant, "stage_id": analysis["id"] });
    create(&on, &of_bia, "/api/deals", rental).await;

    let mine = preview(&on, &of_bia, "").await;
    leave(&app, agency_id, &bia, bia_id, version(&mine))
        .await
        .unwrap();
    let own_id = Uuid::now_v7();
    for sql in [
        "INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, created_at, updated_at) \
         SELECT $1, 'Conta Inventada', 'individual', 'cpf', '11144477735', now(), now() WHERE $2::uuid IS NOT NULL",
        "INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'owner', 'individual', now(), now())",
    ] {
        let run = sqlx::query(sql).bind(own_id).bind(bia.user_id);
        run.execute(&pool).await.unwrap();
    }
    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let context = customers_context(&app, &auth);
    let copies = customers::departure_copies(&context);
    copies.handle(clock::now()).await.unwrap();
    let arrivals = customers::departure_arrivals(&context);
    arrivals.handle(clock::now()).await.unwrap();

    let off = router(app.clone());
    let of_bia = bia.sign_in(&off).await;
    let (status, board) = get_as(&off, &of_bia, "/api/deals/board?funnel=rent").await;
    assert_eq!(status, StatusCode::OK, "{board}");
    assert_eq!(board["data"][4]["stage"]["name"], "Análise cadastral");
    assert_eq!(board["data"][4]["total"], 1);
}
