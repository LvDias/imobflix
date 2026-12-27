use customers::SendOwnerNoticeEmailsUseCase;

use super::*;

async fn notices(router: &Router, session: &str) -> Vec<Value> {
    let (status, page) = get_as(router, session, "/api/owner-notices?per_page=100").await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let data = page["data"].as_array().unwrap().clone();
    assert_eq!(page["meta"]["total"], json!(data.len()));
    data
}

fn kinds(notices: &[Value]) -> Vec<&str> {
    let kinds = notices.iter().map(|notice| notice["kind"].as_str());
    kinds.map(Option::unwrap).collect()
}

pub(super) async fn edit(router: &Router, session: &str, uri: &str, body: Value) {
    let body = with_version(router, session, uri, body).await;
    let (status, answer) = call(router, session, "PATCH", uri, body).await;
    assert_eq!(status, 200, "{uri} {answer}");
}

async fn assign(router: &Router, session: &str, contact: Uuid, member: Option<Uuid>) {
    let uri = format!("/api/contacts/{contact}");
    let body = with_version(router, session, &uri, json!({ "assignee_id": member })).await;
    let (status, answer) = call(router, session, "PUT", &format!("{uri}/assignee"), body).await;
    assert_eq!(status, 200, "{answer}");
}

async fn readable_previous(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(previous_value) FROM customers.owner_notices")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn who_brought_the_customer_is_told_what_others_did_and_keeps_the_old_whatsapp(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let [member_ana, member_bia, member_caio] = [
        member_of(&pool, &ana).await,
        member_of(&pool, &bia).await,
        member_of(&pool, &caio).await,
    ];
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let of_house = register(&router, &of_bia, "Da casa", Some("agency")).await;
    let uri = format!("/api/contacts/{contact}");
    let (_, first) = get_as(&router, &of_bia, &uri).await;
    edit(
        &router,
        &of_bia,
        &uri,
        json!({ "email": "antigo@example.com" }),
    )
    .await;
    edit(
        &router,
        &of_ana,
        &format!("/api/contacts/{of_house}"),
        json!({ "name": "Outro" }),
    )
    .await;
    edit(&router, &of_ana, &uri, json!({ "name": "Cliente da Bia" })).await;
    assert_eq!(notices(&router, &of_bia).await, Vec::<Value>::new());

    let change = json!({
        "name": "Nome trocado", "whatsapp": "62900001111", "email": null, "profession": "Arquiteta",
    });
    edit(&router, &of_ana, &uri, change).await;
    assign(&router, &of_ana, contact, Some(member_caio)).await;
    edit(&router, &of_caio, &uri, json!({ "city": "Goiânia" })).await;
    let (status, exported) = call(
        &router,
        &of_ana,
        "POST",
        &format!("{uri}/exports"),
        Value::Null,
    )
    .await;
    assert_eq!(status, 200, "{exported}");

    let told = notices(&router, &of_bia).await;
    let expected = [
        "contact_exported",
        "contact_edited",
        "contact_assigned",
        "contact_edited",
    ];
    assert_eq!(kinds(&told), expected);
    let actors: Vec<&Value> = told.iter().map(|notice| &notice["actor_id"]).collect();
    let [ana_id, caio_id] = [json!(member_ana), json!(member_caio)];
    assert_eq!(actors, [&ana_id, &caio_id, &ana_id, &ana_id]);
    let about = &told[3]["about"];
    assert_eq!(about["contact_id"], json!(contact));
    assert_eq!(about["contact_name"], "Nome trocado");
    assert_eq!(
        about["fields"],
        json!(["email", "name", "profession", "whatsapp"])
    );
    let previous = json!({
        "name": "Cliente da Bia", "whatsapp": first["data"]["whatsapp"], "email": "antigo@example.com",
    });
    assert_eq!(about["previous"], previous);
    assert_eq!(told[1]["about"]["fields"], json!(["address"]));
    assert_eq!(told[1]["about"]["previous"], Value::Null);
    for session in [&of_ana, &of_caio] {
        assert_eq!(notices(&router, session).await, Vec::<Value>::new());
    }
    let kept = &exported["data"]["previous_contacts"];
    assert_eq!(kept.as_array().unwrap().len(), 1);
    assert_eq!(kept[0]["whatsapp"], previous["whatsapp"]);
    assert!(!kept.to_string().contains(&member_bia.to_string()));

    let (_, timeline) = get_as(&router, &of_caio, &format!("{uri}/timeline")).await;
    let timeline = timeline["data"].to_string();
    for kind in ["contact_edited", "contact_assigned"] {
        assert!(timeline.contains(kind), "{timeline}");
    }
    let stored: String = sqlx::query_scalar(
        "SELECT (SELECT string_agg(a::text, ' ') FROM customers.activities a) \
         || (SELECT string_agg(n::text, ' ') FROM customers.owner_notices n)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for secret in ["antigo@example.com", "Cliente da Bia", "Nome trocado"] {
        assert!(
            !timeline.contains(secret) && !stored.contains(secret),
            "{secret}"
        );
    }

    let first = told[0]["id"].clone();
    let seen = json!({ "ids": [first] });
    for session in [&of_caio, &of_bia] {
        let marked = call(
            &router,
            session,
            "POST",
            "/api/owner-notices/seen",
            seen.clone(),
        )
        .await;
        assert_eq!(marked.0, 204);
        let (_, unseen) = get_as(
            &router,
            &of_bia,
            "/api/owner-notices?unseen=true&per_page=2",
        )
        .await;
        let left = if session == &of_bia { 3 } else { 4 };
        assert_eq!(unseen["meta"]["total"], json!(left));
        assert_eq!(unseen["data"].as_array().unwrap().len(), 2);
    }
    for (filter, expected) in [("", &told[..]), ("&unseen=true", &told[1..])] {
        let mut paged = Vec::new();
        for page in 1..=3 {
            let uri = format!("/api/owner-notices?per_page=2&page={page}{filter}");
            let (_, answer) = get_as(&router, &of_bia, &uri).await;
            assert_eq!(answer["meta"]["total"], json!(expected.len()), "{uri}");
            let rows = answer["data"].as_array().unwrap();
            paged.extend(rows.iter().map(|notice| notice["id"].clone()));
        }
        let expected: Vec<Value> = expected.iter().map(|notice| notice["id"].clone()).collect();
        assert_eq!(paged, expected, "{filter}");
    }
    let many = json!({ "ids": vec![Uuid::now_v7(); 101] });
    let refused = call(&router, &of_bia, "POST", "/api/owner-notices/seen", many).await;
    assert_eq!(field_of(&refused), (422, Some("ids")));

    let ask = format!("{uri}/ownership-requests");
    let (_, asked) = call(&router, &of_ana, "POST", &ask, json!({})).await;
    let accept = with_version(&router, &of_bia, &uri, json!({})).await;
    let accept_uri = format!("/api/ownership-requests/{}/accept", id_of(&asked));
    let (status, answer) = call(&router, &of_bia, "POST", &accept_uri, accept).await;
    assert_eq!(status, 204, "{answer}");
    let told = notices(&router, &of_bia).await;
    assert_eq!(kinds(&told)[0], "request_opened");
    assert_eq!(told.len(), 5);
    for notice in &told {
        assert_eq!(notice["about"], Value::Null);
    }
    assert_eq!(readable_previous(&pool).await, 0);

    let before = told.len();
    let ask = format!("/api/contacts/{of_house}/ownership-requests");
    create(&router, &of_bia, &ask, json!({})).await;
    assign(&router, &of_ana, of_house, Some(member_caio)).await;
    let told = notices(&router, &of_bia).await;
    assert_eq!(told.len(), before + 1);
    assert_eq!(kinds(&told)[0], "request_cancelled");
    assert_eq!(told[0]["actor_id"], Value::Null, "{told:?}");
}

