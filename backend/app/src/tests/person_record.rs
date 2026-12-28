use aws_lc_rs::hmac;

use super::*;

const URI: &str = "/api/me/security-events?per_page=100";
const NEW_PASSWORD: &str = "outrasenha2?";

struct Stack {
    pool: PgPool,
    router: Router,
    emails: Arc<InMemoryEmailGateway>,
    whatsapp: Arc<InMemoryWhatsAppGateway>,
}

pub(super) fn totp(secret: &str) -> String {
    let mut bits = 0_u64;
    let mut key = Vec::new();
    for (index, character) in secret.bytes().enumerate() {
        let digit = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"
            .iter()
            .position(|candidate| *candidate == character)
            .unwrap();
        bits = bits << 5 | digit as u64;
        if index % 8 == 7 {
            key.extend_from_slice(&bits.to_be_bytes()[3..]);
            bits = 0;
        }
    }
    let step = clock::now().unix_timestamp() / 30;
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &key);
    let tag = hmac::sign(&key, &step.to_be_bytes());
    let offset = usize::from(tag.as_ref()[19] & 0x0f);
    let number = u32::from_be_bytes(tag.as_ref()[offset..offset + 4].try_into().unwrap());
    format!("{:06}", (number & 0x7fff_ffff) % 1_000_000)
}

impl Stack {
    async fn new(pool: &PgPool) -> (Self, PgPool) {
        let app = app_role_pool(pool).await;
        let emails = Arc::new(InMemoryEmailGateway::default());
        let whatsapp = Arc::new(InMemoryWhatsAppGateway::default());
        let stack = Self {
            router: router_with(app.clone(), emails.clone(), whatsapp.clone()),
            pool: pool.clone(),
            emails,
            whatsapp,
        };
        (stack, app)
    }

    async fn run(&self, sql: &'static str) {
        sqlx::query(sql).execute(&self.pool).await.unwrap();
    }

