use axum::http::HeaderMap;

use super::*;

const SITE: &str = "https://www.exemplo.com.br";

pub(super) struct Answer {
    pub(super) status: u16,
    headers: HeaderMap,
    body: String,
}

pub(super) struct Visit<'a> {
    method: &'a str,
    key: &'a str,
    origin: Option<&'a str>,
    ip: u8,
    cookies: &'a str,
    body: String,
}

impl<'a> Visit<'a> {
    pub(super) fn new(key: &'a str, body: Value) -> Self {
        Self {
            method: "POST",
            key,
            origin: Some(SITE),
            ip: 1,
            cookies: "",
            body: body.to_string(),
        }
    }

    pub(super) async fn send(self, router: &Router) -> Answer {
        let mut request = Request::builder()
            .method(self.method)
            .uri(format!("/api/public/lead-forms/{}/leads", self.key))
            .header("content-type", "application/json")
            .header("sec-fetch-site", "cross-site")
            .header("cookie", self.cookies)
            .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, self.ip], 443))));
        if let Some(origin) = self.origin {
            request = request.header("origin", origin);
        }
        let request = request.body(Body::from(self.body)).unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        let (status, headers) = (response.status().as_u16(), response.headers().clone());
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Answer {
            status,
            headers,
            body: String::from_utf8(bytes.to_vec()).unwrap(),
        }
    }
}

pub(super) fn visitor(whatsapp: &str) -> Value {
    json!({
        "submission_id": Uuid::now_v7(),
        "name": "Visitante Secreto",
        "whatsapp": whatsapp,
        "email": "secreto@example.com",
        "message": "<a href=\"https://golpe.example\">Mensagem Secreta</a>",
        "property_of_interest": "Imóvel Secreto",
        "down_payment_cents": 5_000_000,
        "desired_installment_cents": null,
        "campaign": "Campanha Secreta",
        "utm_source": "utm-secreto",
        "page_url": format!("{SITE}/pagina-secreta?email=secreto@example.com"),
        "consent": true,
        "consent_version": 1,
        "website": null,
    })
}

fn with(mut body: Value, field: &str, value: Value) -> Value {
    body[field] = value;
    body
}

pub(super) async fn create_form(router: &Router, session: &str) -> Value {
    let body = json!({
        "name": "Contato",
        "intent": "buy",
        "sites": [format!("{SITE}/contato")],
        "consent_text": "Autorizo o contato.",
    });
    let (status, form) = call(router, session, "POST", "/api/lead-forms", body).await;
    assert_eq!(status, 201, "{form}");
    form["data"].clone()
}