#[sqlx::test(migrations = false)]
async fn what_happens_to_a_deal_is_told_to_who_brought_its_customer(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let contact = register(&router, &of_bia, "Cliente da Bia", Some("me")).await;
    let body = json!({ "contact_id": contact, "property_title": "Casa azul" });
    let deal = create(&router, &of_bia, "/api/deals", body).await;
    let uri = format!("/api/deals/{deal}");
    let [_, documentation] = stages_of(&router, &of_ana).await;

    let changes = json!({ "property_title": "Casa verde", "value_cents": 50_000_000 });
    edit(&router, &of_bia, &uri, json!({ "description": "Só minha" })).await;
    edit(&router, &of_ana, &uri, changes).await;
    let place = json!({ "stage_id": documentation, "place": "first" });
    on_deal(&router, &of_ana, deal, "place", place.clone()).await;
    on_deal(&router, &of_ana, deal, "place", place).await;
    let told = notices(&router, &of_bia).await;
    assert_eq!(kinds(&told), ["deal_moved", "deal_edited"]);
    let about = &told[1]["about"];
    assert_eq!(
        about["deal"],
        json!({ "id": deal, "property_title": "Casa verde" })
    );
    assert_eq!(about["fields"], json!(["property_title", "value_cents"]));
    assert_eq!(told[0]["about"]["fields"], json!([]));

    let only_ana = json!({ "assignee_ids": [member_of(&pool, &ana).await] });
    edit(&router, &of_ana, &uri, only_ana).await;
    let lost = json!({ "reason": "price" });
    on_deal(&router, &of_ana, deal, "lose", lost).await;
    let told = notices(&router, &of_bia).await;
    assert_eq!(kinds(&told)[..2], ["deal_lost", "deal_edited"]);
    let left: Vec<&Value> = told.iter().map(|notice| &notice["left_deal"]).collect();
    assert_eq!(left, [false, true, false, false]);
    for notice in &told {
        assert_eq!(notice["about"]["contact_name"], "Cliente da Bia");
        assert_eq!(notice["about"]["deal"], Value::Null);
        assert_eq!(notice["about"]["fields"], json!([]));
    }
    let (_, timeline) = get_as(&router, &of_ana, &format!("{uri}/timeline")).await;
    let edited: Vec<&Value> = timeline["data"].as_array().unwrap().iter().collect();
    let edited: Vec<String> = edited.iter().map(|entry| entry.to_string()).collect();
    let edited: Vec<&String> = edited
        .iter()
        .filter(|entry| entry.contains("deal_edited"))
        .collect();
    assert_eq!(edited.len(), 1, "{edited:?}");
    assert!(edited[0].contains("property_title") && !edited[0].contains("value_cents"));

    let buyer = json!({
        "name": "Comprador da Bia", "whatsapp": "62987654322", "ownership": "me", "rg": "1234567",
        "document": { "type": "cpf", "value": "52998224725" },
        "zip_code": "74000000", "street": "Rua das Flores", "number": "10",
        "district": "Centro", "city": "Goiânia", "state": "GO",
    });
    let buyer = create(&router, &of_bia, "/api/contacts", buyer).await;
    let sale = json!({ "contact_id": buyer, "property_title": "Casa Inventada" });
    let sale = create(&router, &of_bia, "/api/deals", sale).await;
    let close = json!({
        "property_title": "Casa Inventada", "sale_value_cents": 35_000_000,
        "fee": { "amount_cents": 910_000 }, "closed_on": "2026-12-20",
    });
    on_deal(&router, &of_ana, sale, "close", close).await;
    let again = json!({ "reason": "Voltou atrás", "stage_id": documentation });
    on_deal(&router, &of_ana, sale, "reopen", again).await;
    let told = notices(&router, &of_bia).await;
    let told: Vec<Value> = told
        .into_iter()
        .filter(|notice| notice["about"]["contact_id"] == json!(buyer))
        .collect();
    let told = kinds(&told);
    assert_eq!(told[0], "deal_reopened", "{told:?}");
    assert!(told.contains(&"deal_closed"), "{told:?}");

    let before = notices(&router, &of_bia).await.len();
    let house = register(&router, &of_ana, "Da casa", Some("agency")).await;
    let parties = json!([
        { "contact_id": house, "role": "buyer" }, { "contact_id": buyer, "role": "seller" },
    ]);
    let shared = json!({ "contact_id": house });
    let shared = create(&router, &of_ana, "/api/deals", shared).await;
    let both = json!({ "parties": parties, "property_title": "Outra casa" });
    edit(&router, &of_ana, &format!("/api/deals/{shared}"), both).await;
    let after = notices(&router, &of_bia).await.len();
    assert_eq!(after, before, "only a seller: the deal follows the buyer");

    let ask = format!("/api/contacts/{buyer}/ownership-requests");
    let request = create(&router, &of_ana, &ask, json!({})).await;
    let cancel = format!("/api/ownership-requests/{request}/cancel");
    let (status, answer) = call(&router, &of_ana, "POST", &cancel, Value::Null).await;
    assert_eq!(status, 204, "{answer}");
    let told = notices(&router, &of_bia).await;
    assert_eq!(kinds(&told)[..2], ["request_cancelled", "request_opened"]);
    assert_eq!(told[0]["actor_id"], json!(member_of(&pool, &ana).await));
}

