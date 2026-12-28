use std::io::{Cursor, Read, Write};

use axum::http::HeaderMap;
use zip::ZipArchive;

use super::*;

const URI: &str = "/api/me/data-copy";

pub(super) struct Copy {
    headers: HeaderMap,
    files: Vec<(String, Vec<u8>)>,
}

impl Copy {
    pub(super) fn json(&self) -> Value {
        serde_json::from_slice(&self.files[1].1).unwrap()
    }

    pub(super) fn everything(&self) -> String {
        let texts = self.files.iter().map(|(name, bytes)| {
            let text = String::from_utf8_lossy(bytes);
            format!("{name}\n{text}")
        });
        texts.collect()
    }
}

pub(super) async fn download(router: &Router, session: &str) -> Copy {
    let request = Request::post(URI)
        .header(header::COOKIE, session)
        .header(header::CONTENT_TYPE, "application/json")
        .header("sec-fetch-site", "same-origin")
        .extension(ConnectInfo(SocketAddr::from(([192, 0, 2, 1], 4000))))
        .body(Body::from(
            json!({ "current_password": PASSWORD }).to_string(),
        ))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let files = (0..archive.len()).map(|index| {
        let mut file = archive.by_index(index).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        (file.name().unwrap().to_string(), bytes)
    });
    Copy {
        headers,
        files: files.collect(),
    }
}