    async fn state(&self) -> String {
        sqlx::query_scalar(
            "SELECT concat_ws(E'\\n', \
             (SELECT string_agg(t::text, ' ' ORDER BY t.id) FROM auth.users t), \
             (SELECT string_agg(t::text, ' ' ORDER BY t.id) FROM auth.sessions t), \
             (SELECT string_agg(t::text, ' ' ORDER BY t.id) FROM auth.two_factors t), \
             (SELECT string_agg(t::text, ' ' ORDER BY t.id) FROM auth.recovery_codes t), \
             (SELECT string_agg(t::text, ' ' ORDER BY t.id) FROM auth.notices t), \
             (SELECT string_agg(t::text, ' ' ORDER BY t::text) FROM auth.broker_profiles t), \
             (SELECT string_agg(t::text, ' ' ORDER BY t::text) FROM auth.contact_changes t), \
             (SELECT string_agg(t::text, ' ' ORDER BY t::text) FROM auth.recovery_links t), \
             (SELECT count(*) FROM auth.person_events))",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }

    async fn recovery_token(&self, email: &str) -> String {
        let body = json!({ "email": email });
        let (status, _) = post(&self.router, "/api/password-recoveries", "", body).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        for _ in 0..500 {
            for message in self.emails.sent() {
                if let Some((_, token)) = message.text.split_once("#token=")
                    && message.to == email
                {
                    return token.lines().next().unwrap().to_string();
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the link was not sent");
    }

    fn email_code(&self) -> String {
        self.emails
            .sent()
            .pop()
            .unwrap()
            .text
            .split(|character: char| !character.is_ascii_digit())
            .find(|digits| digits.len() == 6)
            .unwrap()
            .into()
    }

    async fn everything(&self, person: &Person, phone: &str) -> (String, Vec<&'static str>) {
        let router = &self.router;
        let first = person.sign_in(router).await;
        assert_eq!(
            post(router, "/api/sign-out", &first, json!({})).await.0,
            204
        );
        let copied = person.sign_in(router).await;
        let refresh = async || post(router, "/api/sessions/refresh", &copied, json!({})).await;
        assert_eq!(refresh().await.0, 204);
        sqlx::query(
            "UPDATE auth.refresh_tokens SET replaced_at = replaced_at - interval '10 seconds'",
        )
        .execute(&self.pool)
        .await
        .unwrap();
        assert_eq!(refresh().await.0, 401);
        let session = person.sign_in(router).await;
        let (status, _) = call(router, &session, "DELETE", "/api/sessions", json!({})).await;
        assert_eq!(status, 204);

        let session = person.sign_in(router).await;
        let body = json!({ "current_password": PASSWORD, "password": NEW_PASSWORD });
        let (status, _) = call(router, &session, "PUT", "/api/password", body).await;
        assert_eq!(status, 204);
        let token = self.recovery_token(person.email).await;
        let body = json!({ "token": token, "password": PASSWORD });
        let (status, _) = post(router, "/api/password-resets", "", body).await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        let session = person.sign_in(router).await;
        let api = async |method: &str, uri: &str, body| {
            send(router, method, uri, &session, body).await.1["data"].clone()
        };
        let setup = json!({ "current_password": PASSWORD });
        let setup = api("POST", "/api/two-factor", setup).await;
        let code = json!({ "code": totp(setup["secret"].as_str().unwrap()) });
        let codes = api("POST", "/api/two-factor/confirm", code).await["recovery_codes"].clone();
        let pending = person.sign_in(router).await;
        let body = json!({ "code": codes[0] });
        send(router, "POST", "/api/sign-in/second-step", &pending, body).await;
        let body = json!({ "current_password": PASSWORD, "code": codes[1] });
        api("POST", "/api/two-factor/disable", body).await;

        let email = format!("nova.{}", person.email);
        let body = json!({ "email": email, "current_password": PASSWORD });
        api("PUT", "/api/contact-changes/email", body).await;
        let body = json!({ "code": self.email_code() });
        api("POST", "/api/contact-changes/email/confirm", body).await;
        let body = json!({ "phone": phone, "current_password": PASSWORD });
        api("PUT", "/api/contact-changes/phone", body).await;
        let body = json!({ "code": self.whatsapp.sent().pop().unwrap().1 });
        api("POST", "/api/contact-changes/phone/confirm", body).await;

        sqlx::query(
            "UPDATE auth.person_events SET occurred_at = occurred_at - interval '1 day' WHERE user_id = $1",
        )
        .bind(person.user_id)
        .execute(&self.pool)
        .await
        .unwrap();
        let body = json!({ "current_password": PASSWORD });
        let (status, _) = call(router, &session, "POST", "/api/me/data-copy", body).await;
        assert_eq!(status, 200);
        for granted in [true, false] {
            let body = json!({ "granted": granted, "version": "0.1" });
            api("PUT", "/api/marketing-consent", body).await;
        }
        for enabled in [true, true, false, false] {
            let body = json!({ "enabled": enabled });
            let answer = api("PUT", "/api/me/morning-email", body).await;
            assert_eq!(answer["enabled"], enabled);
        }
        let events = vec![
            "session_started",
            "session_ended",
            "session_started",
            "session_ended_token_reused",
            "session_started",
            "all_sessions_ended",
            "session_started",
            "password_changed",
            "password_recovered",
            "session_started",
            "two_factor_enabled",
            "recovery_code_used",
            "session_started",
            "two_factor_disabled",
            "email_changed",
            "phone_changed",
            "data_downloaded",
            "marketing_consent_granted",
            "marketing_consent_withdrawn",
            "morning_email_turned_on",
            "morning_email_turned_off",
        ];
        (session, events)
    }

    async fn profile(&self, person: &Person, session: &str) -> Vec<&'static str> {
        let body = json!({ "workspace_id": person.workspace_id });
        send(&self.router, "PUT", "/api/active-workspace", session, body).await;
        for (method, uri, body) in [
            (
                "PUT",
                "/api/profile/identification",
                json!({ "version": 0, "full_name": "Nome Reservado",
                        "document": { "type": "cpf", "value": "529.982.247-25" } }),
            ),
            (
                "PUT",
                "/api/profile/contact",
                json!({ "version": 0, "street": "Rua Reservada", "phones": ["62 3211-2233"] }),
            ),
            (
                "PUT",
                "/api/profile/presentation",
                json!({ "version": 0, "experience": "Vivência reservada" }),
            ),
            (
                "PUT",
                "/api/profile/bank-details",
                json!({ "version": 0, "bank_name": "Banco Inventado",
                        "pix_key": { "type": "email", "value": "pix-reservado@example.com" } }),
            ),
            (
                "POST",
                "/api/profile/reveals",
                json!({ "field": "document" }),
            ),
            (
                "POST",
                "/api/profile/reveals",
                json!({ "field": "pix_key" }),
            ),
        ] {
            send(&self.router, method, uri, session, body).await;
        }
        vec![
            "profile_changed",
            "profile_changed",
            "profile_changed",
            "bank_details_changed",
            "profile_revealed",
            "profile_revealed",
        ]
    }
}

#[sqlx::test(migrations = false)]
async fn what_happens_to_a_login_is_read_only_by_the_person_whatever_the_accounts(pool: PgPool) {
    let (stack, app) = Stack::new(&pool).await;
    let one_account = Person::ana(&pool).await;
    let no_account = Person::bia(&pool, "owner").await;
    sqlx::query("UPDATE auth.members SET deleted_at = now() WHERE user_id = $1")
        .bind(no_account.user_id)
        .execute(&pool)
        .await
        .unwrap();
    let phone = "+5562900000003";
    let two_accounts =
        Person::insert(&pool, "caio@example.com", phone, "39053344705", "owner").await;
    join_too(&pool, &two_accounts, one_account.workspace_id).await;
    sqlx::query(
        "INSERT INTO audit.records (id, event_id, workspace_id, actor_id, channel, action, entity, entity_id, changes, occurred_at) \
         VALUES (gen_random_uuid(), gen_random_uuid(), $1, $2, 'web', 'created', 'session', $2, '{}', now() - interval '1 day')",
    )
    .bind(one_account.workspace_id)
    .bind(two_accounts.user_id)
    .execute(&pool)
    .await
    .unwrap();

    let mut records = Vec::new();
    for (person, phone, has_account) in [
        (&one_account, "62987654321", true),
        (&no_account, "62987654322", false),
        (&two_accounts, "62987654323", true),
    ] {
        let (session, mut events) = stack.everything(person, phone).await;
        if has_account {
            events.extend(stack.profile(person, &session).await);
        }
        records.push((session, events));
    }

    for (session, expected) in &records {
        let (status, body) = get_as(&stack.router, session, URI).await;
        assert_eq!(status, StatusCode::OK);
        let listed = body["data"].as_array().unwrap();
        let events: Vec<&str> = listed
            .iter()
            .rev()
            .map(|event| event["event"].as_str().unwrap())
            .collect();
        assert_eq!(&events, expected);
        assert_eq!(listed[0]["is_current_session"], true);
        for event in listed {
            let by_the_system = event["event"] == "session_ended_token_reused";
            assert_eq!(event["channel"] == "system", by_the_system, "{event}");
        }
    }
    let doc = serde_json::to_value(http::ApiDoc::openapi()).unwrap();
    let mut kinds: Vec<&str> = doc["components"]["schemas"]["SecurityEventKindDto"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|kind| kind.as_str().unwrap())
        .collect();
    kinds.sort_unstable();
    let mut seen = records[0].1.clone();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, kinds, "an event without a case in this test");

    assert_eq!(stack.count("SELECT count(*) FROM kernel.outbox").await, 0);
    let (_, audit) = get_as(&stack.router, &records[0].0, "/api/audit-records").await;
    assert_eq!(audit["meta"]["total"], 1);
    assert_eq!(audit["data"][0]["entity"], "session");
    assert_eq!(stack.count("SELECT count(*) FROM audit.records").await, 1);
    let changed = sqlx::query("UPDATE auth.person_events SET channel = 'system'")
        .execute(&app)
        .await;
    assert!(changed.is_err(), "the application can rewrite the record");
    sqlx::query("DELETE FROM auth.person_events")
        .execute(&app)
        .await
        .unwrap();
    app.close().await;
}

#[sqlx::test(migrations = false)]
async fn a_change_whose_event_cannot_be_written_never_happened(pool: PgPool) {
    let (stack, app) = Stack::new(&pool).await;
    let router = &stack.router;
    let ana = Person::ana(&pool).await;
    let bia = Person::bia(&pool, "owner").await;
    let ana_session = ana.sign_in(router).await;
    let bia_session = bia.sign_in(router).await;
    let setup = async |session: &str| {
        let body = json!({ "current_password": PASSWORD });
        let (_, setup) = send(router, "POST", "/api/two-factor", session, body).await;
        json!({ "code": totp(setup["data"]["secret"].as_str().unwrap()) })
    };
    let ana_code = setup(&ana_session).await;
    let bia_code = setup(&bia_session).await;
    let uri = "/api/two-factor/confirm";
    let (_, enabled) = send(router, "POST", uri, &bia_session, bia_code).await;
    let recovery_codes = &enabled["data"]["recovery_codes"];
    let bia_pending = bia.sign_in(router).await;
    let token = stack.recovery_token(bia.email).await;
    let body = json!({ "email": "nova.ana@example.com", "current_password": PASSWORD });
    let uri = "/api/contact-changes/email";
    send(router, "PUT", uri, &ana_session, body).await;
    let email_code = json!({ "code": stack.email_code() });
    let body = json!({ "phone": "62987654321", "current_password": PASSWORD });
    let uri = "/api/contact-changes/phone";
    send(router, "PUT", uri, &ana_session, body).await;
    let phone_code = json!({ "code": stack.whatsapp.sent().pop().unwrap().1 });

    let presentation = json!({ "version": 0, "experience": "Vivência inventada" });
    let bank = json!({ "version": 0, "bank_name": "Banco Inventado" });
    let reveal = json!({ "field": "bank_name" });
    let second_step = json!({ "code": recovery_codes[0] });
    let disable = json!({ "current_password": PASSWORD, "code": recovery_codes[1] });
    let reset = json!({ "token": token, "password": NEW_PASSWORD });
    let copy = json!({ "current_password": PASSWORD });
    for (session, method, uri, body) in [
        (&ana_session, "POST", "/api/me/data-copy", copy),
        (
            &ana_session,
            "PUT",
            "/api/profile/presentation",
            presentation,
        ),
        (&ana_session, "PUT", "/api/profile/bank-details", bank),
        (&ana_session, "POST", "/api/profile/reveals", reveal),
        (
            &ana_session,
            "POST",
            "/api/contact-changes/email/confirm",
            email_code,
        ),
        (
            &ana_session,
            "POST",
            "/api/contact-changes/phone/confirm",
            phone_code,
        ),
        (&ana_session, "POST", "/api/two-factor/confirm", ana_code),
        (
            &bia_pending,
            "POST",
            "/api/sign-in/second-step",
            second_step,
        ),
        (&bia_session, "POST", "/api/two-factor/disable", disable),
        (&bia_session, "POST", "/api/password-resets", reset),
    ] {
        let before = stack.state().await;
        stack
            .run("REVOKE INSERT ON auth.person_events FROM imobflix_app")
            .await;
        let (status, answer) = call(router, session, method, uri, body.clone()).await;
        assert_eq!(status, 500, "{uri} {answer}");
        assert!(answer["data"].is_null(), "{uri} {answer}");
        assert_eq!(stack.state().await, before, "{uri}");

        stack
            .run("GRANT INSERT ON auth.person_events TO imobflix_app")
            .await;
        let (status, answer) = call(router, session, method, uri, body).await;
        assert!((200..300).contains(&status), "{uri} {status} {answer}");
        assert_ne!(stack.state().await, before, "{uri}");
    }
    app.close().await;
}