#[sqlx::test(migrations = false)]
async fn a_merge_by_the_agency_keeps_what_was_lost_and_anonymizing_erases_it(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let (_, [ana, bia, _]) = agency(&pool).await;
    let [of_ana, of_bia] = [ana.sign_in(&router).await, bia.sign_in(&router).await];
    let person = |name: &str, whatsapp: &str| json!({ "name": name, "whatsapp": whatsapp, "ownership": "me" });
    let kept = create(
        &router,
        &of_bia,
        "/api/contacts",
        person("Fica", "62987650001"),
    )
    .await;
    let gone = create(
        &router,
        &of_bia,
        "/api/contacts",
        person("Sai", "62987650002"),
    )
    .await;
    let edited = json!({ "whatsapp": "62987650003" });
    edit(&router, &of_ana, &format!("/api/contacts/{gone}"), edited).await;
    let merge = json!({ "version": 1, "other_id": gone, "other_version": 2 });
    let uri = format!("/api/contacts/{kept}");
    let (status, answer) = call(&router, &of_ana, "POST", &format!("{uri}/merge"), merge).await;
    assert!(status < 300, "{status} {answer}");

    let told = notices(&router, &of_bia).await;
    assert_eq!(kinds(&told), ["contact_merged", "contact_edited"]);
    assert_eq!(told[0]["about"]["previous"]["name"], "Sai");
    assert_eq!(told[0]["about"]["previous"]["whatsapp"], "+5562987650003");
    assert_eq!(told[1]["about"]["contact_id"], json!(kept));
    assert_eq!(told[1]["about"]["previous"]["whatsapp"], "+5562987650002");

    let (_, exported) = call(
        &router,
        &of_ana,
        "POST",
        &format!("{uri}/exports"),
        Value::Null,
    )
    .await;
    assert_eq!(
        exported["data"]["previous_contacts"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let fields: [(&str, &[u8]); 2] = [("reason", b"x"), ("current_password", PASSWORD.as_bytes())];
    let (status, answer) =
        super::erasure_requests::ask_to_erase(&router, &of_ana, kept, &fields).await;
    assert_eq!(status, 201, "{answer}");
    super::erasure_requests::days_later(&pool, 6).await;
    assert_eq!(readable_previous(&pool).await, 0);
    let told = notices(&router, &of_bia).await;
    assert!(
        told.iter().all(|notice| notice["about"] == Value::Null),
        "{told:?}"
    );
}

#[sqlx::test(migrations = false)]
async fn at_most_one_email_a_day_and_never_with_the_name_of_a_customer(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let emails = Arc::new(InMemoryEmailGateway::default());
    let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
    let router = router_with(app.clone(), emails.clone(), whatsapp.clone());
    let (workspace_id, [ana, bia, caio]) = agency(&pool).await;
    let [of_ana, of_bia, of_caio] = [
        ana.sign_in(&router).await,
        bia.sign_in(&router).await,
        caio.sign_in(&router).await,
    ];
    let of_the_bia = register(&router, &of_bia, "Reservado da Bia", Some("me")).await;
    let of_the_caio = register(&router, &of_caio, "Reservado do Caio", Some("me")).await;
    let before = emails.sent().len();
    let change = async |contact: Uuid, city: &str| {
        let uri = format!("/api/contacts/{contact}");
        edit(&router, &of_ana, &uri, json!({ "city": city })).await;
    };
    change(of_the_bia, "Anápolis").await;
    change(of_the_bia, "Trindade").await;

    let auth = auth_context(app.clone(), emails.clone(), whatsapp);
    let context = customers_context(&app, &auth);
    let worker = || {
        let mailer = EmailOwnerNoticeMailer {
            pool: app.clone(),
            email_gateway: emails.clone(),
            web_url: "https://imobflix.example".into(),
            has_properties: false,
        };
        customers::owner_notice_emails(&context, Arc::new(mailer))
    };
    let workers: [SendOwnerNoticeEmailsUseCase; 2] = [worker(), worker()];
    let midnight = clock::next_business_day_start(clock::now());
    let at = |hours: u64| midnight + Duration::from_secs(hours * 3600);
    // Arrives while the e-mail of nine o'clock goes out.
    sqlx::query(
        "UPDATE customers.owner_notices SET occurred_at = $1 \
         WHERE id = (SELECT id FROM customers.owner_notices ORDER BY id DESC LIMIT 1)",
    )
    .bind(at(10))
    .execute(&pool)
    .await
    .unwrap();
    workers[0].handle(at(7)).await.unwrap();
    assert_eq!(emails.sent().len(), before);

    emails.refuse(true);
    workers[0].handle(at(8)).await.unwrap();
    emails.refuse(false);
    assert_eq!(emails.sent().len(), before);
    let both = [workers[0].handle(at(9)), workers[1].handle(at(9))];
    let [one, other] = both;
    let (one, other) = tokio::join!(one, other);
    one.unwrap();
    other.unwrap();
    let sent = emails.sent().split_off(before);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, bia.email);
    let link = format!("https://imobflix.example/clientes/avisos?conta={workspace_id}\n");
    assert!(sent[0].text.contains(&link), "{}", sent[0].text);
    for hidden in ["Reservado", "Anápolis", "Trindade", "Pessoa Inventada"] {
        assert!(!sent[0].text.contains(hidden), "{}", sent[0].text);
    }

    workers[0].handle(at(11)).await.unwrap();
    assert_eq!(emails.sent().len(), before + 1, "one a day");
    workers[0].handle(at(24 + 9)).await.unwrap();
    let sent = emails.sent().split_off(before);
    assert_eq!(
        sent.len(),
        2,
        "what came after the e-mail goes the next day"
    );
    assert_eq!(sent[1].to, bia.email);
    workers[0].handle(at(48 + 9)).await.unwrap();
    assert_eq!(emails.sent().len(), before + 2, "nothing new to tell");
    change(of_the_bia, "Inhumas").await;
    let seen: Vec<Value> = notices(&router, &of_bia).await;
    let ids: Vec<&Value> = seen.iter().map(|notice| &notice["id"]).collect();
    let body = json!({ "ids": ids });
    call(&router, &of_bia, "POST", "/api/owner-notices/seen", body).await;
    change(of_the_caio, "Goiânia").await;
    sqlx::query("UPDATE auth.members SET deleted_at = now() WHERE user_id = $1")
        .bind(caio.user_id)
        .execute(&pool)
        .await
        .unwrap();
    workers[0].handle(at(72 + 9)).await.unwrap();
    assert_eq!(
        emails.sent().len(),
        before + 2,
        "seen, or no longer in the account"
    );

    // Removed as a person, and still a member.
    change(of_the_bia, "Goiânia").await;
    sqlx::query("UPDATE auth.users SET deleted_at = now() WHERE id = $1")
        .bind(bia.user_id)
        .execute(&pool)
        .await
        .unwrap();
    workers[0].handle(at(96 + 9)).await.unwrap();
    assert_eq!(emails.sent().len(), before + 2);
}

#[sqlx::test(migrations = false)]
async fn an_individual_account_tells_nobody_and_the_app_role_never_rewrites_a_notice(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let contact = register(&router, &session, "Cliente", None).await;
    let uri = format!("/api/contacts/{contact}");
    edit(&router, &session, &uri, json!({ "name": "Outro nome" })).await;
    let deal = json!({ "contact_id": contact });
    let deal = create(&router, &session, "/api/deals", deal).await;
    let title = json!({ "property_title": "Casa" });
    edit(&router, &session, &format!("/api/deals/{deal}"), title).await;
    for (method, uri) in [
        ("GET", "/api/owner-notices"),
        ("POST", "/api/owner-notices/seen"),
    ] {
        let refused = call(&router, &session, method, uri, json!({ "ids": [] })).await;
        assert_eq!(refused.0, 403, "{uri}");
    }
    let written: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM customers.owner_notices) + (SELECT count(*) \
         FROM customers.activities WHERE kind IN ('contact_edited', 'deal_edited'))",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(written, 0);
    for sql in [
        "UPDATE customers.owner_notices SET actor_member_id = member_id",
        "UPDATE customers.owner_notices SET kind = 'deal_moved'",
    ] {
        let refused = sqlx::query(sql).execute(&app).await.unwrap_err();
        assert!(refused.to_string().contains("permission denied"), "{sql}");
    }
}

