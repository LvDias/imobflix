use super::*;

async fn preview(router: &Router, session: &str, query: &str) -> Value {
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
    assert_eq!(waiting[0]["reasons"][0]["reason"], "proposal");
    assert_eq!(waiting[0]["reasons"][0]["ended_on"], Value::Null);
    assert_eq!(
        waiting[0]["other_deals"],
        json!([{ "id": other_sale, "property_title": "Outra casa" }])
    );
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
    for value in ["1234567", "7654321", "Inventada", "1980"] {
        assert!(!detail.to_string().contains(value), "{value}");
    }
    let (status, _) = get_as(&router, &of_ana, &uri).await;
    assert_eq!(status, 403);
}