async fn stored(pool: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM customers.leads")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_visitor_becomes_a_card_and_nothing_personal_reaches_outbox_audit_or_limits(
    pool: PgPool,
) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let form = create_form(&router, &ana).await;
    let key = form["key"].as_str().unwrap();
    assert_eq!(form["sites"], json!([SITE]));

    let first = visitor("62900000009");
    let mut answers = Vec::new();
    for body in [
        first.clone(),
        first,
        visitor("62900000009"),
        with(visitor("62900000008"), "website", json!("x")),
    ] {
        answers.push(Visit::new(key, body).send(&router).await);
    }
    for answer in &answers {
        assert_eq!((answer.status, &answer.body), (202, &answers[0].body));
        assert!(!answer.body.contains("Contato"), "{}", answer.body);
        assert_eq!(answer.headers["access-control-allow-origin"], SITE);
        assert!(
            !answer
                .headers
                .contains_key("access-control-allow-credentials")
        );
        assert!(!answer.headers.contains_key("set-cookie"));
    }
    assert_eq!(stored(&pool).await, 2);

    let (_, board) = call(&router, &ana, "GET", "/api/deals/board", json!({})).await;
    let novo = &board["data"][0];
    assert_eq!(
        (&novo["stage"]["kind"], &novo["total"]),
        (&json!("new"), &json!(1))
    );
    let card = &novo["deals"][0];
    assert_eq!(card["possible_duplicate"], false);
    assert_eq!(card["assignees"][0]["name"], "Pessoa Inventada");
    let uri = format!("/api/deals/{}", card["id"].as_str().unwrap());
    let (_, deal) = call(&router, &ana, "GET", &uri, json!({})).await;
    assert_eq!(deal["data"]["leads"].as_array().unwrap().len(), 2);
    assert_eq!(deal["data"]["leads"][0]["source"], "site");
    let uri = format!("{uri}/timeline?type=history");
    let (_, timeline) = call(&router, &ana, "GET", &uri, json!({})).await;
    let entries = timeline["data"].as_array().unwrap();
    let sent = entries.iter().filter(|entry| entry["type"] == "site_form");
    assert_eq!(sent.count(), 2);
    assert_eq!(entries[0]["form_name"], "Contato");
    assert_eq!(entries[0]["author"], Value::Null);
    assert_eq!(entries[0]["deal"]["id"], card["id"]);
    assert!(entries[0]["text"].as_str().unwrap().starts_with("<a href"));
    let contact = deal["data"]["parties"][0]["contact_id"].as_str().unwrap();
    let uri = format!("/api/contacts/{contact}");
    let (_, record) = call(&router, &ana, "GET", &uri, json!({})).await;
    assert_eq!(record["data"]["legal_basis"], "consent");
    let (_, consents) = call(&router, &ana, "GET", &format!("{uri}/consents"), json!({})).await;
    assert_eq!(consents["meta"]["total"], 2);
    assert_eq!(consents["data"][0]["text"], "Autorizo o contato.");
    assert_eq!(
        consents["data"][0]["page_url"],
        format!("{SITE}/pagina-secreta")
    );

    dispatch_all(&app).await;
    let channel: String =
        sqlx::query_scalar("SELECT DISTINCT channel FROM audit.records WHERE entity = 'lead'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(channel, "system");
    let seen: String = sqlx::query_scalar(
        "SELECT (SELECT string_agg(o::text, ' ') FROM kernel.outbox o) \
         || (SELECT string_agg(a::text, ' ') FROM audit.records a) \
         || (SELECT string_agg(l::text, ' ') FROM auth.rate_limits l)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    for original in ["ecret", "62900000009", "golpe", "192.0.2.1"] {
        assert!(!seen.contains(original), "{original}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn only_the_sites_of_an_active_form_are_answered(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let form = create_form(&router, &ana).await;
    let old_key = form["key"].as_str().unwrap();
    let uri = format!("/api/lead-forms/{}", form["id"].as_str().unwrap());

    let preflight = |origin| Visit {
        method: "OPTIONS",
        origin,
        ..Visit::new(old_key, json!({}))
    };
    let allowed = preflight(Some(SITE)).send(&router).await;
    assert_eq!(allowed.status, 204);
    assert_eq!(allowed.headers["access-control-allow-origin"], SITE);
    assert_eq!(allowed.headers["access-control-allow-methods"], "POST");
    assert_eq!(
        allowed.headers["access-control-allow-headers"],
        "content-type"
    );
    assert!(
        !allowed
            .headers
            .contains_key("access-control-allow-credentials")
    );

    for origin in [
        None,
        Some("null"),
        Some("https://golpe.example"),
        Some("http://localhost:3000"),
    ] {
        let refused = Visit {
            origin,
            cookies: &ana,
            ..Visit::new(old_key, visitor("62900000009"))
        };
        for answer in [
            preflight(origin).send(&router).await,
            refused.send(&router).await,
        ] {
            assert_eq!(answer.status, 403, "{origin:?}");
            assert!(!answer.headers.contains_key("access-control-allow-origin"));
        }
    }

    let refused = Visit::new(
        old_key,
        with(visitor("62900000009"), "consent", json!(false)),
    );
    let refused = refused.send(&router).await;
    assert_eq!(refused.status, 422);
    assert_eq!(refused.headers["access-control-allow-origin"], SITE);
    let huge = with(
        visitor("62900000009"),
        "message",
        json!("a".repeat(16 * 1024)),
    );
    assert_eq!(Visit::new(old_key, huge).send(&router).await.status, 422);

    let replace = format!("{uri}/key");
    let (status, form) = call(&router, &ana, "PUT", &replace, json!({ "version": 1 })).await;
    assert_eq!(status, 200);
    let new_key = form["data"]["key"].as_str().unwrap();
    let edit = json!({ "version": 2, "consent_text": "Outro texto" });
    assert_eq!(call(&router, &ana, "PATCH", &uri, edit).await.0, 200);
    let old_text = visitor("62900000009");
    assert_eq!(
        Visit::new(new_key, old_text).send(&router).await.status,
        202
    );
    let off = json!({ "version": 3, "is_active": false });
    assert_eq!(call(&router, &ana, "PATCH", &uri, off).await.0, 200);

    let unknown = Uuid::now_v7().to_string();
    let mut bodies = Vec::new();
    for key in [old_key, new_key, unknown.as_str(), "x"] {
        let answer = Visit::new(key, visitor("62900000009")).send(&router).await;
        assert_eq!(answer.status, 404, "{key}");
        bodies.push(answer.body);
    }
    bodies.dedup();
    assert_eq!(bodies.len(), 1);
    assert_eq!(stored(&pool).await, 1);

    let cross_site = Request::post("/api/lead-forms")
        .header("origin", SITE)
        .header("cookie", &ana)
        .body(Body::empty())
        .unwrap();
    let blocked = router.clone().oneshot(cross_site).await.unwrap();
    assert_eq!(blocked.status(), StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn the_proof_is_what_the_number_showed_and_an_unknown_one_keeps_the_lead(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let owner = Person::ana(&pool).await;
    let ana = owner.sign_in(&router).await;
    let rename = async |name: &str| {
        sqlx::query(
            "INSERT INTO auth.broker_profiles (user_id, professional_name, created_at, updated_at) \
             VALUES ($1, $2, now(), now()) \
             ON CONFLICT (user_id) DO UPDATE SET professional_name = $2",
        )
        .bind(owner.user_id)
        .bind(name)
        .execute(&pool)
        .await
        .unwrap();
    };
    rename("Ana Imóveis").await;
    let form = create_form(&router, &ana).await;
    assert_eq!(form["is_notice_current"], true);
    assert_eq!(form["policy_name"], Value::Null);
    sqlx::query("UPDATE customers.lead_form_consents SET notice = NULL")
        .execute(&pool)
        .await
        .unwrap();
    let key = form["key"].as_str().unwrap();
    let uri = format!("/api/lead-forms/{}", form["id"].as_str().unwrap());
    let has_old_code = async || {
        let (_, list) = call(&router, &ana, "GET", "/api/lead-forms", json!({})).await;
        list["data"][0]["has_old_code"].clone()
    };
    let numbered = |version| with(visitor("62900000009"), "consent_version", version);
    let send = async |body: Value| {
        let version = body["consent_version"].clone();
        let mut visit = Visit::new(key, body);
        visit.ip = u8::try_from(stored(&pool).await + 1).unwrap();
        assert_eq!(visit.send(&router).await.status, 202, "{version}");
        sqlx::query("DELETE FROM auth.rate_limits")
            .execute(&pool)
            .await
            .unwrap();
    };
    assert_eq!(has_old_code().await, false);
    send(numbered(json!(1))).await;
    assert_eq!(has_old_code().await, false);

    let policy = "https://www.exemplo.com.br/privacidade";
    let edit = json!({ "version": 1, "policy_url": policy });
    let (status, edited) = call(&router, &ana, "PATCH", &uri, edit).await;
    assert_eq!(status, 200, "{edited}");
    assert_eq!(edited["data"]["consent_version"], 2);
    assert_eq!(edited["data"]["is_notice_current"], true);
    assert_eq!(edited["data"]["policy_name"], "Ana Imóveis");
    rename("Outro nome").await;
    assert_eq!(has_old_code().await, true);
    send(numbered(json!(2))).await;
    let mut absent = numbered(Value::Null);
    absent.as_object_mut().unwrap().remove("consent_version");
    let unknown = [
        json!(3),
        json!(0),
        json!(-1),
        json!(99_999_999_999_i64),
        json!(1.5),
        json!("x"),
        Value::Null,
    ];
    for version in unknown.clone() {
        send(numbered(version)).await;
    }
    send(absent).await;
    let edit = json!({ "version": 2, "policy_url": null });
    assert_eq!(call(&router, &ana, "PATCH", &uri, edit).await.0, 200);

    let contact: Uuid = sqlx::query_scalar("SELECT id FROM customers.contacts")
        .fetch_one(&pool)
        .await
        .unwrap();
    let uri = format!("/api/contacts/{contact}/consents");
    let (_, consents) = call(&router, &ana, "GET", &uri, json!({})).await;
    let proofs = consents["data"].as_array().unwrap();
    assert_eq!(consents["meta"]["total"], proofs.len());
    let unknown_text = "A pessoa marcou a autorização, mas não sabemos qual texto o site mostrou.";
    let (without_proof, proven) = proofs.split_at(unknown.len() + 1);
    for proof in without_proof {
        assert_eq!(proof["form_name"], "Contato");
        for field in [
            "consent_version",
            "text",
            "notice",
            "policy_url",
            "policy_name",
        ] {
            assert_eq!(proof[field], Value::Null);
        }
        assert_eq!(proof["note"], unknown_text);
    }
    let shown = |proof: &Value| {
        let fields = [
            "consent_version",
            "note",
            "text",
            "notice",
            "policy_url",
            "policy_name",
        ];
        json!(fields.map(|field| proof[field].clone()))
    };
    let text = "Autorizo o contato.";
    let expected = [
        json!([
            2,
            null,
            text,
            edited["data"]["notice"],
            policy,
            "Ana Imóveis"
        ]),
        json!([1, null, text, null, null, null]),
    ];
    assert_eq!(proven.iter().map(shown).collect::<Vec<_>>(), expected);

    let unproven = with(visitor("62900000008"), "consent_version", json!(9));
    send(unproven).await;
    let (id, basis): (Uuid, String) =
        sqlx::query_as("SELECT id, legal_basis FROM customers.contacts WHERE id <> $1")
            .bind(contact)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(basis, "pre_contract");
    let uri = format!("/api/contacts/{id}/exports");
    let (status, export) = call(&router, &ana, "POST", &uri, json!({})).await;
    assert_eq!(status, 200, "{export}");
    let proof = &export["data"]["consents"][0];
    assert_eq!(proof["note"], unknown_text);
    assert_eq!(proof["consent_version"], Value::Null);

    sqlx::query("UPDATE customers.lead_submissions SET accepted_at = now() - interval '31 days'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(has_old_code().await, false);
}

#[sqlx::test(migrations = false)]
async fn the_limits_hold_under_parallel_requests(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let form = create_form(&router, &ana).await;
    let key = form["key"].as_str().unwrap().to_string();
    let burst = async |same_ip: bool| {
        let mut visits = tokio::task::JoinSet::new();
        for index in 0..12_u8 {
            let (router, key) = (router.clone(), key.clone());
            visits.spawn(async move {
                let (ip, whatsapp) = if same_ip {
                    (200, format!("629000001{index:02}"))
                } else {
                    (index, "62900000009".to_string())
                };
                let visit = Visit::new(&key, visitor(&whatsapp));
                Visit { ip, ..visit }.send(&router).await
            });
        }
        visits.join_all().await
    };

    let answers = burst(true).await;
    let accepted = answers.iter().filter(|answer| answer.status == 202);
    assert_eq!(accepted.count(), 5);
    for refused in answers.iter().filter(|answer| answer.status != 202) {
        assert_eq!(refused.status, 429);
        assert!(refused.headers.contains_key("retry-after"));
        assert_eq!(refused.headers["access-control-allow-origin"], SITE);
    }
    assert_eq!(stored(&pool).await, 5);

    let answers = burst(false).await;
    assert!(answers.iter().all(|answer| answer.status == 202));
    assert_eq!(stored(&pool).await, 8);
}

#[sqlx::test(migrations = false)]
async fn only_owner_and_admin_manage_forms_and_never_those_of_another_workspace(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let router = router(pool.clone());
    let ana = Person::ana(&pool).await.sign_in(&router).await;
    let form = create_form(&router, &ana).await;
    let uri = format!("/api/lead-forms/{}", form["id"].as_str().unwrap());
    let key = form["key"].as_str().unwrap();
    let sent = Visit::new(key, visitor("62900000009")).send(&router).await;
    assert_eq!(sent.status, 202);
    let deal: Uuid = sqlx::query_scalar("SELECT id FROM customers.deals")
        .fetch_one(&pool)
        .await
        .unwrap();
    let contact: Uuid = sqlx::query_scalar("SELECT id FROM customers.contacts")
        .fetch_one(&pool)
        .await
        .unwrap();
    let mark = format!("/api/deals/{deal}/possible-duplicate");

    let bia = Person::bia(&pool, "owner").await;
    let session = bia.sign_in(&router).await;
    for (method, uri, body) in [
        (
            "PATCH",
            uri.clone(),
            json!({ "version": 1, "name": "Outro" }),
        ),
        ("PUT", format!("{uri}/key"), json!({ "version": 1 })),
        ("DELETE", mark.clone(), json!({})),
        (
            "GET",
            format!("/api/contacts/{contact}/consents"),
            json!({}),
        ),
    ] {
        let (status, _) = call(&router, &session, method, &uri, body).await;
        assert_eq!(status, 404, "{method} {uri}");
    }
    let (_, list) = call(&router, &session, "GET", "/api/lead-forms", json!({})).await;
    assert_eq!(list["meta"]["total"], 0);

    for (role, forms, customers) in [
        ("owner", 200, 404),
        ("admin", 200, 404),
        ("broker", 403, 404),
        ("assistant", 403, 404),
        ("finance", 403, 403),
    ] {
        sqlx::query("UPDATE auth.members SET role = $1 WHERE user_id = $2")
            .bind(role)
            .bind(bia.user_id)
            .execute(&pool)
            .await
            .unwrap();
        let (status, _) = call(&router, &session, "GET", "/api/lead-forms", json!({})).await;
        assert_eq!(status, forms, "{role}");
        let (status, _) = call(&router, &session, "DELETE", &mark, json!({})).await;
        assert_eq!(status, customers, "{role}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_form_of_a_suspended_account_answers_as_one_that_is_off(pool: PgPool) {
    let router = router(app_role_pool(&pool).await);
    let ana = Person::ana(&pool).await;
    let session = ana.sign_in(&router).await;
    let form = create_form(&router, &session).await;
    let key = form["key"].as_str().unwrap();
    let send = async |method: &'static str| {
        let visit = Visit {
            method,
            ..Visit::new(key, visitor("62900000009"))
        };
        visit.send(&router).await.status
    };

    for (sql, expected) in [
        (
            "UPDATE auth.workspaces SET suspended_at = now()",
            [404, 404, 0],
        ),
        (
            "UPDATE auth.workspaces SET suspended_at = NULL",
            [204, 202, 1],
        ),
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
        let answers = [send("OPTIONS").await, send("POST").await];
        assert_eq!(answers, expected[..2]);
        assert_eq!(stored(&pool).await, i64::from(expected[2]));
    }
}