/// Each notice says in `fields` how it ends: the same in two accounts.
#[sqlx::test(migrations = false)]
async fn old_values_and_seen_notices_go_only_after_the_days_of_the_setting(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let now = clock::now();
    let ago = |days| now - time::Duration::days(days);
    for workspace_id in [Uuid::now_v7(), Uuid::now_v7()] {
        for (ends, occurred, seen, how_many) in [
            ("whole, on the last day", 180, None, 1),
            ("empty, never seen", 181, None, 1),
            ("empty, seen on the last day", 400, Some(180), 1),
            ("whole, seen", 10, Some(9), 1),
            ("gone", 400, Some(181), 1_001),
        ] {
            sqlx::query(
                "INSERT INTO customers.owner_notices (id, workspace_id, member_id, contact_id, kind, actor_member_id, \
                 fields, previous_value, occurred_at, seen_at) SELECT gen_random_uuid(), $1, gen_random_uuid(), \
                 gen_random_uuid(), 'contact_edited', gen_random_uuid(), ARRAY[$2], '\\x01', $3, $4 \
                 FROM generate_series(1, $5)",
            )
            .bind(workspace_id)
            .bind(ends)
            .bind(ago(occurred))
            .bind(seen.map(ago))
            .bind(how_many)
            .execute(&pool)
            .await
            .unwrap();
        }
    }
    let auth = auth_context(app.clone(), Arc::default(), Arc::default());
    let erase = async |kept_for| {
        let context = CustomersContext {
            owner_notice_retention: kept_for,
            ..customers_context(&app, &auth)
        };
        customers::old_notices(&context).handle(now).await.unwrap();
    };
    erase(None).await;
    assert_eq!(readable_previous(&pool).await, 2 * 1_005);

    erase(Some(time::Duration::days(180))).await;
    let left: Vec<(String, bool, i64)> = sqlx::query_as(
        "SELECT fields[1], previous_value IS NOT NULL, count(DISTINCT workspace_id) FROM customers.owner_notices \
         GROUP BY 1, 2 ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let left: Vec<_> = left
        .iter()
        .map(|(ends, has_value, accounts)| (ends.as_str(), *has_value, *accounts))
        .collect();
    let expected = [
        ("empty, never seen", false, 2),
        ("empty, seen on the last day", false, 2),
        ("whole, on the last day", true, 2),
        ("whole, seen", true, 2),
    ];
    assert_eq!(left, expected);
}