async fn run(pool: &PgPool, sql: &'static str) {
    sqlx::raw_sql(sql).execute(pool).await.unwrap();
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[sqlx::test(migrations = false)]
async fn the_file_has_all_of_the_person_and_nothing_of_anybody_else(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let caio = Person::insert(
        &pool,
        "caio@example.com",
        "+5562900000003",
        "39053344705",
        "owner",
    )
    .await;
    let duda = Person::insert(
        &pool,
        "duda@example.com",
        "+5562900000004",
        "15350946056",
        "owner",
    )
    .await;
    join_too(&pool, &ana, bia.workspace_id).await;
    join_too(&pool, &ana, caio.workspace_id).await;
    run(
        &pool,
        "UPDATE auth.users SET name = 'Colega ' || split_part(email, '@', 1) WHERE email <> 'ana@example.com'; \
         UPDATE auth.workspaces w SET name = 'Conta de ' || split_part(u.email, '@', 1) FROM auth.members m \
         JOIN auth.users u ON u.id = m.user_id WHERE m.workspace_id = w.id AND m.role = 'owner'; \
         INSERT INTO auth.terms_acceptances SELECT id, '0.1', now() FROM auth.users; \
         INSERT INTO auth.terms_acceptances SELECT id, 'termo-alheio', now() FROM auth.users WHERE email = 'duda@example.com'; \
         INSERT INTO auth.rule_acceptances (id, workspace_id, member_id, workspace_name, text_version, hold_days, accepted_at) \
         SELECT gen_random_uuid(), m.workspace_id, m.id, 'Regra de ' || w.name, 1, 45, now() FROM auth.members m \
         JOIN auth.workspaces w ON w.id = m.workspace_id; \
         INSERT INTO auth.previous_emails SELECT id, 'antigo.' || email, now() FROM auth.users",
    )
    .await;
    // Bia, of our team, refused Ana. The check of the others is of the others.
    run(
        &pool,
        "INSERT INTO auth.creci_checks (user_id, full_name, professional_name, document_type, document, creci_number, \
         creci_state, creci_type, decision, reason, message, decided_at, decided_by_user_id, barred_at, version, created_at, updated_at) \
         SELECT u.id, 'CRECI de ' || split_part(u.email, '@', 1), 'x', 'cpf', '00000000000', 'F-4321', 'GO', 'individual', 'refused', \
         'other', 'Motivo para ' || split_part(u.email, '@', 1), now(), team.id, now(), 1, now(), now() \
         FROM auth.users u JOIN auth.users team ON team.email = CASE WHEN u.email = 'bia@example.com' THEN 'duda@example.com' \
         ELSE 'bia@example.com' END; \
         INSERT INTO auth.creci_check_events (id, user_id, team_user_id, event, creci_number, creci_state, session_id, occurred_at) \
         SELECT gen_random_uuid(), user_id, decided_by_user_id, event, creci_number, creci_state, gen_random_uuid(), now() \
         FROM auth.creci_checks CROSS JOIN unnest(ARRAY['card_opened', 'card_shown']) AS event",
    )
    .await;
    sqlx::query(
        "UPDATE auth.members SET deleted_at = now() WHERE user_id = $1 AND workspace_id = $2",
    )
    .bind(ana.user_id)
    .bind(caio.workspace_id)
    .execute(&pool)
    .await
    .unwrap();

    let session = ana.sign_in(&router).await;
    let choice = json!({ "workspace_id": ana.workspace_id });
    send(&router, "PUT", "/api/active-workspace", &session, choice).await;
    for (method, uri, body) in [
        (
            "PUT",
            "/api/profile/identification",
            json!({ "version": 0, "full_name": "Ana Completa",
            "document": { "type": "cpf", "value": "529.982.247-25" } }),
        ),
        (
            "PUT",
            "/api/profile/creci",
            json!({ "version": 0, "number": "F-4321", "state": "GO", "type": "individual", "status": "active" }),
        ),
        (
            "PUT",
            "/api/profile/contact",
            json!({ "version": 0, "street": "Rua da Ana", "phones": ["62 3211-2233"] }),
        ),
        (
            "PUT",
            "/api/profile/bank-details",
            json!({ "version": 0, "bank_name": "Banco Inventado",
            "bank_account": "98765-4", "pix_key": { "type": "email", "value": "pix-ana@example.com" } }),
        ),
        (
            "PUT",
            "/api/marketing-consent",
            json!({ "granted": true, "version": "0.1" }),
        ),
        (
            "PUT",
            "/api/contact-changes/email",
            json!({ "email": "nova.ana@example.com", "current_password": PASSWORD }),
        ),
    ] {
        send(&router, method, uri, &session, body).await;
    }
    let card = |title: &str| {
        json!({ "name": "Painel", "cards": [{ "id": "a", "kind": "formula", "title": title,
            "width": 3, "height": 3, "text": "=1+1" }] })
    };
    let (status, _) = call(&router, &session, "POST", "/api/dashboards", card("Meta")).await;
    assert_eq!(status, 201);
    sqlx::query(
        "INSERT INTO dashboards.dashboards \
         SELECT gen_random_uuid(), workspace_id, id, 'Antigo', '[]', 1, now(), now() \
         FROM auth.members WHERE user_id = $1 AND deleted_at IS NOT NULL",
    )
    .bind(ana.user_id)
    .execute(&pool)
    .await
    .unwrap();
    let customer = json!({ "name": "Cliente Reservada", "whatsapp": "62987650001" });
    let (status, _) = call(&router, &session, "POST", "/api/contacts", customer).await;
    assert_eq!(status, 201);
    for other in [&bia, &caio, &duda] {
        let session = other.sign_in(&router).await;
        let body =
            json!({ "version": 0, "bank_name": "Banco do Colega", "bank_account": "11122-3" });
        send(&router, "PUT", "/api/profile/bank-details", &session, body).await;
        let reserved = card("Meta reservada");
        let (status, _) = call(&router, &session, "POST", "/api/dashboards", reserved).await;
        assert_eq!(status, 201);
    }
    let audits =
        "SELECT (SELECT count(*) FROM audit.records) + (SELECT count(*) FROM kernel.outbox)";
    let before: i64 = sqlx::query_scalar(audits).fetch_one(&pool).await.unwrap();

    let log = Log::default();
    let writer = log.clone();
    let copy = {
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        tracing::info!("the log is on");
        download(&router, &session).await
    };

    let headers = [
        header::CONTENT_TYPE,
        header::CONTENT_DISPOSITION,
        header::CACHE_CONTROL,
    ]
    .map(|name| copy.headers[name].to_str().unwrap());
    let disposition = "attachment; filename=\"meus-dados-imobflix.zip\"";
    assert_eq!(headers, ["application/zip", disposition, "no-store"]);
    let after: i64 = sqlx::query_scalar(audits).fetch_one(&pool).await.unwrap();
    assert_eq!(after, before, "an account heard about the copy");

    let json = copy.json();
    assert_eq!(json["registration"]["name"], "Pessoa Inventada");
    assert_eq!(json["registration"]["email"], ana.email);
    assert_eq!(json["registration"]["phone"], "+5562900000001");
    assert_eq!(json["profile"]["full_name"], "Ana Completa");
    assert_eq!(json["profile"]["document"], "52998224725");
    assert_eq!(json["profile"]["creci_number"], "F-4321");
    assert_eq!(json["profile"]["street"], "Rua da Ana");
    assert_eq!(json["bank_details"]["bank_account"], "98765-4");
    assert_eq!(json["bank_details"]["pix_key"], "pix-ana@example.com");
    assert_eq!(json["marketing_consent"]["granted"], true);
    let listed = |section: &str, key: &str| -> Vec<Value> {
        let records = json[section].as_array().unwrap().iter();
        records.map(|record| record[key].clone()).collect()
    };
    assert_eq!(listed("accounts", "name"), ["Conta de ana", "Conta de bia"]);
    assert_eq!(listed("accounts", "role"), ["owner", "admin"]);
    assert_eq!(json["accounts"][0]["document"], "52998224725");
    assert!(json["accounts"][1].get("document").is_none());
    assert_eq!(listed("left_accounts", "name"), ["Conta de caio"]);
    assert_eq!(json["left_accounts"][0].as_object().unwrap().len(), 3);
    assert_eq!(listed("dashboards", "name"), ["Painel", "Antigo"]);
    assert_eq!(
        listed("dashboards", "account"),
        ["Conta de ana", "Conta de caio"]
    );
    assert_eq!(json["dashboards"][0]["cards"], json!(["Meta: =1+1"]));
    assert_eq!(listed("terms_acceptances", "version"), ["0.1"]);
    let mut rules = listed("rule_acceptances", "agency_name");
    rules.sort_by_key(Value::to_string);
    assert_eq!(rules, ["Regra de Conta de ana", "Regra de Conta de bia"]);
    assert_eq!(
        listed("contact_changes", "address"),
        ["nova.ana@example.com"]
    );
    assert_eq!(listed("sessions", "current"), [true]);
    assert_eq!(listed("sessions", "gets_reminders"), [false]);
    assert_eq!(json["creci_check"]["full_name"], "CRECI de ana");
    assert_eq!(json["creci_check"]["message"], "Motivo para ana");
    assert_eq!(listed("creci_check_events", "event"), ["card_opened"]);
    let events = listed("security_events", "event");
    assert!(
        events.contains(&json!("bank_details_changed")),
        "{events:?}"
    );

    let secrets: Vec<String> = sqlx::query_scalar(
        "SELECT password_hash FROM auth.users UNION SELECT token_hash FROM auth.refresh_tokens \
         UNION SELECT code_hash FROM auth.verification_codes \
         UNION SELECT id::text FROM auth.users UNION SELECT id::text FROM auth.sessions \
         UNION SELECT id::text FROM auth.members UNION SELECT id::text FROM auth.workspaces \
         UNION SELECT session_id::text FROM auth.creci_check_events",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(secrets.len() > 10);
    let everything = copy.everything();
    let of_others = [
        "Colega",
        "Regra de Conta de caio",
        "CRECI de bia",
        "Motivo para caio",
        "bia@example.com",
        "caio@example.com",
        "duda",
        "antigo.",
        "11144477735",
        "39053344705",
        "62900000002",
        "Banco do Colega",
        "11122-3",
        "Cliente Reservada",
        "Meta reservada",
        "62987650001",
        "termo-alheio",
        PASSWORD,
        "$argon2",
        "__Host-",
        "http://",
        "https://",
    ];
    for hidden in of_others
        .into_iter()
        .chain(secrets.iter().map(String::as_str))
    {
        let line = everything.lines().find(|line| line.contains(hidden));
        assert_eq!(line, None, "the file has {hidden}");
    }
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("the log is on"));
    for private in ["52998224725", "98765-4", "pix-ana", "Rua da Ana", PASSWORD] {
        assert!(!log.contains(private), "the log has {private}");
    }
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn every_role_and_who_has_no_account_download_only_their_own(pool: PgPool) {
    let app = app_role_pool(&pool).await;
    let router = router(app.clone());
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    join_too(&pool, &bia, ana.workspace_id).await;
    let role_of_bia = async |role: &str| {
        sqlx::query("UPDATE auth.members SET role = $3 WHERE user_id = $1 AND workspace_id = $2")
            .bind(bia.user_id)
            .bind(ana.workspace_id)
            .bind(role)
            .execute(&pool)
            .await
            .unwrap();
        run(&pool, "DELETE FROM auth.rate_limits").await;
    };
    let session = bia.sign_in(&router).await;
    let (_, me) = get_as(&router, &session, URI).await;
    assert_eq!(me, json!({ "data": { "available_at": null } }));

    for role in ["admin", "broker", "finance", "assistant"] {
        role_of_bia(role).await;
        let copy = download(&router, &session).await;
        assert_eq!(copy.json()["registration"]["email"], bia.email, "{role}");
        let accounts = copy.json()["accounts"].as_array().unwrap().clone();
        assert_eq!(accounts.len(), 2, "{role}");
        assert!(accounts.iter().any(|account| account["role"] == role));
        assert!(!copy.everything().contains(ana.email), "{role}");
        assert!(!copy.everything().contains("52998224725"), "{role}");
    }
    run(&pool, "UPDATE auth.members SET deleted_at = now()").await;
    let copy = download(&router, &session).await;
    assert_eq!(copy.json()["accounts"], json!([]));
    assert_eq!(copy.json()["left_accounts"].as_array().unwrap().len(), 2);

    let request = Request::post(URI)
        .header(header::COOKIE, &session)
        .header(header::CONTENT_TYPE, "application/json")
        .header("sec-fetch-site", "cross-site")
        .body(Body::from("{}"))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    app.close().await;
}

/// Columns outside `auth` that name a person. Only the dashboards go in the file: the others are data of an account,
/// or, in `assistant`, of the chat: neither the conversations nor the acceptance of its text go.
/// `customers.departure*`: the person reads them in /departures; to be decided with the lawyer before departures are turned on.
const NAMES_A_PERSON: [&str; 23] = [
    "assistant.account_choices.member_id",
    "assistant.conversations.member_id",
    "assistant.model_calls.user_id",
    "assistant.person_acceptances.member_id",
    "assistant.personal_book_choices.member_id",
    "audit.records.actor_id",
    "customers.activities.action_user_id",
    "customers.broker_requests.answered_by_user_id",
    "customers.deal_assignees.user_id",
    "customers.deals.action_user_id",
    "customers.departure_requests.recorded_by_user_id",
    "customers.departure_wait_emails.user_id",
    "customers.departures.user_id",
    "customers.erasure_requests.requested_by_user_id",
    "customers.follow_ups.action_user_id",
    "customers.owner_notices.removed_user_ids",
    "customers.property_searches.recorded_by_user_id",
    "customers.referrals.recorded_by_user_id",
    "dashboards.dashboards.member_id",
    "finance.actions.user_id",
    "finance.charge_emails.user_id",
    "finance.statement_imports.user_id",
    "sites.sites.user_id",
];

#[sqlx::test(migrations = false)]
async fn a_new_column_that_names_a_person_is_decided_for_the_file(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT concat_ws('.', table_schema, table_name, column_name) COLLATE \"C\" AS name \
         FROM information_schema.columns \
         WHERE table_schema NOT IN ('auth', 'information_schema', 'pg_catalog') \
         AND (column_name LIKE '%user_id%' OR column_name = 'actor_id' \
         OR table_schema IN ('assistant', 'dashboards') AND column_name = 'member_id') ORDER BY name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        columns, NAMES_A_PERSON,
        "decide whether it goes in the file of \"Baixar meus dados\" (docs/product/legal-and-own-account.md)"
    );
}
